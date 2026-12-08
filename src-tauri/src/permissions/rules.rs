//! Permission rules, saved in permission-rules.json beside the settings file.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::consent;

pub const FILE_NAME: &str = "permission-rules.json";
const REVISION: u32 = 1;
const MAX_RULES: usize = 200;

fn enabled_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PermissionRule {
    pub id: String,
    pub name: String,
    #[serde(default = "enabled_default")]
    pub enabled: bool,
    /// `desktop` for a program path, `packaged` for a Store app family name.
    pub kind: String,
    pub program: String,
    pub capabilities: Vec<String>,
    /// Store app values from before the rule wrote `Deny`, restored when it stops.
    /// `None` means Windows had no value.
    pub previous: BTreeMap<String, Option<String>>,
}

impl Default for PermissionRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            kind: "desktop".into(),
            program: String::new(),
            capabilities: Vec::new(),
            previous: BTreeMap::new(),
        }
    }
}

impl PermissionRule {
    pub fn is_packaged(&self) -> bool {
        self.kind == "packaged"
    }

    /// Capabilities this rule currently holds at `Deny` in the registry.
    pub fn applied(&self) -> Vec<String> {
        if self.enabled && self.is_packaged() {
            self.known_capabilities()
        } else {
            Vec::new()
        }
    }

    pub fn known_capabilities(&self) -> Vec<String> {
        self.capabilities
            .iter()
            .filter(|capability| consent::is_known(capability))
            .cloned()
            .collect()
    }

    pub fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            self.name.trim().to_string()
        } else if self.is_packaged() {
            consent::package_label(&self.program)
        } else {
            consent::file_label(&self.program)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RulesFile {
    revision: u32,
    rules: Vec<PermissionRule>,
}

impl Default for RulesFile {
    fn default() -> Self {
        Self {
            revision: REVISION,
            rules: Vec::new(),
        }
    }
}

/// Desktop paths compare without case, after `%VAR%` expansion and with `/` as `\`.
pub fn same_program(rule_program: &str, path: &str) -> bool {
    let left = canonical_path(rule_program);
    !left.is_empty() && left == canonical_path(path)
}

fn canonical_path(path: &str) -> String {
    crate::firewall::expand_env(path.trim().trim_matches('"'))
        .replace('/', "\\")
        .to_lowercase()
}

fn file_path(folder: &str) -> PathBuf {
    Path::new(folder).join(FILE_NAME)
}

pub fn load(folder: &str) -> Result<Vec<PermissionRule>, String> {
    let path = file_path(folder);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    let file: RulesFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{} is not a valid rules file: {error}", path.display()))?;
    Ok(normalize_all(file.rules))
}

pub fn write(folder: &str, rules: &[PermissionRule]) -> Result<(), String> {
    let path = file_path(folder);
    let file = RulesFile {
        revision: REVISION,
        rules: rules.to_vec(),
    };
    let mut payload = serde_json::to_vec_pretty(&file)
        .map_err(|error| format!("Couldn't save rules: {error}"))?;
    payload.push(b'\n');
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, &payload)
        .map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
    if fs::rename(&temporary, &path).is_ok() {
        return Ok(());
    }
    let wrote = fs::write(&path, &payload);
    let _ = fs::remove_file(&temporary);
    wrote.map_err(|error| format!("Couldn't save {}: {error}", path.display()))
}

pub fn fresh_id() -> String {
    format!("perm-{:x}", rand::random::<u64>())
}

/// Cleans a loaded list without rejecting it. Unknown kinds fall back from the program.
fn normalize_all(rules: Vec<PermissionRule>) -> Vec<PermissionRule> {
    let mut ids = HashSet::new();
    rules
        .into_iter()
        .take(MAX_RULES)
        .map(|mut rule| {
            tidy(&mut rule);
            if rule.id.is_empty() || !ids.insert(rule.id.clone()) {
                rule.id = fresh_id();
                ids.insert(rule.id.clone());
            }
            rule
        })
        .collect()
}

fn tidy(rule: &mut PermissionRule) {
    rule.id = rule.id.trim().to_string();
    rule.name = rule.name.trim().to_string();
    rule.program = rule.program.trim().trim_matches('"').to_string();
    rule.kind = match rule.kind.trim().to_ascii_lowercase().as_str() {
        "packaged" => "packaged".into(),
        "desktop" => "desktop".into(),
        _ if looks_like_path(&rule.program) => "desktop".into(),
        _ if !rule.program.is_empty() => "packaged".into(),
        _ => "desktop".into(),
    };
    let mut seen = HashSet::new();
    rule.capabilities = rule
        .capabilities
        .iter()
        .map(|capability| capability.trim().to_string())
        .filter(|capability| !capability.is_empty() && seen.insert(capability.clone()))
        .collect();
}

fn looks_like_path(program: &str) -> bool {
    program.contains('\\') || program.contains('/') || program.to_lowercase().ends_with(".exe")
}

/// Cleans and checks a rule sent from the editor.
pub fn prepare(mut rule: PermissionRule) -> Result<PermissionRule, String> {
    tidy(&mut rule);
    if rule.program.is_empty() {
        return Err(if rule.is_packaged() {
            "Choose a Store app.".into()
        } else {
            "Choose a program.".into()
        });
    }
    if rule.program.chars().any(char::is_control) || rule.name.chars().any(char::is_control) {
        return Err("The rule has a character that can't be saved.".into());
    }
    if rule.is_packaged() && looks_like_path(&rule.program) {
        return Err("A Store app rule needs a package name, not a path.".into());
    }
    if !rule.is_packaged() && !looks_like_path(&rule.program) {
        return Err("Choose the program's .exe file.".into());
    }
    if rule.known_capabilities().is_empty() {
        return Err("Choose at least one permission to block.".into());
    }
    if rule.id.is_empty() {
        rule.id = fresh_id();
    }
    Ok(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_a_file_with_missing_and_unknown_fields() {
        let json = r#"{"rules":[{"program":"C:\\Apps\\zoom.exe","capabilities":["webcam","teleport"],"future":1},{"id":"a","program":"Microsoft.WindowsCamera_8wekyb3d8bbwe","kind":"mystery"}],"extra":true}"#;
        let file: RulesFile = serde_json::from_str(json).unwrap();
        let rules = normalize_all(file.rules);
        assert_eq!(rules.len(), 2);
        assert!(rules[0].enabled);
        assert_eq!(rules[0].kind, "desktop");
        assert!(!rules[0].id.is_empty());
        assert_eq!(rules[0].capabilities, vec!["webcam", "teleport"]);
        assert_eq!(rules[0].known_capabilities(), vec!["webcam"]);
        assert_eq!(rules[1].kind, "packaged");
        assert!(rules[1].previous.is_empty());
    }

    #[test]
    fn round_trips_previous_values() {
        let mut rule = PermissionRule {
            id: "r".into(),
            kind: "packaged".into(),
            program: "Pkg_abc".into(),
            capabilities: vec!["microphone".into()],
            ..PermissionRule::default()
        };
        rule.previous.insert("microphone".into(), None);
        rule.previous.insert("webcam".into(), Some("Allow".into()));
        let json = serde_json::to_string(&RulesFile {
            revision: REVISION,
            rules: vec![rule.clone()],
        })
        .unwrap();
        let file: RulesFile = serde_json::from_str(&json).unwrap();
        assert_eq!(file.rules[0], rule);
        assert_eq!(rule.applied(), vec!["microphone"]);
        rule.enabled = false;
        assert!(rule.applied().is_empty());
    }

    #[test]
    fn matches_paths_without_case() {
        assert!(same_program(r"C:\Apps\Zoom.EXE", r"c:\apps\zoom.exe"));
        assert!(same_program("\"C:/Apps/zoom.exe\"", r"C:\Apps\zoom.exe"));
        assert!(!same_program(r"C:\Apps\zoom.exe", r"C:\Other\zoom.exe"));
        assert!(!same_program("", r"C:\Apps\zoom.exe"));
    }

    #[test]
    fn rejects_incomplete_rules() {
        let mut rule = PermissionRule {
            program: r"C:\Apps\zoom.exe".into(),
            ..PermissionRule::default()
        };
        assert!(prepare(rule.clone()).unwrap_err().contains("at least one"));
        rule.capabilities = vec!["microphone".into()];
        assert!(!prepare(rule.clone()).unwrap().id.is_empty());
        rule.kind = "packaged".into();
        assert!(prepare(rule).unwrap_err().contains("package name"));
    }
}
