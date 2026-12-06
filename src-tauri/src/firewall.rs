//! Windows Firewall rules.
//!
//! Each rule is a value under the firewall registry key. The value name is the
//! unique id: a GUID for rules created in the firewall UI, and a fixed name for
//! built-in rules. The display name is not unique, so save and delete use the id.
//! Built-in names are resource strings such as `@FirewallAPI.dll,-32765`.
//!
//! `Get-NetFirewallPortFilter` returns "Access is denied" unless the process is
//! elevated, and `powershell -Command -` stops reading a long script from stdin
//! and exits with empty output. Listing reads the registry directly. Changes go
//! through PowerShell with `-EncodedCommand`.
//!
//! `Set-NetFirewallRule -Group` selects rules instead of renaming their group,
//! so an existing rule keeps the group Windows stored.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(windows)]
use base64::{Engine, engine::general_purpose::STANDARD};

#[cfg(windows)]
const RULES_KEY: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

#[cfg(windows)]
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$ConfirmPreference = 'None'

function Read-Payload {
  $encoded = $env:FIREWALL_PAYLOAD
  if ([string]::IsNullOrWhiteSpace($encoded)) { throw 'Missing firewall payload.' }
  $json = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($encoded))
  return ($json | ConvertFrom-Json)
}

function Profile-Arg($profiles) {
  $set = @{}
  foreach ($name in @($profiles)) { $set["$name"] = $true }
  if ($set.ContainsKey('domain') -and $set.ContainsKey('private') -and $set.ContainsKey('public')) {
    return 'Any'
  }
  $parts = @()
  if ($set.ContainsKey('domain')) { $parts += 'Domain' }
  if ($set.ContainsKey('private')) { $parts += 'Private' }
  if ($set.ContainsKey('public')) { $parts += 'Public' }
  if ($parts.Count -eq 0) { throw 'Choose at least one profile.' }
  return ($parts -join ',')
}

try {
  $mode = $env:FIREWALL_MODE
  if ($mode -eq 'save') {
    $draft = Read-Payload
    $displayName = "$($draft.displayName)".Trim()
    $description = "$($draft.description)"
    $direction = if ("$($draft.direction)" -eq 'inbound') { 'Inbound' } else { 'Outbound' }
    $action = switch ("$($draft.action)") {
      'block' { 'Block' }
      'bypass' { 'Bypass' }
      'notconfigured' { 'NotConfigured' }
      default { 'Allow' }
    }
    $enabled = if ($draft.enabled) { 'True' } else { 'False' }
    $protocol = switch ("$($draft.protocol)") {
      'TCP' { 'TCP' }
      'UDP' { 'UDP' }
      'ICMPv4' { 'ICMPv4' }
      'ICMPv6' { 'ICMPv6' }
      'Any' { 'Any' }
      default { "$($draft.protocol)" }
    }
    $program = "$($draft.program)".Trim()
    if ([string]::IsNullOrWhiteSpace($program)) { $program = 'Any' }
    $profile = Profile-Arg $draft.profiles
    $params = @{
      Description = $description
      Direction = $direction
      Action = $action
      Enabled = $enabled
      Profile = $profile
      Program = $program
      Protocol = $protocol
    }
    if ($protocol -eq 'TCP' -or $protocol -eq 'UDP') {
      $localPort = "$($draft.localPort)".Trim()
      $remotePort = "$($draft.remotePort)".Trim()
      if ([string]::IsNullOrWhiteSpace($localPort)) { $localPort = 'Any' }
      if ([string]::IsNullOrWhiteSpace($remotePort)) { $remotePort = 'Any' }
      $params.LocalPort = $localPort
      $params.RemotePort = $remotePort
    }
    $existing = "$($draft.name)".Trim()
    if ([string]::IsNullOrWhiteSpace($existing)) {
      $params.DisplayName = $displayName
      $group = "$($draft.group)".Trim()
      if (-not [string]::IsNullOrWhiteSpace($group)) { $params.Group = $group }
      $created = New-NetFirewallRule @params -PassThru
      $savedName = "$($created.Name)"
    } else {
      Set-NetFirewallRule -Name $existing -NewDisplayName $displayName @params
      $savedName = $existing
    }
    Write-Output $savedName
  } elseif ($mode -eq 'delete') {
    $draft = Read-Payload
    Remove-NetFirewallRule -Name "$($draft.name)".Trim() -PolicyStore PersistentStore
    Write-Output 'ok'
  } else {
    throw "Unknown firewall mode."
  }
} catch {
  [Console]::Error.WriteLine($_.Exception.Message)
  exit 1
}
"#;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallRule {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, deserialize_with = "flexible_bool")]
    pub enabled: bool,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub action: String,
    #[serde(default, deserialize_with = "string_list")]
    pub profiles: Vec<String>,
    #[serde(default)]
    pub program: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub local_port: String,
    #[serde(default)]
    pub remote_port: String,
    #[serde(default)]
    pub group: String,
    /// Display group loaded with the rule. A change means the user edited it.
    #[serde(default)]
    pub group_label: String,
    /// Windows group id. Built-in rules store a resource string here.
    #[serde(default)]
    pub group_key: String,
}

pub fn list() -> Result<Vec<FirewallRule>, String> {
    #[cfg(not(windows))]
    {
        return Err("Network / Firewall only works on Windows.".into());
    }
    #[cfg(windows)]
    {
        read_rules()
    }
}

pub fn save(rule: FirewallRule) -> Result<FirewallRule, String> {
    #[cfg(not(windows))]
    {
        let _ = rule;
        return Err("Network / Firewall only works on Windows.".into());
    }
    #[cfg(windows)]
    {
        let rule = normalize(rule)?;
        let payload = serde_json::to_string(&rule).map_err(|error| error.to_string())?;
        let stdout = run_powershell("save", Some(&payload))?;
        let name = output_line(&stdout);
        if !valid_rule_name(&name) {
            return Err("PowerShell didn't return the saved rule.".into());
        }
        read_rule(&name)
    }
}

pub fn delete(name: &str) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = name;
        return Err("Network / Firewall only works on Windows.".into());
    }
    #[cfg(windows)]
    {
        let name = name.trim();
        if !valid_rule_name(name) {
            return Err("That firewall rule has no id.".into());
        }
        let payload = serde_json::json!({ "name": name }).to_string();
        run_powershell("delete", Some(&payload))?;
        Ok(())
    }
}

fn normalize(rule: FirewallRule) -> Result<FirewallRule, String> {
    let mut rule = rule;
    rule.name = rule.name.trim().to_string();
    rule.display_name = rule.display_name.trim().to_string();
    rule.description = rule.description.trim().to_string();
    rule.direction = rule.direction.trim().to_ascii_lowercase();
    rule.action = rule.action.trim().to_ascii_lowercase();
    rule.program = rule.program.trim().to_string();
    rule.protocol = canonical_protocol(&rule.protocol);
    rule.local_port = canonical_ports(&rule.local_port);
    rule.remote_port = canonical_ports(&rule.remote_port);
    rule.group = rule.group.trim().to_string();
    rule.group_label = rule.group_label.trim().to_string();
    rule.group_key = rule.group_key.trim().to_string();
    rule.profiles = canonical_profiles(&rule.profiles);
    if ports_apply(&rule.protocol) {
        if rule.local_port.is_empty() {
            rule.local_port = "Any".into();
        }
        if rule.remote_port.is_empty() {
            rule.remote_port = "Any".into();
        }
    }
    validate(&rule)?;
    Ok(rule)
}

fn validate(rule: &FirewallRule) -> Result<(), String> {
    if rule.display_name.is_empty() {
        return Err("Enter a name.".into());
    }
    if !plain_text(&rule.display_name, 512) {
        return Err("The name has a character Windows firewall rules can't store.".into());
    }
    if !plain_text(&rule.description, 4096) {
        return Err("The description has a character Windows firewall rules can't store.".into());
    }
    if !rule.name.is_empty() && !valid_rule_name(&rule.name) {
        return Err("That firewall rule has no id.".into());
    }
    if rule.direction != "inbound" && rule.direction != "outbound" {
        return Err("Choose inbound or outbound.".into());
    }
    if !matches!(
        rule.action.as_str(),
        "allow" | "block" | "bypass" | "notconfigured"
    ) {
        return Err("Choose allow or block.".into());
    }
    if rule.profiles.is_empty() {
        return Err("Choose at least one profile.".into());
    }
    if !valid_protocol(&rule.protocol) {
        return Err("Choose Any, TCP, UDP, ICMPv4, or ICMPv6.".into());
    }
    if ports_apply(&rule.protocol) {
        if !valid_ports(&rule.local_port) {
            return Err("Local port must be Any, a port, or a range like 1000-2000.".into());
        }
        if !valid_ports(&rule.remote_port) {
            return Err("Remote port must be Any, a port, or a range like 1000-2000.".into());
        }
    }
    if !plain_text(&rule.program, 32767) {
        return Err("The program path has a character Windows firewall rules can't store.".into());
    }
    if !plain_text(&rule.group, 512) || !plain_text(&rule.group_key, 512) {
        return Err("The group has a character Windows firewall rules can't store.".into());
    }
    if !rule.name.is_empty() && rule.group != rule.group_label {
        return Err("Windows can't change the group of an existing rule.".into());
    }
    Ok(())
}

fn canonical_protocol(protocol: &str) -> String {
    match protocol.trim().to_ascii_lowercase().as_str() {
        "any" | "256" => "Any".into(),
        "tcp" | "6" => "TCP".into(),
        "udp" | "17" => "UDP".into(),
        "icmpv4" | "1" => "ICMPv4".into(),
        "icmpv6" | "58" => "ICMPv6".into(),
        _ => protocol.trim().to_string(),
    }
}

fn canonical_profiles(profiles: &[String]) -> Vec<String> {
    let mut ordered = Vec::new();
    for name in ["domain", "private", "public"] {
        if profiles
            .iter()
            .any(|profile| profile.eq_ignore_ascii_case(name))
        {
            ordered.push(name.to_string());
        }
    }
    ordered
}

fn canonical_ports(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("any") {
        return "Any".into();
    }
    trimmed
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

fn ports_apply(protocol: &str) -> bool {
    protocol == "TCP" || protocol == "UDP"
}

fn valid_protocol(protocol: &str) -> bool {
    if matches!(protocol, "Any" | "TCP" | "UDP" | "ICMPv4" | "ICMPv6") {
        return true;
    }
    if protocol.len() <= 32
        && !protocol.is_empty()
        && protocol.chars().all(|ch| ch.is_ascii_alphanumeric())
    {
        return true;
    }
    matches!(protocol.parse::<u16>(), Ok(number) if number <= 255)
}

fn valid_ports(text: &str) -> bool {
    if text.eq_ignore_ascii_case("Any") {
        return true;
    }
    if text.is_empty() {
        return false;
    }
    text.split(',').all(valid_port_part)
}

fn valid_port_part(part: &str) -> bool {
    let mut pieces = part.split('-');
    let Some(start) = pieces.next().and_then(parse_port) else {
        return false;
    };
    match pieces.next() {
        None => pieces.next().is_none(),
        Some(end) => pieces.next().is_none() && parse_port(end).is_some_and(|end| start <= end),
    }
}

fn parse_port(text: &str) -> Option<u32> {
    if text.is_empty() || !text.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let port: u32 = text.parse().ok()?;
    (port <= 65535).then_some(port)
}

fn valid_rule_name(name: &str) -> bool {
    plain_text(name, 512) && !name.is_empty()
}

fn plain_text(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(|ch| ch.is_control())
}

fn flexible_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Bool(flag) => flag,
        Value::String(text) => text.eq_ignore_ascii_case("true") || text == "1",
        Value::Number(number) => number.as_i64().unwrap_or(0) != 0,
        _ => false,
    })
}

fn string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Array(items) => Ok(items
            .into_iter()
            .map(|item| match item {
                Value::String(text) => text,
                other => other.to_string().trim_matches('"').to_string(),
            })
            .collect()),
        Value::String(text) if text.trim().is_empty() => Ok(Vec::new()),
        Value::String(text) => Ok(text
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect()),
        Value::Null => Ok(Vec::new()),
        other => Err(serde::de::Error::custom(format!(
            "expected a list, got {other}"
        ))),
    }
}

fn rule_from_blob(name: &str, blob: &str, mut resolve: impl FnMut(&str) -> String) -> FirewallRule {
    let fields = blob_fields(blob);
    let mut display_name = resolve(fields.display_name.trim());
    if display_name.is_empty() {
        display_name = name.trim().to_string();
    }
    let description = resolve(fields.description.trim());
    let group_key = fields.group.trim().to_string();
    let resolved_group = resolve(group_key.trim());
    let group = if resolved_group.trim().is_empty() {
        group_key.clone()
    } else {
        resolved_group
    };
    FirewallRule {
        name: name.trim().to_string(),
        display_name,
        description,
        enabled: active_flag(&fields.active),
        direction: direction_name(&fields.direction),
        action: action_name(&fields.action),
        profiles: profiles_from(&fields.profiles),
        program: program_text(&fields.app),
        protocol: if fields.protocol.trim().is_empty() {
            "Any".into()
        } else {
            canonical_protocol(&fields.protocol)
        },
        local_port: port_text(&fields.local_port),
        remote_port: port_text(&fields.remote_port),
        group: group.clone(),
        group_label: group,
        group_key,
    }
}

struct BlobFields {
    action: String,
    active: String,
    direction: String,
    protocol: String,
    profiles: Vec<String>,
    local_port: String,
    remote_port: String,
    app: String,
    display_name: String,
    description: String,
    group: String,
}

fn blob_fields(blob: &str) -> BlobFields {
    let mut fields = BlobFields {
        action: String::new(),
        active: String::new(),
        direction: String::new(),
        protocol: String::new(),
        profiles: Vec::new(),
        local_port: String::new(),
        remote_port: String::new(),
        app: String::new(),
        display_name: String::new(),
        description: String::new(),
        group: String::new(),
    };
    for part in blob.split('|') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        match key {
            "Action" => fields.action = value.to_string(),
            "Active" => fields.active = value.to_string(),
            "Dir" => fields.direction = value.to_string(),
            "Protocol" => fields.protocol = value.to_string(),
            "Profile" => {
                for name in value.split(',') {
                    let name = name.trim();
                    if !name.is_empty() {
                        fields.profiles.push(name.to_string());
                    }
                }
            }
            "LPort" => fields.local_port = value.to_string(),
            "RPort" => fields.remote_port = value.to_string(),
            "App" => fields.app = value.to_string(),
            "Name" => fields.display_name = value.to_string(),
            "Desc" => fields.description = value.to_string(),
            "EmbedCtxt" => fields.group = value.to_string(),
            _ => {}
        }
    }
    fields
}

fn profiles_from(values: &[String]) -> Vec<String> {
    let all = || vec!["domain".into(), "private".into(), "public".into()];
    if values.is_empty()
        || values.iter().any(|value| {
            let value = value.trim();
            value.eq_ignore_ascii_case("any") || value == "0"
        })
    {
        return all();
    }
    let profiles = canonical_profiles(values);
    if profiles.is_empty() { all() } else { profiles }
}

fn port_text(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || value == "*" || value.eq_ignore_ascii_case("any") {
        "Any".into()
    } else {
        canonical_ports(value)
    }
}

fn program_text(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || value == "*" || value.eq_ignore_ascii_case("any") {
        String::new()
    } else {
        expand_env(value)
    }
}

fn active_flag(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "yes"
    )
}

fn direction_name(value: &str) -> String {
    if value.trim().eq_ignore_ascii_case("in") || value.trim().eq_ignore_ascii_case("inbound") {
        "inbound".into()
    } else {
        "outbound".into()
    }
}

fn action_name(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "allow" => "allow".into(),
        "block" => "block".into(),
        "bypass" => "bypass".into(),
        "notconfigured" => "notconfigured".into(),
        other => other.to_string(),
    }
}

pub(crate) fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty()
                && let Ok(value) = std::env::var(name)
            {
                out.push_str(&value);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('%');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn output_line(text: &str) -> String {
    text.trim()
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .next_back()
        .unwrap_or("")
        .to_string()
}

#[cfg(windows)]
fn read_rules() -> Result<Vec<FirewallRule>, String> {
    use std::collections::HashMap;
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::types::FromRegValue;

    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(RULES_KEY, KEY_READ)
        .map_err(|error| format!("Couldn't read firewall rules: {error}"))?;
    let mut cache = HashMap::<String, String>::new();
    let mut rules = Vec::new();
    for item in key.enum_values() {
        let (name, value) =
            item.map_err(|error| format!("Couldn't read firewall rules: {error}"))?;
        if name.is_empty() {
            continue;
        }
        let blob = String::from_reg_value(&value)
            .map_err(|error| format!("Couldn't read firewall rule {name}: {error}"))?;
        rules.push(rule_from_blob(&name, &blob, |text| {
            cached_resolve(&mut cache, text)
        }));
    }
    Ok(rules)
}

#[cfg(windows)]
fn read_rule(name: &str) -> Result<FirewallRule, String> {
    use std::collections::HashMap;
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(RULES_KEY, KEY_READ)
        .map_err(|error| format!("Couldn't read firewall rules: {error}"))?;
    let blob: String = key
        .get_value(name)
        .map_err(|_| format!("Couldn't read firewall rule {name}."))?;
    let mut cache = HashMap::<String, String>::new();
    Ok(rule_from_blob(name, &blob, |text| {
        cached_resolve(&mut cache, text)
    }))
}

#[cfg(windows)]
fn cached_resolve(cache: &mut std::collections::HashMap<String, String>, text: &str) -> String {
    let key = text.trim();
    if let Some(resolved) = cache.get(key) {
        return resolved.clone();
    }
    let resolved = resolve_text(key);
    cache.insert(key.to_string(), resolved.clone());
    resolved
}

#[cfg(windows)]
fn resolve_text(text: &str) -> String {
    let text = text.trim();
    if !text.starts_with('@') {
        return text.to_string();
    }
    use windows::Win32::UI::Shell::SHLoadIndirectString;
    use windows::core::PCWSTR;
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let mut buffer = vec![0u16; 4096];
    if unsafe { SHLoadIndirectString(PCWSTR(wide.as_ptr()), &mut buffer, None) }.is_err() {
        return text.to_string();
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let resolved = String::from_utf16_lossy(&buffer[..end]).trim().to_string();
    if resolved.is_empty() {
        text.to_string()
    } else {
        resolved
    }
}

#[cfg(windows)]
fn encode_command(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    STANDARD.encode(bytes)
}

fn parse_rules(json: &str) -> Result<Vec<FirewallRule>, String> {
    let json = json.trim().trim_start_matches('\u{feff}');
    if json.is_empty() {
        return Err("PowerShell didn't return any firewall rules.".into());
    }
    serde_json::from_str(json).map_err(|error| format!("Couldn't read firewall rules: {error}"))
}

fn parse_rule(json: &str) -> Result<FirewallRule, String> {
    let json = json.trim().trim_start_matches('\u{feff}');
    if let Ok(rule) = serde_json::from_str::<FirewallRule>(json) {
        return Ok(rule);
    }
    parse_rules(json)?
        .into_iter()
        .next()
        .ok_or_else(|| "PowerShell didn't return the saved rule.".into())
}

#[cfg(windows)]
fn run_powershell(mode: &str, payload: Option<&str>) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encode_command(SCRIPT),
        ])
        .env("FIREWALL_MODE", mode)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    if let Some(payload) = payload {
        command.env("FIREWALL_PAYLOAD", STANDARD.encode(payload));
    }
    let output = command
        .output()
        .map_err(|error| format!("Couldn't start PowerShell: {error}"))?;
    if !output.status.success() {
        return Err(friendly(error_text(&output.stderr, &output.stdout)));
    }
    Ok(decode_output(&output.stdout))
}

fn decode_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return from_utf16(&bytes[2..]);
    }
    if bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0 {
        return from_utf16(bytes);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn from_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(windows)]
fn error_text(stderr: &[u8], stdout: &[u8]) -> String {
    let stderr = decode_output(stderr);
    let plain: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('<') && !line.starts_with("#<"))
        .collect();
    if let Some(line) = plain.last() {
        return (*line).to_string();
    }
    let stdout = decode_output(stdout);
    let stdout = stdout.trim();
    if stdout.is_empty() {
        "PowerShell couldn't update the firewall.".into()
    } else {
        stdout.to_string()
    }
}

#[cfg(windows)]
fn friendly(message: String) -> String {
    let lower = message.to_ascii_lowercase();
    if lower.contains("access is denied") || lower.contains("requires elevation") {
        "Administrator rights are required to change firewall rules.".into()
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> &'static str {
        r#"[{
          "name": "{11111111-2222-3333-4444-555555555555}",
          "displayName": "Web",
          "description": "Open the site",
          "enabled": true,
          "direction": "inbound",
          "action": "allow",
          "profiles": "domain, private",
          "program": "C:\\App\\app.exe",
          "protocol": "TCP",
          "localPort": "443",
          "remotePort": "Any",
          "group": "ce-desktop-tools",
          "groupLabel": "ce-desktop-tools",
          "groupKey": "ce-desktop-tools"
        }]"#
    }

    #[test]
    fn parses_a_rule_list() {
        let rules = parse_rules(sample_json()).unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].display_name, "Web");
        assert_eq!(rules[0].local_port, "443");
        assert_eq!(rules[0].profiles, vec!["domain", "private"]);
        assert!(rules[0].enabled);
        assert_eq!(rules[0].program, r"C:\App\app.exe");
    }

    #[test]
    fn parses_one_saved_rule() {
        let json = sample_json()
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let rule = parse_rule(json).unwrap();
        assert_eq!(rule.name, "{11111111-2222-3333-4444-555555555555}");
        assert_eq!(rule.direction, "inbound");
    }

    #[test]
    fn accepts_a_string_enabled_flag() {
        let json = r#"{"name":"NETDIS-UPnPHost-Out-TCP","displayName":"UPnP","enabled":"False","profiles":["public"],"protocol":"TCP","localPort":"Any","remotePort":"Any"}"#;
        let rule = parse_rule(json).unwrap();
        assert!(!rule.enabled);
        assert_eq!(rule.profiles, vec!["public"]);
    }

    #[test]
    fn rejects_a_blank_name_and_a_bad_port() {
        let mut rule = parse_rules(sample_json()).unwrap().pop().unwrap();
        rule.display_name.clear();
        assert_eq!(normalize(rule.clone()).unwrap_err(), "Enter a name.");
        rule.display_name = "Web".into();
        rule.local_port = "70000".into();
        assert!(normalize(rule.clone()).unwrap_err().contains("Local port"));
        rule.local_port = "80, 443".into();
        rule.remote_port = "1000-2000".into();
        let saved = normalize(rule).unwrap();
        assert_eq!(saved.local_port, "80,443");
        assert_eq!(saved.remote_port, "1000-2000");
    }

    #[test]
    fn rejects_a_group_change_on_an_existing_rule() {
        let mut rule = parse_rules(sample_json()).unwrap().pop().unwrap();
        rule.group = "Other".into();
        assert_eq!(
            normalize(rule.clone()).unwrap_err(),
            "Windows can't change the group of an existing rule."
        );
        rule.name.clear();
        rule.group_label.clear();
        assert!(normalize(rule).is_ok());
    }

    #[test]
    fn decodes_utf16_powershell_output() {
        let text = "[{\"name\":\"rule\"}]";
        let mut bytes = Vec::new();
        for unit in text.encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        let decoded = decode_output(&bytes);
        assert_eq!(parse_rules(&decoded).unwrap()[0].name, "rule");
    }

    #[test]
    fn reads_a_registry_rule() {
        let blob = "v2.33|Action=Allow|Active=FALSE|Dir=Out|Protocol=6|Profile=Public|RPort=2869|App=%SystemRoot%\\system32\\svchost.exe|Name=@FirewallAPI.dll,-32765|Desc=@FirewallAPI.dll,-32768|EmbedCtxt=@FirewallAPI.dll,-32752|";
        let rule = rule_from_blob("NETDIS-UPnPHost-Out-TCP", blob, |text| match text {
            "@FirewallAPI.dll,-32765" => "UPnP".into(),
            "@FirewallAPI.dll,-32768" => "UPnP ports".into(),
            "@FirewallAPI.dll,-32752" => "Network Discovery".into(),
            other => other.to_string(),
        });
        assert_eq!(rule.display_name, "UPnP");
        assert_eq!(rule.description, "UPnP ports");
        assert_eq!(rule.group, "Network Discovery");
        assert_eq!(rule.group_label, "Network Discovery");
        assert_eq!(rule.group_key, "@FirewallAPI.dll,-32752");
        assert!(!rule.enabled);
        assert_eq!(rule.direction, "outbound");
        assert_eq!(rule.action, "allow");
        assert_eq!(rule.protocol, "TCP");
        assert_eq!(rule.local_port, "Any");
        assert_eq!(rule.remote_port, "2869");
        assert_eq!(rule.profiles, vec!["public"]);
        assert!(
            rule.program
                .to_ascii_lowercase()
                .ends_with(r"\system32\svchost.exe")
        );
    }

    #[test]
    fn reads_repeated_profiles_and_a_named_port() {
        let blob = "v2.33|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Domain|Profile=Private|LPort=RPC|Name=Remote|Desc=|EmbedCtxt=ce-desktop-tools|";
        let rule = rule_from_blob("{rule}", blob, |text| text.to_string());
        assert!(rule.enabled);
        assert_eq!(rule.direction, "inbound");
        assert_eq!(rule.action, "block");
        assert_eq!(rule.local_port, "RPC");
        assert_eq!(rule.profiles, vec!["domain", "private"]);
        assert_eq!(rule.group, "ce-desktop-tools");
        assert_eq!(rule.group_key, "ce-desktop-tools");
        assert!(rule.program.is_empty());
    }

    #[test]
    fn a_missing_protocol_means_any_program() {
        let blob = "v2.33|Action=Allow|Active=TRUE|Dir=Out|Profile=Any|App=Any|Name=Print|";
        let rule = rule_from_blob("print", blob, |text| text.to_string());
        assert_eq!(rule.protocol, "Any");
        assert_eq!(rule.profiles, vec!["domain", "private", "public"]);
        assert!(rule.program.is_empty());
        assert_eq!(output_line("\u{feff}noise\r\n{rule-id}\r\n"), "{rule-id}");
    }

    #[cfg(windows)]
    #[test]
    fn lists_firewall_rules_from_the_registry() {
        let rules = list().expect("firewall list");
        assert!(
            rules.len() > 10,
            "expected Windows firewall rules, got {}",
            rules.len()
        );
        assert!(rules.iter().all(|rule| !rule.name.is_empty()));
        assert!(rules.iter().all(|rule| !rule.profiles.is_empty()));
        assert!(rules.iter().any(|rule| !rule.display_name.starts_with('@')));
        assert!(rules.iter().any(|rule| {
            rule.protocol == "TCP" && (rule.local_port != "Any" || rule.remote_port != "Any")
        }));
        let resolved = rules
            .iter()
            .find(|rule| rule.name == "NETDIS-UPnPHost-Out-TCP");
        if let Some(rule) = resolved {
            assert!(
                !rule.display_name.starts_with('@'),
                "resource name was not resolved: {}",
                rule.display_name
            );
            assert_eq!(rule.protocol, "TCP");
            assert_eq!(rule.remote_port, "2869");
        }
    }
}
