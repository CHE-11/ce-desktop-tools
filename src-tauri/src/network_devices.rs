//! Nearby devices this PC can see.
//!
//! Wi-Fi comes from the WLAN API. A scan asks the radio to look again and waits
//! for the cache to fill. Connect uses a saved profile. An open network with no
//! profile gets a per-user profile, then a connect.
//!
//! Bluetooth lists radios and remembered devices. An inquiry is a separate,
//! slower pass. LAN neighbors come from the IPv4 and IPv6 neighbor tables, and
//! adapters come from `GetAdaptersAddresses`.
//!
//! Diagnosis pings an address from this page, checks the route, and tries the
//! service ports that matter for that kind of device. A network check pings
//! each gateway and asks each DNS server to resolve a name. Wake sends a
//! broadcast magic packet. Flush clears the Windows DNS cache.

use serde::{Deserialize, Serialize};

#[cfg(not(windows))]
const WINDOWS_ONLY: &str = "Network devices only work on Windows.";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiSnapshot {
    pub interfaces: Vec<WifiInterface>,
    pub networks: Vec<WifiNetwork>,
    pub scanned: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiInterface {
    pub id: String,
    pub name: String,
    pub state: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub id: String,
    pub interface_id: String,
    pub interface_name: String,
    pub ssid: String,
    pub hidden: bool,
    pub profile: String,
    pub connected: bool,
    pub secured: bool,
    pub security: String,
    pub cipher: String,
    pub signal: u32,
    pub connectable: bool,
    pub can_connect: bool,
    pub band: String,
    pub channel: u32,
    pub phy: String,
    pub rssi: Option<i32>,
    pub stations: Vec<WifiStation>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiStation {
    pub bssid: String,
    pub rssi: i32,
    pub signal: u32,
    pub channel: u32,
    pub frequency_mhz: u32,
    pub band: String,
    pub phy: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiConnectRequest {
    pub interface_id: String,
    pub profile: String,
    pub ssid: String,
    pub open: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothSnapshot {
    pub radios: Vec<BluetoothRadio>,
    pub devices: Vec<BluetoothDevice>,
    pub note: String,
    pub inquired: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothRadio {
    pub name: String,
    pub address: String,
    pub connectable: bool,
    pub discoverable: bool,
    pub manufacturer: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDevice {
    pub name: String,
    pub address: String,
    pub kind: String,
    pub kind_label: String,
    pub connected: bool,
    pub remembered: bool,
    pub authenticated: bool,
    pub last_seen: String,
    pub last_used: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSnapshot {
    pub adapters: Vec<NetworkAdapter>,
    pub neighbors: Vec<LanNeighbor>,
    pub printers: Vec<NetworkPrinter>,
    /// Set when the spooler could not be read. Neighbors still load.
    pub printer_note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkPrinter {
    pub name: String,
    pub driver: String,
    pub port: String,
    pub location: String,
    pub comment: String,
    pub address: String,
    pub kind: String,
    pub health: String,
    pub status: String,
    pub jobs: u32,
    pub shared: bool,
    pub is_default: bool,
    pub neighbor_state: String,
    pub diagnosis: String,
}

struct PrinterFacts {
    name: String,
    driver: String,
    port: String,
    location: String,
    comment: String,
    status: u32,
    attributes: u32,
    jobs: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAdapter {
    pub name: String,
    pub description: String,
    pub kind: String,
    pub status: String,
    pub mac: String,
    pub addresses: Vec<String>,
    pub gateway: String,
    pub speed: String,
    pub mtu: u32,
    pub if_index: u32,
    pub dns_suffix: String,
    pub dns_servers: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanNeighbor {
    pub address: String,
    pub family: String,
    pub mac: String,
    pub state: String,
    pub router: bool,
    pub multicast: bool,
    pub interface_index: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnoseRequest {
    pub address: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeRequest {
    pub mac: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProbe {
    pub address: String,
    pub name: String,
    pub ping: PingReport,
    pub route: String,
    pub ports: Vec<PortProbe>,
    pub summary: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingReport {
    pub sent: u32,
    pub received: u32,
    pub loss: u32,
    pub min_ms: u32,
    pub avg_ms: u32,
    pub max_ms: u32,
    pub note: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortProbe {
    pub port: u16,
    pub label: String,
    pub open: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeResult {
    pub mac: String,
    pub detail: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkCheck {
    pub summary: String,
    pub gateways: Vec<GatewayCheck>,
    pub dns: Vec<DnsCheck>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayCheck {
    pub adapter: String,
    pub address: String,
    pub ping: PingReport,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsCheck {
    pub adapter: String,
    pub address: String,
    pub answered: bool,
    pub detail: String,
}

pub fn wifi_snapshot(scan: bool) -> Result<WifiSnapshot, String> {
    #[cfg(windows)]
    {
        win::wifi_snapshot(scan)
    }
    #[cfg(not(windows))]
    {
        let _ = scan;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn wifi_connect(request: WifiConnectRequest) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::wifi_connect(request)
    }
    #[cfg(not(windows))]
    {
        let _ = request;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn wifi_disconnect(interface_id: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::wifi_disconnect(interface_id)
    }
    #[cfg(not(windows))]
    {
        let _ = interface_id;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn bluetooth_snapshot(inquiry: bool) -> Result<BluetoothSnapshot, String> {
    #[cfg(windows)]
    {
        win::bluetooth_snapshot(inquiry)
    }
    #[cfg(not(windows))]
    {
        let _ = inquiry;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn lan_snapshot() -> Result<LanSnapshot, String> {
    #[cfg(windows)]
    {
        win::lan_snapshot()
    }
    #[cfg(not(windows))]
    {
        Err(WINDOWS_ONLY.into())
    }
}

pub fn diagnose_device(request: DiagnoseRequest) -> Result<DeviceProbe, String> {
    #[cfg(windows)]
    {
        let text = request.address.trim();
        let host = if ip_literal(text) {
            classify_address(text)?
        } else {
            win::resolve_host(text)?
        };
        win::diagnose(&host, normalize_role(&request.role))
    }
    #[cfg(not(windows))]
    {
        let _ = request;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn wake_device(request: WakeRequest) -> Result<WakeResult, String> {
    #[cfg(windows)]
    {
        let mac = parse_mac(&request.mac)?;
        win::wake(mac)
    }
    #[cfg(not(windows))]
    {
        let _ = request;
        Err(WINDOWS_ONLY.into())
    }
}

pub fn check_network() -> Result<NetworkCheck, String> {
    #[cfg(windows)]
    {
        win::check_network()
    }
    #[cfg(not(windows))]
    {
        Err(WINDOWS_ONLY.into())
    }
}

pub fn flush_dns() -> Result<String, String> {
    #[cfg(windows)]
    {
        win::flush_dns()
    }
    #[cfg(not(windows))]
    {
        Err(WINDOWS_ONLY.into())
    }
}

fn wifi_channel(mhz: u32) -> Option<u32> {
    match mhz {
        2412..=2472 => Some((mhz - 2407) / 5),
        2484 => Some(14),
        5160..=5885 => Some((mhz - 5000) / 5),
        5955..=7115 => Some((mhz - 5950) / 5),
        _ => None,
    }
}

fn band_label(mhz: u32) -> &'static str {
    if mhz == 0 {
        ""
    } else if mhz < 3000 {
        "2.4 GHz"
    } else if mhz < 5900 {
        "5 GHz"
    } else {
        "6 GHz"
    }
}

fn phy_rank(phy: i32) -> i32 {
    match phy {
        11 => 90,
        10 => 80,
        8 => 70,
        7 => 60,
        6 => 50,
        4 => 40,
        5 => 30,
        2 => 20,
        9 => 15,
        1 => 10,
        _ => 0,
    }
}

fn phy_label(phy: i32) -> &'static str {
    match phy {
        11 => "Wi-Fi 7",
        10 => "Wi-Fi 6",
        8 => "Wi-Fi 5",
        7 => "Wi-Fi 4",
        6 => "802.11g",
        4 => "802.11a",
        2 | 5 => "802.11b",
        9 => "60 GHz",
        _ => "",
    }
}

fn security_label(auth: i32, secured: bool) -> String {
    match auth {
        1 => {
            if secured {
                "WEP".into()
            } else {
                "Open".into()
            }
        }
        2 => "WEP".into(),
        3 | 4 | 5 => "WPA".into(),
        6 | 7 => "WPA2".into(),
        8 | 9 | 11 => "WPA3".into(),
        10 => "OWE".into(),
        _ => {
            if secured {
                "Secured".into()
            } else {
                "Open".into()
            }
        }
    }
}

fn cipher_label(cipher: i32) -> String {
    match cipher {
        1 | 5 | 257 => "WEP".into(),
        2 => "TKIP".into(),
        4 => "CCMP".into(),
        8 => "GCMP".into(),
        9 => "GCMP-256".into(),
        10 => "CCMP-256".into(),
        _ => String::new(),
    }
}

fn interface_state(state: i32) -> &'static str {
    match state {
        0 => "Not ready",
        1 => "Connected",
        2 => "Ad hoc",
        3 => "Disconnecting",
        4 => "Disconnected",
        5 => "Associating",
        6 => "Discovering",
        7 => "Authenticating",
        _ => "Unknown",
    }
}

fn format_mac(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn format_ipv6(bytes: [u8; 16]) -> String {
    let words: [u16; 8] =
        std::array::from_fn(|index| u16::from_be_bytes([bytes[index * 2], bytes[index * 2 + 1]]));
    let mut best_at = 0usize;
    let mut best_len = 0usize;
    let mut index = 0usize;
    while index < 8 {
        if words[index] != 0 {
            index += 1;
            continue;
        }
        let start = index;
        while index < 8 && words[index] == 0 {
            index += 1;
        }
        let len = index - start;
        if len > best_len {
            best_at = start;
            best_len = len;
        }
    }
    if best_len < 2 {
        best_len = 0;
    }
    let mut parts = Vec::new();
    let mut index = 0usize;
    while index < 8 {
        if best_len >= 2 && index == best_at {
            parts.push(String::new());
            index += best_len;
            continue;
        }
        parts.push(format!("{:x}", words[index]));
        index += 1;
    }
    let mut text = parts.join(":");
    if best_len >= 2 && best_at == 0 {
        text.insert(0, ':');
    }
    if best_len >= 2 && best_at + best_len == 8 {
        text.push(':');
    }
    text
}

fn bluetooth_kind(class: u32) -> (String, String) {
    let major = (class >> 8) & 0x1f;
    let minor = (class >> 2) & 0x3f;
    let peripheral = (class >> 6) & 0x3;
    match major {
        1 => ("computer".into(), "Computer".into()),
        2 => ("phone".into(), "Phone".into()),
        3 => ("lan".into(), "Network".into()),
        4 => ("audio".into(), audio_label(minor).into()),
        5 => ("peripheral".into(), peripheral_label(peripheral).into()),
        6 => ("imaging".into(), "Imaging".into()),
        7 => ("wearable".into(), wearable_label(minor).into()),
        8 => ("toy".into(), "Toy".into()),
        9 => ("health".into(), "Health".into()),
        _ => ("device".into(), "Device".into()),
    }
}

fn audio_label(minor: u32) -> &'static str {
    match minor {
        1 | 2 => "Headset",
        4 => "Microphone",
        5 => "Speaker",
        6 => "Headphones",
        7 => "Portable audio",
        8 => "Car audio",
        10 => "Set-top box",
        11 => "Hi-Fi",
        14 => "Camcorder",
        15 | 16 => "Display",
        18 => "Gaming",
        _ => "Audio",
    }
}

fn peripheral_label(top: u32) -> &'static str {
    match top {
        1 => "Keyboard",
        2 => "Mouse",
        3 => "Keyboard and mouse",
        _ => "Peripheral",
    }
}

fn wearable_label(minor: u32) -> &'static str {
    match minor {
        1 => "Watch",
        2 => "Pager",
        3 => "Jacket",
        4 => "Helmet",
        5 => "Glasses",
        _ => "Wearable",
    }
}

fn manufacturer_name(id: u16) -> String {
    let name = match id {
        2 => "Intel",
        6 => "Microsoft",
        10 => "Cambridge Silicon Radio",
        13 => "Texas Instruments",
        15 => "Broadcom",
        29 => "Qualcomm",
        48 => "Marvell",
        54 => "Sony",
        57 => "Parrot",
        70 => "MediaTek",
        76 => "Apple",
        89 => "Nordic Semiconductor",
        93 => "Realtek",
        117 => "Samsung",
        _ => "",
    };
    if name.is_empty() {
        format!("Company {id}")
    } else {
        name.into()
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn link_speed(bits: u64) -> String {
    if bits == 0 {
        return String::new();
    }
    let mbps = bits as f64 / 1_000_000.0;
    if mbps >= 1000.0 {
        let gbps = mbps / 1000.0;
        if (gbps - gbps.round()).abs() < 0.05 {
            format!("{} Gbps", gbps.round() as u64)
        } else {
            format!("{gbps:.1} Gbps")
        }
    } else if mbps >= 1.0 {
        format!("{} Mbps", mbps.round() as u64)
    } else {
        format!("{} Kbps", (bits as f64 / 1_000.0).round() as u64)
    }
}

fn adapter_kind(if_type: u32) -> &'static str {
    match if_type {
        6 => "ethernet",
        71 => "wifi",
        24 => "loopback",
        23 | 131 => "tunnel",
        53 => "virtual",
        243 => "cellular",
        _ => "other",
    }
}

fn adapter_status(status: i32) -> &'static str {
    match status {
        1 => "Up",
        2 => "Down",
        3 => "Testing",
        5 => "Dormant",
        6 => "Not present",
        7 => "Lower layer down",
        _ => "Unknown",
    }
}

fn neighbor_state(state: i32) -> &'static str {
    match state {
        0 => "Unreachable",
        1 => "Incomplete",
        2 => "Probe",
        3 => "Delay",
        4 => "Stale",
        5 => "Reachable",
        6 => "Permanent",
        _ => "Unknown",
    }
}

fn assemble_printer(facts: PrinterFacts, neighbors: &[LanNeighbor]) -> NetworkPrinter {
    let address = printer_address(&facts.port).unwrap_or_default();
    let kind = printer_kind(&facts.name, &facts.driver, &facts.port, facts.attributes);
    let problems = printer_problems(facts.status);
    let health = printer_health(facts.status, facts.attributes, facts.jobs);
    let neighbor_state = neighbor_state_for(&address, neighbors);
    let status = if problems.is_empty() {
        match health {
            "busy" => "Busy".into(),
            "offline" => "Offline".into(),
            _ => "Ready".into(),
        }
    } else {
        problems.join(", ")
    };
    let diagnosis = printer_diagnosis(
        kind,
        health,
        &address,
        &facts.port,
        &problems,
        facts.jobs,
        &neighbor_state,
    );
    NetworkPrinter {
        name: facts.name,
        driver: facts.driver,
        port: facts.port,
        location: facts.location,
        comment: facts.comment,
        address,
        kind: kind.into(),
        health: health.into(),
        status,
        jobs: facts.jobs,
        shared: (facts.attributes & PRINTER_SHARED) != 0,
        is_default: (facts.attributes & PRINTER_DEFAULT) != 0,
        neighbor_state,
        diagnosis,
    }
}

const PRINTER_DEFAULT: u32 = 4;
const PRINTER_SHARED: u32 = 8;
const PRINTER_NETWORK: u32 = 16;
const PRINTER_LOCAL: u32 = 64;
const PRINTER_WORK_OFFLINE: u32 = 1024;

fn health_rank(health: &str) -> u8 {
    match health {
        "offline" => 0,
        "warning" => 1,
        "busy" => 2,
        _ => 3,
    }
}

fn neighbor_state_for(address: &str, neighbors: &[LanNeighbor]) -> String {
    if address.is_empty() {
        return String::new();
    }
    neighbors
        .iter()
        .filter(|neighbor| neighbor.address.eq_ignore_ascii_case(address))
        .min_by_key(|neighbor| state_rank(&neighbor.state))
        .map(|neighbor| neighbor.state.clone())
        .unwrap_or_default()
}

fn printer_address(port: &str) -> Option<String> {
    let text = port.trim();
    let candidate = text
        .strip_prefix("IP_")
        .or_else(|| text.strip_prefix("ip_"))
        .unwrap_or(text);
    if is_ipv4(candidate) {
        return Some(candidate.to_string());
    }
    if let Some(host) = text.strip_prefix(r"\\") {
        let host = host.split('\\').next().unwrap_or("").trim();
        if !host.is_empty() {
            return Some(host.to_string());
        }
    }
    None
}

fn is_ipv4(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.parse::<u8>().is_ok())
}

fn printer_kind(name: &str, driver: &str, port: &str, attributes: u32) -> &'static str {
    if virtual_printer(name, driver, port) {
        return "virtual";
    }
    let lower = port.to_ascii_lowercase();
    if lower.starts_with(r"\\") {
        return "shared";
    }
    if lower.contains("wsd") {
        return "wsd";
    }
    if lower.starts_with("usb") {
        return "usb";
    }
    if lower.starts_with("com") || lower.starts_with("lpt") {
        return "local";
    }
    if lower.starts_with("file") || lower.starts_with("portprompt") || lower == "nul:" {
        return "file";
    }
    if printer_address(port).is_some() || (attributes & PRINTER_NETWORK) != 0 {
        return "network";
    }
    if (attributes & PRINTER_LOCAL) != 0 {
        return "local";
    }
    "local"
}

fn virtual_printer(name: &str, driver: &str, port: &str) -> bool {
    let blob = format!("{name} {driver} {port}").to_ascii_lowercase();
    if [
        "print to pdf",
        "xps document writer",
        "onenote",
        "adobe pdf",
        "portprompt",
        "nul:",
    ]
    .iter()
    .any(|needle| blob.contains(needle))
    {
        return true;
    }
    let name = name.trim().to_ascii_lowercase();
    let driver = driver.trim().to_ascii_lowercase();
    let port = port.trim().to_ascii_lowercase();
    name == "fax"
        || name == "shared fax"
        || driver.contains("shared fax")
        || port.starts_with("shrfax")
}

fn printer_problems(status: u32) -> Vec<&'static str> {
    const BITS: &[(u32, &str)] = &[
        (8, "Paper jam"),
        (16, "Out of paper"),
        (64, "Paper problem"),
        (0x400000, "Door open"),
        (0x40000, "No toner"),
        (0x20000, "Toner low"),
        (2048, "Output bin full"),
        (0x100000, "Needs attention"),
        (0x200000, "Out of memory"),
        (0x4000000, "Driver update needed"),
        (1, "Paused"),
        (2, "Error"),
        (128, "Offline"),
        (4096, "Not available"),
        (0x2000000, "Print server offline"),
        (0x800000, "Print server unknown"),
    ];
    BITS.iter()
        .filter(|(mask, _)| (status & mask) != 0)
        .map(|(_, label)| *label)
        .collect()
}

fn printer_health(status: u32, attributes: u32, jobs: u32) -> &'static str {
    let offline = (attributes & PRINTER_WORK_OFFLINE) != 0
        || (status & (128 | 4096 | 0x2000000 | 0x800000)) != 0;
    if offline {
        return "offline";
    }
    let warning =
        2 | 8 | 16 | 64 | 2048 | 0x20000 | 0x40000 | 0x100000 | 0x200000 | 0x400000 | 0x4000000;
    if (status & warning) != 0 {
        return "warning";
    }
    let busy = 256 | 512 | 1024 | 16384 | 32768;
    if jobs > 0 || (status & busy) != 0 {
        return "busy";
    }
    "ready"
}

fn printer_diagnosis(
    kind: &str,
    health: &str,
    address: &str,
    port: &str,
    problems: &[&str],
    jobs: u32,
    neighbor_state: &str,
) -> String {
    if kind == "virtual" {
        return "This printer saves a document on this PC.".into();
    }
    let problem = problems
        .iter()
        .copied()
        .filter(|label| {
            !matches!(
                *label,
                "Offline" | "Not available" | "Print server offline" | "Print server unknown"
            )
        })
        .collect::<Vec<_>>()
        .join(". ");
    let where_ = if address.is_empty() { port } else { address };
    match (health, kind, neighbor_state) {
        ("offline", "network" | "shared", "Unreachable" | "Incomplete") => format!(
            "{where_} is not answering. Wake the printer and confirm it is still on this network."
        ),
        ("offline", "network" | "shared", "Reachable" | "Permanent") => format!(
            "Windows marks this printer offline, and {where_} still answers. Restart the printer, then the print spooler."
        ),
        ("offline", "network" | "shared", "Stale" | "Delay" | "Probe") => format!(
            "This printer is offline. {where_} was seen earlier and has gone quiet."
        ),
        ("offline", "network" | "shared", _) => format!(
            "This printer is offline. This PC has no recent contact with {where_}."
        ),
        ("offline", "wsd", _) => {
            "This printer is offline on a WSD port. WSD drops the printer when it sleeps or changes address. Adding it by IP address is steadier.".into()
        }
        ("offline", "usb" | "local", _) => {
            "This printer is offline. Check that it is powered on and the cable is seated.".into()
        }
        ("warning", _, "Unreachable" | "Incomplete") => {
            let lead = if problem.is_empty() { "The printer needs attention".into() } else { problem };
            format!("{lead}. {where_} is not answering.")
        }
        ("warning", _, _) => {
            if problem.is_empty() {
                "The printer needs attention.".into()
            } else if problem.ends_with('.') {
                problem
            } else {
                format!("{problem}.")
            }
        }
        ("busy", _, _) => {
            if jobs == 1 {
                "Printing, with 1 job waiting.".into()
            } else if jobs > 1 {
                format!("Printing, with {jobs} jobs waiting.")
            } else {
                "The printer is working through a job.".into()
            }
        }
        ("ready", "wsd", _) => {
            "Ready over WSD. If it vanishes, the printer may have gone to sleep.".into()
        }
        ("ready", "network" | "shared", "Unreachable" | "Incomplete") => {
            format!("The queue says ready, but {where_} is not answering. A job sent now may stall.")
        }
        ("ready", "network" | "shared", _) if !address.is_empty() => format!("Ready at {address}."),
        ("ready", "usb" | "local", _) => format!("Ready on {port}."),
        _ => "Ready.".into(),
    }
}

fn state_rank(state: &str) -> u8 {
    match state {
        "Reachable" => 0,
        "Permanent" => 1,
        "Stale" => 2,
        "Delay" => 3,
        "Probe" => 4,
        "Unreachable" => 5,
        "Incomplete" => 6,
        _ => 7,
    }
}

enum HostAddress {
    V4([u8; 4]),
    V6(String),
}

fn ip_literal(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    if text.contains(':') {
        return text
            .chars()
            .all(|symbol| symbol.is_ascii_hexdigit() || symbol == ':' || symbol == '.');
    }
    text.split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn classify_address(text: &str) -> Result<HostAddress, String> {
    let text = text.trim();
    if let Some(octets) = ipv4_octets(text) {
        if octets == [0, 0, 0, 0] || octets == [255, 255, 255, 255] {
            return Err("That address cannot be diagnosed.".into());
        }
        if (224..240).contains(&octets[0]) {
            return Err("Multicast addresses do not answer a diagnosis.".into());
        }
        return Ok(HostAddress::V4(octets));
    }
    if text.contains(':')
        && text
            .chars()
            .all(|symbol| symbol.is_ascii_hexdigit() || symbol == ':' || symbol == '.')
    {
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("ff") {
            return Err("Multicast addresses do not answer a diagnosis.".into());
        }
        return Ok(HostAddress::V6(text.to_string()));
    }
    Err("Diagnosis runs against an IP address from this page.".into())
}

fn ipv4_octets(text: &str) -> Option<[u8; 4]> {
    if !is_ipv4(text) {
        return None;
    }
    let mut octets = [0u8; 4];
    for (slot, part) in octets.iter_mut().zip(text.split('.')) {
        *slot = part.parse().ok()?;
    }
    Some(octets)
}

fn normalize_role(role: &str) -> &'static str {
    match role {
        "printer" => "printer",
        "gateway" => "gateway",
        _ => "neighbor",
    }
}

fn port_plan(role: &str) -> Vec<(u16, &'static str)> {
    match role {
        "printer" => vec![
            (9100, "JetDirect"),
            (631, "IPP"),
            (515, "LPD"),
            (80, "Web page"),
            (443, "Secure web"),
        ],
        "gateway" => vec![
            (53, "DNS"),
            (80, "Web page"),
            (443, "Secure web"),
            (22, "SSH"),
        ],
        _ => vec![
            (80, "HTTP"),
            (443, "HTTPS"),
            (445, "File sharing"),
            (3389, "Remote Desktop"),
            (22, "SSH"),
            (5357, "Web services"),
        ],
    }
}

fn ping_report(sent: u32, times: &[u32], failure: &str) -> PingReport {
    let received = times.len() as u32;
    let loss = if sent == 0 {
        0
    } else {
        sent.saturating_sub(received) * 100 / sent
    };
    let min_ms = times.iter().copied().min().unwrap_or(0);
    let avg_ms = if received == 0 {
        0
    } else {
        times.iter().sum::<u32>() / received
    };
    let max_ms = times.iter().copied().max().unwrap_or(0);
    let note = if sent == 0 {
        if failure.is_empty() {
            "Ping was not run.".into()
        } else {
            failure.into()
        }
    } else if received == 0 {
        if failure.is_empty() {
            "No replies. The host may be asleep, blocking ping, or off this network.".into()
        } else {
            failure.into()
        }
    } else if loss > 0 {
        format!("{received} of {sent} replies, {loss}% lost. The path is dropping packets.")
    } else if avg_ms >= 100 {
        format!(
            "All {sent} replies arrived. Average {avg_ms} ms is slow for a device on this network."
        )
    } else {
        format!("All {sent} replies arrived. Average {avg_ms} ms.")
    };
    PingReport {
        sent,
        received,
        loss,
        min_ms,
        avg_ms,
        max_ms,
        note,
    }
}

fn probe_summary(
    address: &str,
    name: &str,
    ping: &PingReport,
    ports: &[PortProbe],
    route: &str,
) -> String {
    let who = if name.is_empty() {
        address.to_string()
    } else {
        format!("{name} ({address})")
    };
    let reach = if ping.sent == 0 {
        ping.note.trim().trim_end_matches('.').to_string()
    } else if ping.received == 0 {
        "did not answer ping".into()
    } else if ping.loss > 0 {
        format!("answered ping with {}% lost", ping.loss)
    } else {
        format!("answered ping in {} ms", ping.avg_ms)
    };
    let open: Vec<&str> = ports
        .iter()
        .filter(|port| port.open)
        .map(|port| port.label.as_str())
        .collect();
    let services = if ports.is_empty() {
        String::new()
    } else if open.is_empty() {
        "No common service ports accepted a connection.".into()
    } else {
        format!("Open: {}.", open.join(", "))
    };
    let path = if route.is_empty() {
        String::new()
    } else {
        format!(" {route}")
    };
    format!("{who} {reach}.{path} {services}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn network_summary(gateways: &[GatewayCheck], dns: &[DnsCheck]) -> String {
    if gateways.is_empty() && dns.is_empty() {
        return "No gateway or DNS server is configured.".into();
    }
    let gateway_ok = gateways
        .iter()
        .filter(|item| item.ping.received > 0)
        .count();
    let dns_ok = dns.iter().filter(|item| item.answered).count();
    let mut parts = Vec::new();
    if !gateways.is_empty() {
        parts.push(format!(
            "{gateway_ok} of {} gateways answered",
            gateways.len()
        ));
    }
    if !dns.is_empty() {
        parts.push(format!(
            "{dns_ok} of {} DNS servers resolved a name",
            dns.len()
        ));
    }
    let lead = parts.join(", and ");
    if !gateways.is_empty()
        && gateway_ok == gateways.len()
        && (dns.is_empty() || dns_ok == dns.len())
    {
        format!("{lead}. This PC can reach its network.")
    } else if !gateways.is_empty() && gateway_ok == 0 {
        format!("{lead}. The gateway is not answering, so other devices will fail too.")
    } else {
        format!("{lead}.")
    }
}

fn parse_mac(text: &str) -> Result<[u8; 6], String> {
    let hex: String = text
        .chars()
        .filter(|symbol| symbol.is_ascii_hexdigit())
        .collect();
    if hex.len() != 12 {
        return Err("That device has no MAC address to wake.".into());
    }
    let mut bytes = [0u8; 6];
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
            .map_err(|_| "That MAC address is not valid.".to_string())?;
    }
    if bytes == [0; 6] {
        return Err("That device has no MAC address to wake.".into());
    }
    if bytes[0] & 1 == 1 {
        return Err("That address is a group address, so it cannot be woken.".into());
    }
    Ok(bytes)
}

fn magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut packet = [0u8; 102];
    packet[..6].fill(0xff);
    for index in 0..16 {
        packet[6 + index * 6..12 + index * 6].copy_from_slice(&mac);
    }
    packet
}

const DNS_PROBE_NAME: &str = "dns.msftncsi.com";

fn dns_query_packet(id: u16, name: &str) -> Vec<u8> {
    let mut packet = Vec::new();
    packet.extend(id.to_be_bytes());
    packet.extend(0x0100u16.to_be_bytes());
    packet.extend(1u16.to_be_bytes());
    packet.extend([0u8; 6]);
    for label in name.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            continue;
        }
        packet.push(bytes.len() as u8);
        packet.extend(bytes);
    }
    packet.push(0);
    packet.extend(1u16.to_be_bytes());
    packet.extend(1u16.to_be_bytes());
    packet
}

fn dns_has_answer(buf: &[u8]) -> bool {
    if buf.len() < 12 {
        return false;
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    let rcode = flags & 0x000f;
    let answers = u16::from_be_bytes([buf[6], buf[7]]);
    rcode == 0 && answers > 0
}

fn ptr_name(octets: [u8; 4]) -> String {
    format!(
        "{}.{}.{}.{}.in-addr.arpa",
        octets[3], octets[2], octets[1], octets[0]
    )
}

fn win_error(action: &str, code: u32) -> String {
    let hint = match code {
        5 => "Administrator rights are required.",
        87 => "Windows rejected one of the values.",
        1062 => "The Windows service for that radio is stopped.",
        1168 => "That adapter or profile is no longer there.",
        5023 => "The radio is not ready.",
        _ => "",
    };
    if hint.is_empty() {
        format!("Couldn't {action} (error {code}).")
    } else {
        format!("Couldn't {action}. {hint} ({code})")
    }
}

#[cfg(windows)]
mod win {
    use super::{
        BluetoothDevice, BluetoothRadio, BluetoothSnapshot, DNS_PROBE_NAME, DeviceProbe, DnsCheck,
        GatewayCheck, HostAddress, LanNeighbor, LanSnapshot, NetworkAdapter, NetworkCheck,
        PingReport, PortProbe, PrinterFacts, WakeResult, WifiConnectRequest, WifiInterface,
        WifiNetwork, WifiSnapshot, WifiStation, adapter_kind, adapter_status, assemble_printer,
        band_label, bluetooth_kind, cipher_label, dns_has_answer, dns_query_packet, format_ipv6,
        format_mac, health_rank, interface_state, link_speed, magic_packet, manufacturer_name,
        neighbor_state, network_summary, phy_label, phy_rank, ping_report, port_plan,
        probe_summary, ptr_name, security_label, state_rank, wifi_channel, win_error, xml_escape,
    };
    use std::collections::HashMap;
    use windows::Win32::Devices::Bluetooth::{
        BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
        BLUETOOTH_RADIO_INFO, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
        BluetoothFindFirstRadio, BluetoothFindNextDevice, BluetoothFindNextRadio,
        BluetoothFindRadioClose, BluetoothGetRadioInfo, BluetoothIsConnectable,
        BluetoothIsDiscoverable,
    };
    use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, SYSTEMTIME};
    use windows::Win32::Graphics::Printing::{
        EnumPrintersW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_2W,
    };
    use windows::Win32::NetworkManagement::Dns::{
        DNS_QUERY_STANDARD, DNS_RECORDA, DNS_TYPE_A, DNS_TYPE_PTR, DnsFree, DnsFreeRecordList,
        DnsQuery_A,
    };
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, GetBestRoute2, GetIpNetTable2, ICMP_ECHO_REPLY,
        IP_ADAPTER_ADDRESSES_LH, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, MIB_IPFORWARD_ROW2,
        MIB_IPNET_TABLE2,
    };
    use windows::Win32::NetworkManagement::WiFi::{
        DOT11_SSID, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
        WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_ADHOC_PROFILES,
        WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_MANUAL_HIDDEN_PROFILES, WLAN_BSS_ENTRY, WLAN_BSS_LIST,
        WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanConnect,
        WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
        WlanGetNetworkBssList, WlanOpenHandle, WlanReasonCodeToString, WlanScan, WlanSetProfile,
        dot11_BSS_type_any, dot11_BSS_type_infrastructure, wlan_connection_mode_profile,
    };
    use windows::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, FD_SET, FIONBIO, IN_ADDR_0_0, IPPROTO_TCP, IPPROTO_UDP,
        SO_BROADCAST, SO_ERROR, SOCK_DGRAM, SOCK_STREAM, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
        SOCKADDR_INET, SOCKET_ADDRESS, SOL_SOCKET, TIMEVAL, WSADATA, WSAEWOULDBLOCK,
        WSAGetLastError, WSAStartup, closesocket, connect, getsockopt, inet_pton, ioctlsocket,
        recvfrom, select, sendto, setsockopt, socket,
    };
    use windows::core::{BOOL, GUID, PCSTR, PCWSTR, PWSTR};

    const LIST_FLAGS: u32 = WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_ADHOC_PROFILES
        | WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_MANUAL_HIDDEN_PROFILES;

    struct Client(HANDLE);

    impl Drop for Client {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    WlanCloseHandle(self.0, None);
                }
            }
        }
    }

    struct RawInterface {
        guid: GUID,
        id: String,
        name: String,
        state: i32,
    }

    struct DraftNetwork {
        id: String,
        interface_id: String,
        interface_name: String,
        ssid: String,
        ssid_key: String,
        hidden: bool,
        profile: String,
        connected: bool,
        secured: bool,
        security: String,
        cipher: String,
        signal: u32,
        connectable: bool,
        phy_rank: i32,
        phy: String,
        stations: Vec<StationDraft>,
    }

    #[derive(Clone)]
    struct StationDraft {
        station: WifiStation,
        phy_rank: i32,
    }

    pub(super) fn wifi_snapshot(scan: bool) -> Result<WifiSnapshot, String> {
        let client = open_wlan()?;
        let interfaces = enum_interfaces(&client)?;
        let mut scanned = false;
        if scan {
            let mut started = false;
            for interface in &interfaces {
                let code = unsafe { WlanScan(client.0, &interface.guid, None, None, None) };
                if code == 0 {
                    started = true;
                }
            }
            if started {
                std::thread::sleep(std::time::Duration::from_millis(2200));
                scanned = true;
            }
        }
        let mut networks = Vec::new();
        for interface in &interfaces {
            networks.extend(networks_for(&client, interface));
        }
        networks.sort_by(|left, right| {
            right
                .connected
                .cmp(&left.connected)
                .then(right.signal.cmp(&left.signal))
                .then(left.ssid.to_lowercase().cmp(&right.ssid.to_lowercase()))
        });
        let public_interfaces = interfaces
            .iter()
            .map(|interface| WifiInterface {
                id: interface.id.clone(),
                name: interface.name.clone(),
                state: interface_state(interface.state).into(),
            })
            .collect();
        Ok(WifiSnapshot {
            interfaces: public_interfaces,
            networks: networks.into_iter().map(finish_network).collect(),
            scanned,
        })
    }

    pub(super) fn wifi_connect(request: WifiConnectRequest) -> Result<(), String> {
        let client = open_wlan()?;
        let interfaces = enum_interfaces(&client)?;
        let guid = parse_guid(request.interface_id.trim())?;
        if !interfaces
            .iter()
            .any(|interface| same_guid(interface.guid, guid))
        {
            return Err("That Wi-Fi adapter is no longer available.".into());
        }
        let profile = request.profile.trim();
        let ssid = request.ssid.trim();
        let profile_name = if !profile.is_empty() {
            profile.to_string()
        } else if request.open {
            if ssid.is_empty() {
                return Err("That network is hidden. A saved profile is required.".into());
            }
            if ssid.as_bytes().len() > 32 || ssid.chars().any(char::is_control) {
                return Err("That network name cannot be used for a new profile.".into());
            }
            save_open_profile(&client, &guid, ssid)?;
            ssid.to_string()
        } else {
            return Err("Windows has no saved profile for that network. Join it once from Windows, then it can be connected from here.".into());
        };
        if profile_name.chars().count() > 255 {
            return Err("That profile name is too long.".into());
        }
        let wide = crate::storage::wide(&profile_name);
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(wide.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        let code = unsafe { WlanConnect(client.0, &guid, &params, None) };
        if code != 0 {
            return Err(win_error("connect to that network", code));
        }
        Ok(())
    }

    pub(super) fn wifi_disconnect(interface_id: &str) -> Result<(), String> {
        let client = open_wlan()?;
        let interfaces = enum_interfaces(&client)?;
        let guid = parse_guid(interface_id.trim())?;
        if !interfaces
            .iter()
            .any(|interface| same_guid(interface.guid, guid))
        {
            return Err("That Wi-Fi adapter is no longer available.".into());
        }
        let code = unsafe { WlanDisconnect(client.0, &guid, None) };
        if code != 0 {
            return Err(win_error("disconnect Wi-Fi", code));
        }
        Ok(())
    }

    pub(super) fn bluetooth_snapshot(inquiry: bool) -> Result<BluetoothSnapshot, String> {
        let radios = bluetooth_radios();
        let mut devices = bluetooth_devices(inquiry)?;
        devices.sort_by(|left, right| {
            right
                .connected
                .cmp(&left.connected)
                .then(right.remembered.cmp(&left.remembered))
                .then(left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then(left.address.cmp(&right.address))
        });
        let note = if radios.is_empty() {
            "No Bluetooth radio is available. Turn the radio on and refresh.".into()
        } else {
            String::new()
        };
        Ok(BluetoothSnapshot {
            radios,
            devices,
            note,
            inquired: inquiry,
        })
    }

    pub(super) fn lan_snapshot() -> Result<LanSnapshot, String> {
        let mut adapters = read_adapters()?;
        adapters.sort_by(|left, right| {
            let rank = |status: &str| if status == "Up" { 0 } else { 1 };
            rank(&left.status)
                .cmp(&rank(&right.status))
                .then(left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        let mut neighbors = read_neighbors()?;
        neighbors.sort_by(|left, right| {
            state_rank(&left.state)
                .cmp(&state_rank(&right.state))
                .then(left.address.cmp(&right.address))
        });
        let (mut printers, printer_note) = match read_printers() {
            Ok(facts) => (
                facts
                    .into_iter()
                    .map(|facts| assemble_printer(facts, &neighbors))
                    .collect::<Vec<_>>(),
                String::new(),
            ),
            Err(error) => (Vec::new(), error),
        };
        printers.sort_by(|left, right| {
            health_rank(&left.health)
                .cmp(&health_rank(&right.health))
                .then(right.is_default.cmp(&left.is_default))
                .then(left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        Ok(LanSnapshot {
            adapters,
            neighbors,
            printers,
            printer_note,
        })
    }

    fn read_printers() -> Result<Vec<PrinterFacts>, String> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut needed = 0u32;
        let mut returned = 0u32;
        let probe =
            unsafe { EnumPrintersW(flags, PCWSTR::null(), 2, None, &mut needed, &mut returned) };
        if needed == 0 {
            return match probe {
                Ok(()) => Ok(Vec::new()),
                Err(error) => Err(printer_failure(error)),
            };
        }
        let mut words = vec![0u64; (needed as usize).div_ceil(8) + 1];
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), needed as usize)
        };
        unsafe {
            EnumPrintersW(
                flags,
                PCWSTR::null(),
                2,
                Some(bytes),
                &mut needed,
                &mut returned,
            )
        }
        .map_err(printer_failure)?;
        if returned == 0 {
            return Ok(Vec::new());
        }
        let infos = unsafe {
            std::slice::from_raw_parts(words.as_ptr().cast::<PRINTER_INFO_2W>(), returned as usize)
        };
        let mut printers = Vec::new();
        for info in infos {
            let name = wide_string(info.pPrinterName);
            if name.is_empty() {
                continue;
            }
            printers.push(PrinterFacts {
                name,
                driver: wide_string(info.pDriverName),
                port: wide_string(info.pPortName),
                location: wide_string(info.pLocation),
                comment: wide_string(info.pComment),
                status: info.Status,
                attributes: info.Attributes,
                jobs: info.cJobs,
            });
        }
        Ok(printers)
    }

    fn printer_failure(error: windows::core::Error) -> String {
        let raw = error.code().0 as u32;
        let win32 = if raw & 0xFFFF0000 == 0x80070000 {
            raw & 0xFFFF
        } else {
            raw
        };
        if win32 == 1722 {
            return "The print spooler is not running, so printers could not be read.".into();
        }
        format!("Couldn't read printers. {error}")
    }

    fn open_wlan() -> Result<Client, String> {
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        let code = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
        if code != 0 {
            return Err(win_error("open Wi-Fi", code));
        }
        Ok(Client(handle))
    }

    fn enum_interfaces(client: &Client) -> Result<Vec<RawInterface>, String> {
        let mut list = std::ptr::null_mut();
        let code = unsafe { WlanEnumInterfaces(client.0, None, &mut list) };
        if code != 0 {
            return Err(win_error("list Wi-Fi adapters", code));
        }
        let interfaces = read_interface_list(list);
        free_wlan(list.cast());
        Ok(interfaces)
    }

    fn read_interface_list(list: *mut WLAN_INTERFACE_INFO_LIST) -> Vec<RawInterface> {
        if list.is_null() {
            return Vec::new();
        }
        unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let first = (*list).InterfaceInfo.as_ptr();
            (0..count)
                .map(|index| {
                    let info = &*first.add(index);
                    let name = crate::storage::from_wide(&info.strInterfaceDescription);
                    RawInterface {
                        guid: info.InterfaceGuid,
                        id: format_guid(info.InterfaceGuid),
                        name,
                        state: info.isState.0,
                    }
                })
                .collect()
        }
    }

    fn networks_for(client: &Client, interface: &RawInterface) -> Vec<DraftNetwork> {
        let available = available_networks(client, interface);
        let stations = bss_map(client, interface);
        let mut drafts = Vec::new();
        for network in available {
            let attached = stations.get(&network.ssid_key).cloned().unwrap_or_default();
            let mut draft = network;
            draft.stations = attached;
            upsert(&mut drafts, draft);
        }
        drafts
    }

    fn available_networks(client: &Client, interface: &RawInterface) -> Vec<DraftNetwork> {
        let mut list = std::ptr::null_mut();
        let code = unsafe {
            WlanGetAvailableNetworkList(client.0, &interface.guid, LIST_FLAGS, None, &mut list)
        };
        if code != 0 || list.is_null() {
            free_wlan(list.cast());
            return Vec::new();
        }
        let drafts = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let first = (*list).Network.as_ptr();
            (0..count)
                .map(|index| draft_from_available(&*first.add(index), interface))
                .collect()
        };
        free_wlan(list.cast());
        drafts
    }

    fn draft_from_available(
        network: &WLAN_AVAILABLE_NETWORK,
        interface: &RawInterface,
    ) -> DraftNetwork {
        let ssid_key = ssid_key(&network.dot11Ssid);
        let ssid = ssid_text(&network.dot11Ssid);
        let hidden = network.dot11Ssid.uSSIDLength == 0;
        let secured = network.bSecurityEnabled.as_bool();
        let security = security_label(network.dot11DefaultAuthAlgorithm.0, secured);
        let profile = crate::storage::from_wide(&network.strProfileName);
        let has_profile =
            (network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0 && !profile.is_empty();
        let phy_count = (network.uNumberOfPhyTypes as usize).min(network.dot11PhyTypes.len());
        let mut best_phy = 0i32;
        let mut best_rank = 0i32;
        for phy in &network.dot11PhyTypes[..phy_count] {
            let rank = phy_rank(phy.0);
            if rank > best_rank {
                best_rank = rank;
                best_phy = phy.0;
            }
        }
        DraftNetwork {
            id: format!("{}\u{1e}{ssid_key}\u{1e}{security}", interface.id),
            interface_id: interface.id.clone(),
            interface_name: interface.name.clone(),
            ssid,
            ssid_key,
            hidden,
            profile: if has_profile { profile } else { String::new() },
            connected: (network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0,
            secured,
            security,
            cipher: cipher_label(network.dot11DefaultCipherAlgorithm.0),
            signal: network.wlanSignalQuality.min(100),
            connectable: network.bNetworkConnectable.as_bool(),
            phy_rank: best_rank,
            phy: phy_label(best_phy).into(),
            stations: Vec::new(),
        }
    }

    fn bss_map(client: &Client, interface: &RawInterface) -> HashMap<String, Vec<StationDraft>> {
        let mut list: *mut WLAN_BSS_LIST = std::ptr::null_mut();
        let code = unsafe {
            WlanGetNetworkBssList(
                client.0,
                &interface.guid,
                None,
                dot11_BSS_type_any,
                false,
                None,
                &mut list,
            )
        };
        if code != 0 || list.is_null() {
            free_wlan(list.cast());
            return HashMap::new();
        }
        let mut map: HashMap<String, Vec<StationDraft>> = HashMap::new();
        unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let first = (*list).wlanBssEntries.as_ptr();
            for index in 0..count {
                let entry = &*first.add(index);
                if let Some(station) = station_from_bss(entry) {
                    map.entry(ssid_key(&entry.dot11Ssid))
                        .or_default()
                        .push(station);
                }
            }
        }
        free_wlan(list.cast());
        map
    }

    fn station_from_bss(entry: &WLAN_BSS_ENTRY) -> Option<StationDraft> {
        if entry.dot11Bssid.iter().all(|byte| *byte == 0) {
            return None;
        }
        let frequency = entry.ulChCenterFrequency / 1000;
        let rank = phy_rank(entry.dot11BssPhyType.0);
        Some(StationDraft {
            phy_rank: rank,
            station: WifiStation {
                bssid: format_mac(&entry.dot11Bssid),
                rssi: entry.lRssi,
                signal: entry.uLinkQuality.min(100),
                channel: wifi_channel(frequency).unwrap_or(0),
                frequency_mhz: frequency,
                band: band_label(frequency).into(),
                phy: phy_label(entry.dot11BssPhyType.0).into(),
            },
        })
    }

    fn upsert(drafts: &mut Vec<DraftNetwork>, incoming: DraftNetwork) {
        if let Some(existing) = drafts.iter_mut().find(|item| item.id == incoming.id) {
            if incoming.signal > existing.signal {
                existing.signal = incoming.signal;
            }
            if incoming.connected {
                existing.connected = true;
            }
            if existing.profile.is_empty() {
                existing.profile = incoming.profile;
            }
            existing.connectable = existing.connectable || incoming.connectable;
            if incoming.phy_rank > existing.phy_rank {
                existing.phy_rank = incoming.phy_rank;
                existing.phy = incoming.phy;
            }
            for station in incoming.stations {
                if let Some(found) = existing
                    .stations
                    .iter_mut()
                    .find(|item| item.station.bssid == station.station.bssid)
                {
                    if station.station.rssi > found.station.rssi {
                        *found = station;
                    }
                } else {
                    existing.stations.push(station);
                }
            }
            return;
        }
        drafts.push(incoming);
    }

    fn finish_network(mut draft: DraftNetwork) -> WifiNetwork {
        draft
            .stations
            .sort_by(|left, right| right.station.rssi.cmp(&left.station.rssi));
        if let Some(best) = draft.stations.iter().max_by_key(|station| station.phy_rank) {
            if best.phy_rank > draft.phy_rank && !best.station.phy.is_empty() {
                draft.phy = best.station.phy.clone();
            }
        }
        let lead = draft.stations.first();
        let can_connect =
            draft.connectable && (!draft.profile.is_empty() || (!draft.secured && !draft.hidden));
        WifiNetwork {
            id: draft.id,
            interface_id: draft.interface_id,
            interface_name: draft.interface_name,
            ssid: draft.ssid,
            hidden: draft.hidden,
            profile: draft.profile,
            connected: draft.connected,
            secured: draft.secured,
            security: draft.security,
            cipher: draft.cipher,
            signal: draft.signal,
            connectable: draft.connectable,
            can_connect,
            band: lead
                .map(|station| station.station.band.clone())
                .unwrap_or_default(),
            channel: lead.map(|station| station.station.channel).unwrap_or(0),
            phy: draft.phy,
            rssi: lead.map(|station| station.station.rssi),
            stations: draft
                .stations
                .into_iter()
                .map(|station| station.station)
                .collect(),
        }
    }

    fn save_open_profile(client: &Client, guid: &GUID, ssid: &str) -> Result<(), String> {
        let xml = open_profile_xml(ssid);
        let wide = crate::storage::wide(&xml);
        let mut reason = 0u32;
        let code = unsafe {
            WlanSetProfile(
                client.0,
                guid,
                2,
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                true,
                None,
                &mut reason,
            )
        };
        if code != 0 {
            let detail = if reason == 0 {
                String::new()
            } else {
                reason_text(reason)
            };
            let base = win_error("save an open-network profile", code);
            if detail.is_empty() {
                return Err(base);
            }
            return Err(format!("{base} {detail}"));
        }
        Ok(())
    }

    fn open_profile_xml(ssid: &str) -> String {
        let name = xml_escape(ssid);
        let hex = ssid
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>();
        format!(
            r#"<?xml version="1.0"?>
<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">
  <name>{name}</name>
  <SSIDConfig>
    <SSID>
      <hex>{hex}</hex>
      <name>{name}</name>
    </SSID>
  </SSIDConfig>
  <connectionType>ESS</connectionType>
  <connectionMode>manual</connectionMode>
  <MSM>
    <security>
      <authEncryption>
        <authentication>open</authentication>
        <encryption>none</encryption>
        <useOneX>false</useOneX>
      </authEncryption>
    </security>
  </MSM>
</WLANProfile>"#
        )
    }

    fn reason_text(reason: u32) -> String {
        let buffer = [0u16; 256];
        let code = unsafe { WlanReasonCodeToString(reason, &buffer, None) };
        if code != 0 {
            return String::new();
        }
        crate::storage::from_wide(&buffer)
    }

    fn ssid_text(ssid: &DOT11_SSID) -> String {
        let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
        if len == 0 {
            return String::new();
        }
        String::from_utf8_lossy(&ssid.ucSSID[..len])
            .trim_matches('\0')
            .to_string()
    }

    fn ssid_key(ssid: &DOT11_SSID) -> String {
        let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
        ssid.ucSSID[..len]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn bluetooth_radios() -> Vec<BluetoothRadio> {
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut radio = HANDLE::default();
        let find = match unsafe { BluetoothFindFirstRadio(&params, &mut radio) } {
            Ok(find) => find,
            Err(_) => return Vec::new(),
        };
        let mut radios = Vec::new();
        loop {
            radios.push(read_radio(radio));
            if !radio.is_invalid() {
                unsafe {
                    let _ = CloseHandle(radio);
                }
            }
            radio = HANDLE::default();
            if unsafe { BluetoothFindNextRadio(find, &mut radio) }.is_err() {
                break;
            }
        }
        unsafe {
            let _ = BluetoothFindRadioClose(find);
        }
        radios.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
        radios
    }

    fn read_radio(radio: HANDLE) -> BluetoothRadio {
        let mut info = BLUETOOTH_RADIO_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_RADIO_INFO>() as u32,
            ..Default::default()
        };
        let code = unsafe { BluetoothGetRadioInfo(radio, &mut info) };
        let name = if code == 0 {
            crate::storage::from_wide(&info.szName)
        } else {
            String::new()
        };
        let address = if code == 0 {
            bluetooth_address(unsafe { info.address.Anonymous.rgBytes })
        } else {
            String::new()
        };
        let manufacturer = if code == 0 {
            manufacturer_name(info.manufacturer)
        } else {
            String::new()
        };
        BluetoothRadio {
            name: if name.is_empty() {
                "Bluetooth radio".into()
            } else {
                name
            },
            address,
            connectable: unsafe { BluetoothIsConnectable(Some(radio)) }.as_bool(),
            discoverable: unsafe { BluetoothIsDiscoverable(Some(radio)) }.as_bool(),
            manufacturer,
        }
    }

    fn bluetooth_devices(inquiry: bool) -> Result<Vec<BluetoothDevice>, String> {
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL::from(true),
            fReturnRemembered: BOOL::from(true),
            fReturnUnknown: BOOL::from(inquiry),
            fReturnConnected: BOOL::from(true),
            fIssueInquiry: BOOL::from(inquiry),
            cTimeoutMultiplier: if inquiry { 8 } else { 0 },
            hRadio: HANDLE::default(),
        };
        let mut info = blank_device();
        let find = match unsafe { BluetoothFindFirstDevice(&params, &mut info) } {
            Ok(find) => find,
            Err(error) => {
                if inquiry {
                    return Err(format!("Couldn't scan for Bluetooth devices. {error}"));
                }
                return Ok(Vec::new());
            }
        };
        let mut by_address: HashMap<String, BluetoothDevice> = HashMap::new();
        loop {
            let device = device_from_info(&info);
            if !device.address.is_empty() {
                let replace = match by_address.get(&device.address) {
                    Some(current) => prefer_device(&device, current),
                    None => true,
                };
                if replace {
                    by_address.insert(device.address.clone(), device);
                }
            }
            info = blank_device();
            if unsafe { BluetoothFindNextDevice(find, &mut info) }.is_err() {
                break;
            }
        }
        unsafe {
            let _ = BluetoothFindDeviceClose(find);
        }
        Ok(by_address.into_values().collect())
    }

    fn blank_device() -> BLUETOOTH_DEVICE_INFO {
        BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        }
    }

    fn device_from_info(info: &BLUETOOTH_DEVICE_INFO) -> BluetoothDevice {
        let (kind, kind_label) = bluetooth_kind(info.ulClassofDevice);
        BluetoothDevice {
            name: crate::storage::from_wide(&info.szName),
            address: bluetooth_address(unsafe { info.Address.Anonymous.rgBytes }),
            kind,
            kind_label,
            connected: info.fConnected.as_bool(),
            remembered: info.fRemembered.as_bool(),
            authenticated: info.fAuthenticated.as_bool(),
            last_seen: system_time_label(info.stLastSeen),
            last_used: system_time_label(info.stLastUsed),
        }
    }

    fn prefer_device(incoming: &BluetoothDevice, current: &BluetoothDevice) -> bool {
        let score = |device: &BluetoothDevice| {
            (u8::from(device.connected) << 2)
                | (u8::from(!device.name.is_empty()) << 1)
                | u8::from(device.remembered || device.authenticated)
        };
        score(incoming) > score(current)
    }

    fn bluetooth_address(bytes: [u8; 6]) -> String {
        let mut reversed = bytes;
        reversed.reverse();
        format_mac(&reversed)
    }

    fn system_time_label(time: SYSTEMTIME) -> String {
        if time.wYear < 2000 {
            return String::new();
        }
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute
        )
    }

    fn read_adapters() -> Result<Vec<NetworkAdapter>, String> {
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_INCLUDE_GATEWAYS;
        let family = u32::from(AF_UNSPEC.0);
        let mut size = 16_000u32;
        let mut code = unsafe { GetAdaptersAddresses(family, flags, None, None, &mut size) };
        if code != 0 && code != 111 {
            return Err(win_error("read network adapters", code));
        }
        if size == 0 {
            return Ok(Vec::new());
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8) + 2];
        code = unsafe {
            GetAdaptersAddresses(
                family,
                flags,
                None,
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
            )
        };
        if code != 0 {
            return Err(win_error("read network adapters", code));
        }
        let mut adapters = Vec::new();
        let mut current = buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        let mut guard = 0u32;
        while !current.is_null() && guard < 512 {
            let adapter = unsafe { &*current };
            adapters.push(adapter_from(adapter));
            current = adapter.Next;
            guard += 1;
        }
        Ok(adapters)
    }

    fn adapter_from(adapter: &IP_ADAPTER_ADDRESSES_LH) -> NetworkAdapter {
        let name = wide_string(adapter.FriendlyName);
        let description = wide_string(adapter.Description);
        let mac_len = (adapter.PhysicalAddressLength as usize).min(adapter.PhysicalAddress.len());
        let if_index = unsafe { adapter.Anonymous1.Anonymous.IfIndex };
        let mut addresses = Vec::new();
        let mut unicast = adapter.FirstUnicastAddress;
        let mut guard = 0u32;
        while !unicast.is_null() && guard < 64 {
            let row = unsafe { &*unicast };
            let dad = row.DadState.0;
            if dad != 0 && dad != 1 && dad != 2 {
                if let Some(text) = socket_text(row.Address) {
                    if !addresses.contains(&text) {
                        addresses.push(text);
                    }
                }
            }
            unicast = row.Next;
            guard += 1;
        }
        addresses.sort_by_key(|address| if address.contains(':') { 1 } else { 0 });
        let mut dns_servers = Vec::new();
        let mut dns = adapter.FirstDnsServerAddress;
        guard = 0;
        while !dns.is_null() && guard < 16 {
            let row = unsafe { &*dns };
            if let Some(text) = socket_text(row.Address) {
                if !dns_servers.contains(&text) {
                    dns_servers.push(text);
                }
            }
            dns = row.Next;
            guard += 1;
        }
        dns_servers.sort_by_key(|address| if address.contains(':') { 1 } else { 0 });
        let mut gateway = String::new();
        let mut gateways = adapter.FirstGatewayAddress;
        guard = 0;
        while !gateways.is_null() && guard < 16 {
            let row = unsafe { &*gateways };
            if let Some(text) = socket_text(row.Address) {
                if gateway.is_empty() || !text.contains(':') && gateway.contains(':') {
                    gateway = text;
                }
            }
            gateways = row.Next;
            guard += 1;
        }
        let bits = if adapter.TransmitLinkSpeed > 0 {
            adapter.TransmitLinkSpeed
        } else {
            adapter.ReceiveLinkSpeed
        };
        NetworkAdapter {
            name: if name.is_empty() {
                description.clone()
            } else {
                name
            },
            description,
            kind: adapter_kind(adapter.IfType).into(),
            status: adapter_status(adapter.OperStatus.0).into(),
            mac: if mac_len == 0 {
                String::new()
            } else {
                format_mac(&adapter.PhysicalAddress[..mac_len])
            },
            addresses,
            gateway,
            speed: link_speed(bits),
            mtu: adapter.Mtu,
            if_index,
            dns_suffix: wide_string(adapter.DnsSuffix),
            dns_servers,
        }
    }

    fn read_neighbors() -> Result<Vec<LanNeighbor>, String> {
        let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
        let error = unsafe { GetIpNetTable2(AF_UNSPEC, &mut table) };
        if error.0 != 0 {
            return Err(win_error("read LAN neighbors", error.0));
        }
        let neighbors = if table.is_null() {
            Vec::new()
        } else {
            neighbors_from(table)
        };
        if !table.is_null() {
            unsafe { FreeMibTable(table.cast()) };
        }
        Ok(neighbors)
    }

    fn neighbors_from(table: *mut MIB_IPNET_TABLE2) -> Vec<LanNeighbor> {
        unsafe {
            let count = (*table).NumEntries as usize;
            let first = (*table).Table.as_ptr();
            let mut neighbors = Vec::new();
            for index in 0..count {
                if let Some(neighbor) = neighbor_from(&*first.add(index)) {
                    neighbors.push(neighbor);
                }
            }
            neighbors
        }
    }

    fn neighbor_from(
        row: &windows::Win32::NetworkManagement::IpHelper::MIB_IPNET_ROW2,
    ) -> Option<LanNeighbor> {
        let family = unsafe { row.Address.si_family };
        let (address, family_name, ip_multicast) = if family == AF_INET {
            let addr = unsafe { row.Address.Ipv4.sin_addr };
            let bytes = unsafe { addr.S_un.S_un_b };
            if bytes.s_b1 == 0
                || bytes.s_b1 == 255 && bytes.s_b2 == 255 && bytes.s_b3 == 255 && bytes.s_b4 == 255
            {
                return None;
            }
            let text = format!(
                "{}.{}.{}.{}",
                bytes.s_b1, bytes.s_b2, bytes.s_b3, bytes.s_b4
            );
            (text, "ipv4", bytes.s_b1 >= 224 && bytes.s_b1 <= 239)
        } else if family == AF_INET6 {
            let bytes = unsafe { row.Address.Ipv6.sin6_addr.u.Byte };
            if bytes.iter().all(|byte| *byte == 0) {
                return None;
            }
            (format_ipv6(bytes), "ipv6", bytes[0] == 0xff)
        } else {
            return None;
        };
        let len = (row.PhysicalAddressLength as usize).min(row.PhysicalAddress.len());
        let mac_bytes = &row.PhysicalAddress[..len];
        let mac_multicast = mac_bytes.first().is_some_and(|byte| (byte & 1) == 1);
        Some(LanNeighbor {
            address,
            family: family_name.into(),
            mac: if len == 0 {
                String::new()
            } else {
                format_mac(mac_bytes)
            },
            state: neighbor_state(row.State.0).into(),
            router: (unsafe { row.Anonymous.Flags } & 1) != 0,
            multicast: ip_multicast || mac_multicast,
            interface_index: row.InterfaceIndex,
        })
    }

    fn socket_text(address: SOCKET_ADDRESS) -> Option<String> {
        if address.lpSockaddr.is_null() {
            return None;
        }
        unsafe {
            let family = (*address.lpSockaddr).sa_family;
            if family == AF_INET {
                let value = &*(address.lpSockaddr as *const SOCKADDR_IN);
                let bytes = value.sin_addr.S_un.S_un_b;
                if bytes.s_b1 == 0 {
                    return None;
                }
                return Some(format!(
                    "{}.{}.{}.{}",
                    bytes.s_b1, bytes.s_b2, bytes.s_b3, bytes.s_b4
                ));
            }
            if family == AF_INET6 {
                let value = &*(address.lpSockaddr as *const SOCKADDR_IN6);
                let bytes = value.sin6_addr.u.Byte;
                if bytes.iter().all(|byte| *byte == 0) || bytes[0] == 0xff {
                    return None;
                }
                return Some(format_ipv6(bytes));
            }
        }
        None
    }

    fn wide_string(value: PWSTR) -> String {
        if value.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(unsafe { value.as_wide() })
    }

    fn format_guid(guid: GUID) -> String {
        format!(
            "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            guid.data1,
            guid.data2,
            guid.data3,
            guid.data4[0],
            guid.data4[1],
            guid.data4[2],
            guid.data4[3],
            guid.data4[4],
            guid.data4[5],
            guid.data4[6],
            guid.data4[7],
        )
    }

    fn parse_guid(text: &str) -> Result<GUID, String> {
        let hex: String = text.chars().filter(|ch| ch.is_ascii_hexdigit()).collect();
        if hex.len() != 32 {
            return Err("That Wi-Fi adapter id is not valid.".into());
        }
        let chunk = |start: usize, end: usize| {
            u32::from_str_radix(&hex[start..end], 16)
                .map_err(|_| "That Wi-Fi adapter id is not valid.".to_string())
        };
        let data1 = chunk(0, 8)?;
        let data2 = chunk(8, 12)? as u16;
        let data3 = chunk(12, 16)? as u16;
        let mut data4 = [0u8; 8];
        for (index, byte) in data4.iter_mut().enumerate() {
            let start = 16 + index * 2;
            *byte = u8::from_str_radix(&hex[start..start + 2], 16)
                .map_err(|_| "That Wi-Fi adapter id is not valid.".to_string())?;
        }
        Ok(GUID {
            data1,
            data2,
            data3,
            data4,
        })
    }

    fn same_guid(left: GUID, right: GUID) -> bool {
        left.data1 == right.data1
            && left.data2 == right.data2
            && left.data3 == right.data3
            && left.data4 == right.data4
    }

    fn free_wlan(memory: *const core::ffi::c_void) {
        if !memory.is_null() {
            unsafe { WlanFreeMemory(memory) };
        }
    }

    #[link(name = "dnsapi")]
    unsafe extern "system" {
        fn DnsFlushResolverCache() -> BOOL;
    }

    pub(super) fn resolve_host(name: &str) -> Result<HostAddress, String> {
        let name = name.trim();
        if name.is_empty() || name.len() > 253 || name.chars().any(char::is_control) {
            return Err("That name cannot be looked up.".into());
        }
        let encoded = std::ffi::CString::new(name)
            .map_err(|_| "That name cannot be looked up.".to_string())?;
        let mut records: *mut DNS_RECORDA = std::ptr::null_mut();
        let error = unsafe {
            DnsQuery_A(
                PCSTR(encoded.as_ptr().cast()),
                DNS_TYPE_A,
                DNS_QUERY_STANDARD,
                None,
                &mut records,
                None,
            )
        };
        if error.0 != 0 || records.is_null() {
            return Err(format!("Couldn't resolve {name}."));
        }
        let mut found = None;
        let mut current = records;
        while !current.is_null() {
            let record = unsafe { &*current };
            if record.wType == DNS_TYPE_A.0 {
                let ip = unsafe { record.Data.A.IpAddress };
                found = Some(HostAddress::V4(ip.to_ne_bytes()));
                break;
            }
            current = record.pNext;
        }
        unsafe { DnsFree(Some(records.cast()), DnsFreeRecordList) };
        found.ok_or_else(|| format!("{name} has no IPv4 address."))
    }

    pub(super) fn diagnose(host: &HostAddress, role: &str) -> Result<DeviceProbe, String> {
        startup()?;
        let address = match host {
            HostAddress::V4(octets) => {
                format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3])
            }
            HostAddress::V6(text) => text.clone(),
        };
        let name = match host {
            HostAddress::V4(octets) => reverse_name(*octets),
            HostAddress::V6(_) => String::new(),
        };
        let ping = match host {
            HostAddress::V4(octets) => ping_ipv4(*octets, 4, 700),
            HostAddress::V6(_) => {
                ping_report(0, &[], "IPv6 ping is not available. Port checks still ran")
            }
        };
        let route = route_text(host);
        let ports = probe_ports(host, role);
        let summary = probe_summary(&address, &name, &ping, &ports, &route);
        Ok(DeviceProbe {
            address,
            name,
            ping,
            route,
            ports,
            summary,
        })
    }

    pub(super) fn wake(mac: [u8; 6]) -> Result<WakeResult, String> {
        startup()?;
        let packet = magic_packet(mac);
        let sock = udp_socket()?;
        let enabled = 1i32.to_ne_bytes();
        let broadcast = unsafe { setsockopt(sock, SOL_SOCKET, SO_BROADCAST, Some(&enabled)) };
        if broadcast != 0 {
            unsafe {
                closesocket(sock);
            }
            return Err(win_error(
                "allow the wake broadcast",
                unsafe { WSAGetLastError().0 } as u32,
            ));
        }
        let mut sent = false;
        let mut last_error = 0i32;
        for port in [9u16, 7] {
            let destination = ipv4_socket([255, 255, 255, 255], port);
            let wrote = unsafe {
                sendto(
                    sock,
                    &packet,
                    0,
                    &destination as *const SOCKADDR_IN as *const SOCKADDR,
                    std::mem::size_of::<SOCKADDR_IN>() as i32,
                )
            };
            if wrote == packet.len() as i32 {
                sent = true;
            } else {
                last_error = unsafe { WSAGetLastError().0 };
            }
        }
        unsafe {
            closesocket(sock);
        }
        if !sent {
            return Err(win_error("send the wake packet", last_error as u32));
        }
        Ok(WakeResult {
            mac: format_mac(&mac),
            detail: format!(
                "Wake packet sent to {}. The device wakes if it is set for Wake-on-LAN and this network allows broadcasts.",
                format_mac(&mac)
            ),
        })
    }

    pub(super) fn check_network() -> Result<NetworkCheck, String> {
        startup()?;
        let adapters = read_adapters()?;
        let mut gateways = Vec::new();
        let mut dns = Vec::new();
        for adapter in &adapters {
            if adapter.status != "Up" {
                continue;
            }
            if !adapter.gateway.is_empty() && gateways.len() < 8 {
                gateways.push(GatewayCheck {
                    adapter: adapter.name.clone(),
                    address: adapter.gateway.clone(),
                    ping: ping_report(0, &[], ""),
                });
            }
            for address in &adapter.dns_servers {
                if dns.len() >= 8 {
                    break;
                }
                if dns.iter().any(|item: &DnsCheck| item.address == *address) {
                    continue;
                }
                dns.push(DnsCheck {
                    adapter: adapter.name.clone(),
                    address: address.clone(),
                    answered: false,
                    detail: String::new(),
                });
            }
        }
        std::thread::scope(|scope| {
            for gateway in &mut gateways {
                scope.spawn(|| {
                    gateway.ping = match classify_ipv4(&gateway.address) {
                        Some(octets) => ping_ipv4(octets, 3, 500),
                        None => ping_report(0, &[], "Ping covers IPv4. This gateway is IPv6."),
                    };
                });
            }
            for server in &mut dns {
                scope.spawn(|| {
                    let (answered, detail) = ask_dns(&server.address);
                    server.answered = answered;
                    server.detail = detail;
                });
            }
        });
        let summary = network_summary(&gateways, &dns);
        Ok(NetworkCheck {
            summary,
            gateways,
            dns,
        })
    }

    pub(super) fn flush_dns() -> Result<String, String> {
        let cleared = unsafe { DnsFlushResolverCache() };
        if cleared.as_bool() {
            Ok("DNS cache cleared. The next lookup asks the servers again.".into())
        } else {
            Err("Windows could not clear the DNS cache.".into())
        }
    }

    fn classify_ipv4(text: &str) -> Option<[u8; 4]> {
        match super::classify_address(text) {
            Ok(HostAddress::V4(octets)) => Some(octets),
            _ => None,
        }
    }

    fn ping_ipv4(octets: [u8; 4], attempts: u32, timeout_ms: u32) -> PingReport {
        let handle = match unsafe { IcmpCreateFile() } {
            Ok(handle) => handle,
            Err(error) => return ping_report(0, &[], &format!("Ping could not start. {error}")),
        };
        let payload = [b'c'; 32];
        let mut times = Vec::new();
        let mut failure = String::new();
        // IcmpSendEcho wants the address in network order, which is the octets
        // laid out in memory on little-endian Windows.
        let destination = u32::from_ne_bytes(octets);
        for _ in 0..attempts {
            let words = std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 16;
            let mut reply = vec![0u64; words.div_ceil(8) + 1];
            let count = unsafe {
                IcmpSendEcho(
                    handle,
                    destination,
                    payload.as_ptr().cast(),
                    payload.len() as u16,
                    None,
                    reply.as_mut_ptr().cast(),
                    (reply.len() * 8) as u32,
                    timeout_ms,
                )
            };
            if count > 0 {
                let echo = unsafe { &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>() };
                if echo.Status == 0 {
                    times.push(echo.RoundTripTime);
                } else if failure.is_empty() {
                    failure = icmp_failure(echo.Status);
                }
            } else if failure.is_empty() {
                failure = icmp_failure(unsafe { GetLastError().0 } as u32);
            }
        }
        unsafe {
            let _ = IcmpCloseHandle(handle);
        }
        ping_report(attempts, &times, &failure)
    }

    fn icmp_failure(code: u32) -> String {
        match code {
            0 | 11010 => String::new(),
            11002 | 11003 => "The host could not be reached.".into(),
            11013 => "The ping expired before it arrived.".into(),
            _ => format!("Ping failed (error {code})."),
        }
    }

    fn probe_ports(host: &HostAddress, role: &str) -> Vec<PortProbe> {
        let plan = port_plan(role);
        let mut ports = vec![
            PortProbe {
                port: 0,
                label: String::new(),
                open: false
            };
            plan.len()
        ];
        std::thread::scope(|scope| {
            for (slot, (port, label)) in ports.iter_mut().zip(plan) {
                scope.spawn(move || {
                    slot.port = port;
                    slot.label = label.into();
                    slot.open = tcp_open(host, port);
                });
            }
        });
        ports
    }

    fn tcp_open(host: &HostAddress, port: u16) -> bool {
        let sock = match host {
            HostAddress::V4(_) => stream_socket(AF_INET.0 as i32),
            HostAddress::V6(_) => stream_socket(AF_INET6.0 as i32),
        };
        let Ok(sock) = sock else {
            return false;
        };
        let mut nonblocking = 1u32;
        let mode = unsafe { ioctlsocket(sock, FIONBIO, &mut nonblocking) };
        if mode != 0 {
            unsafe {
                closesocket(sock);
            }
            return false;
        }
        let connected = match host {
            HostAddress::V4(octets) => {
                let destination = ipv4_socket(*octets, port);
                unsafe {
                    connect(
                        sock,
                        &destination as *const SOCKADDR_IN as *const SOCKADDR,
                        std::mem::size_of::<SOCKADDR_IN>() as i32,
                    )
                }
            }
            HostAddress::V6(text) => {
                let Some(destination) = ipv6_socket(text, port) else {
                    unsafe {
                        closesocket(sock);
                    }
                    return false;
                };
                unsafe {
                    connect(
                        sock,
                        &destination as *const SOCKADDR_IN6 as *const SOCKADDR,
                        std::mem::size_of::<SOCKADDR_IN6>() as i32,
                    )
                }
            }
        };
        let open = if connected == 0 {
            true
        } else if unsafe { WSAGetLastError() } == WSAEWOULDBLOCK {
            let mut writers = FD_SET::default();
            writers.fd_count = 1;
            writers.fd_array[0] = sock;
            let timeout = TIMEVAL {
                tv_sec: 0,
                tv_usec: 500_000,
            };
            let ready = unsafe { select(0, None, Some(&mut writers), None, Some(&timeout)) };
            ready > 0 && writers.fd_count > 0 && socket_error(sock) == 0
        } else {
            false
        };
        unsafe {
            closesocket(sock);
        }
        open
    }

    fn route_text(host: &HostAddress) -> String {
        let mut destination = SOCKADDR_INET::default();
        match host {
            HostAddress::V4(octets) => {
                destination.Ipv4 = ipv4_socket(*octets, 0);
            }
            HostAddress::V6(text) => {
                let Some(socket) = ipv6_socket(text, 0) else {
                    return String::new();
                };
                destination.Ipv6 = socket;
            }
        }
        let mut route = MIB_IPFORWARD_ROW2::default();
        let mut source = SOCKADDR_INET::default();
        let error =
            unsafe { GetBestRoute2(None, 0, None, &destination, 0, &mut route, &mut source) };
        if error.0 != 0 {
            return String::new();
        }
        let next = inet_text(route.NextHop);
        let adapter = read_adapters()
            .ok()
            .and_then(|adapters| {
                adapters
                    .into_iter()
                    .find(|item| item.if_index == route.InterfaceIndex)
                    .map(|item| item.name)
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "this adapter".into());
        if next.is_empty() || next == "0.0.0.0" || next == "::" {
            format!("It is on-link through {adapter}.")
        } else {
            format!("Traffic goes through {next} on {adapter}.")
        }
    }

    fn reverse_name(octets: [u8; 4]) -> String {
        let Ok(encoded) = std::ffi::CString::new(ptr_name(octets)) else {
            return String::new();
        };
        let mut records: *mut DNS_RECORDA = std::ptr::null_mut();
        let error = unsafe {
            DnsQuery_A(
                PCSTR(encoded.as_ptr().cast()),
                DNS_TYPE_PTR,
                DNS_QUERY_STANDARD,
                None,
                &mut records,
                None,
            )
        };
        if error.0 != 0 || records.is_null() {
            return String::new();
        }
        let mut name = String::new();
        let mut current = records;
        while !current.is_null() {
            let record = unsafe { &*current };
            if record.wType == DNS_TYPE_PTR.0 {
                let host = unsafe { record.Data.PTR.pNameHost };
                if !host.is_null() {
                    name = unsafe { std::ffi::CStr::from_ptr(host.0.cast()) }
                        .to_string_lossy()
                        .trim_end_matches('.')
                        .to_string();
                }
                break;
            }
            current = record.pNext;
        }
        unsafe { DnsFree(Some(records.cast()), DnsFreeRecordList) };
        name
    }

    fn ask_dns(server: &str) -> (bool, String) {
        let packet = dns_query_packet(0x4345, DNS_PROBE_NAME);
        let sock = match udp_socket() {
            Ok(sock) => sock,
            Err(error) => return (false, error),
        };
        let sent = match super::classify_address(server) {
            Ok(HostAddress::V4(octets)) => {
                let destination = ipv4_socket(octets, 53);
                unsafe {
                    sendto(
                        sock,
                        &packet,
                        0,
                        &destination as *const SOCKADDR_IN as *const SOCKADDR,
                        std::mem::size_of::<SOCKADDR_IN>() as i32,
                    )
                }
            }
            Ok(HostAddress::V6(text)) => {
                let Some(destination) = ipv6_socket(&text, 53) else {
                    unsafe {
                        closesocket(sock);
                    }
                    return (false, "That DNS address could not be used.".into());
                };
                let v6 = match udp_socket_v6() {
                    Ok(v6) => v6,
                    Err(error) => {
                        unsafe {
                            closesocket(sock);
                        }
                        return (false, error);
                    }
                };
                unsafe {
                    closesocket(sock);
                }
                let wrote = unsafe {
                    sendto(
                        v6,
                        &packet,
                        0,
                        &destination as *const SOCKADDR_IN6 as *const SOCKADDR,
                        std::mem::size_of::<SOCKADDR_IN6>() as i32,
                    )
                };
                return finish_dns(v6, wrote, packet.len());
            }
            _ => {
                unsafe {
                    closesocket(sock);
                }
                return (false, "That DNS address could not be used.".into());
            }
        };
        finish_dns(sock, sent, packet.len())
    }

    fn finish_dns(
        sock: windows::Win32::Networking::WinSock::SOCKET,
        wrote: i32,
        size: usize,
    ) -> (bool, String) {
        if wrote != size as i32 {
            let code = unsafe { WSAGetLastError().0 };
            unsafe {
                closesocket(sock);
            }
            return (false, format!("The DNS query was not sent (error {code})."));
        }
        let mut readers = FD_SET::default();
        readers.fd_count = 1;
        readers.fd_array[0] = sock;
        let timeout = TIMEVAL {
            tv_sec: 1,
            tv_usec: 200_000,
        };
        let ready = unsafe { select(0, Some(&mut readers), None, None, Some(&timeout)) };
        if ready <= 0 {
            unsafe {
                closesocket(sock);
            }
            return (false, format!("No answer for {DNS_PROBE_NAME}."));
        }
        let mut buffer = [0u8; 512];
        let got = unsafe { recvfrom(sock, &mut buffer, 0, None, None) };
        unsafe {
            closesocket(sock);
        }
        if got < 12 {
            return (
                false,
                format!("The reply from port 53 was too short to be an answer."),
            );
        }
        if dns_has_answer(&buffer[..got as usize]) {
            (true, format!("Resolved {DNS_PROBE_NAME}."))
        } else {
            (
                false,
                format!("Answered, but did not resolve {DNS_PROBE_NAME}."),
            )
        }
    }

    fn startup() -> Result<(), String> {
        let mut data = WSADATA::default();
        let code = unsafe { WSAStartup(0x0202, &mut data) };
        if code != 0 {
            return Err(win_error("start sockets", code as u32));
        }
        Ok(())
    }

    fn stream_socket(family: i32) -> Result<windows::Win32::Networking::WinSock::SOCKET, String> {
        unsafe { socket(family, SOCK_STREAM, IPPROTO_TCP.0) }.map_err(|error| error.to_string())
    }

    fn udp_socket() -> Result<windows::Win32::Networking::WinSock::SOCKET, String> {
        unsafe { socket(AF_INET.0 as i32, SOCK_DGRAM, IPPROTO_UDP.0) }
            .map_err(|error| error.to_string())
    }

    fn udp_socket_v6() -> Result<windows::Win32::Networking::WinSock::SOCKET, String> {
        unsafe { socket(AF_INET6.0 as i32, SOCK_DGRAM, IPPROTO_UDP.0) }
            .map_err(|error| error.to_string())
    }

    fn socket_error(sock: windows::Win32::Networking::WinSock::SOCKET) -> i32 {
        let mut so_error = 0i32;
        let mut length = std::mem::size_of::<i32>() as i32;
        let code = unsafe {
            getsockopt(
                sock,
                SOL_SOCKET,
                SO_ERROR,
                windows::core::PSTR((&raw mut so_error).cast()),
                &mut length,
            )
        };
        if code != 0 { -1 } else { so_error }
    }

    fn ipv4_socket(octets: [u8; 4], port: u16) -> SOCKADDR_IN {
        let mut address = SOCKADDR_IN::default();
        address.sin_family = AF_INET;
        address.sin_port = port.to_be();
        address.sin_addr.S_un.S_un_b = IN_ADDR_0_0 {
            s_b1: octets[0],
            s_b2: octets[1],
            s_b3: octets[2],
            s_b4: octets[3],
        };
        address
    }

    fn ipv6_socket(text: &str, port: u16) -> Option<SOCKADDR_IN6> {
        let mut address = SOCKADDR_IN6::default();
        address.sin6_family = AF_INET6;
        address.sin6_port = port.to_be();
        let encoded = std::ffi::CString::new(text).ok()?;
        let parsed = unsafe {
            inet_pton(
                AF_INET6.0 as i32,
                windows::core::PCSTR(encoded.as_ptr().cast()),
                (&raw mut address.sin6_addr).cast(),
            )
        };
        if parsed == 1 { Some(address) } else { None }
    }

    fn inet_text(address: SOCKADDR_INET) -> String {
        unsafe {
            match address.si_family {
                family if family == AF_INET => {
                    let bytes = address.Ipv4.sin_addr.S_un.S_un_b;
                    if bytes.s_b1 == 0 && bytes.s_b2 == 0 && bytes.s_b3 == 0 && bytes.s_b4 == 0 {
                        return "0.0.0.0".into();
                    }
                    format!(
                        "{}.{}.{}.{}",
                        bytes.s_b1, bytes.s_b2, bytes.s_b3, bytes.s_b4
                    )
                }
                family if family == AF_INET6 => format_ipv6(address.Ipv6.sin6_addr.u.Byte),
                _ => String::new(),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{format_guid, parse_guid};
        use windows::core::GUID;

        #[test]
        fn guid_text_round_trips() {
            let guid = GUID {
                data1: 0x0011_2233,
                data2: 0x4455,
                data3: 0x6677,
                data4: [0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
            };
            let parsed = parse_guid(&format_guid(guid)).unwrap();
            assert_eq!(parsed.data1, guid.data1);
            assert_eq!(parsed.data2, guid.data2);
            assert_eq!(parsed.data3, guid.data3);
            assert_eq!(parsed.data4, guid.data4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DnsCheck, GatewayCheck, LanNeighbor, PortProbe, PrinterFacts, assemble_printer,
        bluetooth_kind, classify_address, dns_has_answer, dns_query_packet, format_ipv6,
        format_mac, magic_packet, network_summary, parse_mac, ping_report, port_plan,
        printer_address, printer_kind, probe_summary, ptr_name, wifi_channel, xml_escape,
    };

    fn facts(name: &str, port: &str, status: u32, attributes: u32) -> PrinterFacts {
        PrinterFacts {
            name: name.into(),
            driver: String::new(),
            port: port.into(),
            location: String::new(),
            comment: String::new(),
            status,
            attributes,
            jobs: 0,
        }
    }

    #[test]
    fn an_ip_port_is_a_network_printer() {
        assert_eq!(
            printer_address("IP_192.168.1.20").as_deref(),
            Some("192.168.1.20")
        );
        assert_eq!(
            printer_kind("Office", "HP", "IP_192.168.1.20", 0),
            "network"
        );
    }

    #[test]
    fn offline_network_printer_explains_an_unreachable_address() {
        let neighbors = vec![LanNeighbor {
            address: "192.168.1.20".into(),
            family: "ipv4".into(),
            mac: "AA:BB:CC:DD:EE:FF".into(),
            state: "Unreachable".into(),
            router: false,
            multicast: false,
            interface_index: 1,
        }];
        let printer = assemble_printer(facts("Office", "IP_192.168.1.20", 128, 16), &neighbors);
        assert_eq!(printer.health, "offline");
        assert_eq!(printer.neighbor_state, "Unreachable");
        assert!(printer.diagnosis.contains("192.168.1.20 is not answering"));
    }

    #[test]
    fn a_paper_jam_is_a_warning_and_wsd_offline_mentions_the_port() {
        let jam = assemble_printer(facts("Office", "IP_10.0.0.5", 8, 16), &[]);
        assert_eq!(jam.health, "warning");
        assert!(jam.diagnosis.contains("Paper jam"));
        let wsd = assemble_printer(facts("Office", "WSD-1234", 128, 16), &[]);
        assert_eq!(wsd.kind, "wsd");
        assert!(wsd.diagnosis.contains("WSD"));
    }

    #[test]
    fn pdf_and_onenote_are_virtual_printers() {
        assert_eq!(
            printer_kind(
                "Microsoft Print to PDF",
                "Microsoft Print to PDF",
                "PORTPROMPT:",
                0
            ),
            "virtual"
        );
        assert_eq!(
            printer_kind("Fax", "Microsoft Shared Fax Driver", "SHRFAX:", 0),
            "virtual"
        );
        assert_eq!(
            printer_kind("HP LaserJet Fax", "HP LaserJet", "IP_192.168.1.40", 16),
            "network"
        );
    }

    #[test]
    fn a_wake_packet_repeats_the_mac_sixteen_times() {
        let mac = parse_mac("aa-bb-cc-dd-ee-ff").unwrap();
        let packet = magic_packet(mac);
        assert!(packet[..6].iter().all(|byte| *byte == 0xff));
        assert_eq!(&packet[6..12], &mac);
        assert_eq!(&packet[96..102], &mac);
        assert!(parse_mac("01:00:00:00:00:00").is_err());
        assert!(parse_mac("00:00:00:00:00:00").is_err());
    }

    #[test]
    fn diagnosis_text_names_loss_open_ports_and_a_dead_gateway() {
        assert_eq!(ptr_name([192, 168, 1, 20]), "20.1.168.192.in-addr.arpa");
        assert!(classify_address("224.0.0.1").is_err());
        assert!(classify_address("192.168.1.20").is_ok());
        let packet = dns_query_packet(1, "dns.msftncsi.com");
        assert!(packet.windows(4).any(|label| label == b"\x03dns"));
        let mut answer = [0u8; 12];
        answer[2] = 0x81;
        answer[3] = 0x80;
        answer[7] = 1;
        assert!(dns_has_answer(&answer));
        answer[3] = 0x83;
        assert!(!dns_has_answer(&answer));
        let ping = ping_report(4, &[1, 2, 3, 4], "");
        assert_eq!(ping.loss, 0);
        assert!(ping.note.contains("Average 2 ms"));
        let lost = ping_report(4, &[], "");
        assert_eq!(lost.received, 0);
        assert!(lost.note.contains("No replies"));
        let ports = vec![PortProbe {
            port: 9100,
            label: "JetDirect".into(),
            open: true,
        }];
        let summary = probe_summary(
            "192.168.1.20",
            "",
            &ping,
            &ports,
            "It is on-link through Ethernet.",
        );
        assert!(summary.contains("answered ping in 2 ms"));
        assert!(summary.contains("Open: JetDirect."));
        assert!(port_plan("printer").iter().any(|(port, _)| *port == 9100));
        let gateways = vec![GatewayCheck {
            adapter: "Ethernet".into(),
            address: "192.168.1.1".into(),
            ping: lost,
        }];
        let dns = vec![DnsCheck {
            adapter: "Ethernet".into(),
            address: "1.1.1.1".into(),
            answered: false,
            detail: String::new(),
        }];
        let text = network_summary(&gateways, &dns);
        assert!(text.contains("gateway is not answering"));
    }

    #[test]
    fn channels_follow_the_band_plan() {
        assert_eq!(wifi_channel(2412), Some(1));
        assert_eq!(wifi_channel(2437), Some(6));
        assert_eq!(wifi_channel(2484), Some(14));
        assert_eq!(wifi_channel(5180), Some(36));
        assert_eq!(wifi_channel(5955), Some(1));
        assert_eq!(wifi_channel(1000), None);
    }

    #[test]
    fn ipv6_compresses_the_longest_zero_run() {
        assert_eq!(format_ipv6([0; 16]), "::");
        let mut loopback = [0u8; 16];
        loopback[15] = 1;
        assert_eq!(format_ipv6(loopback), "::1");
        let mut doc = [0u8; 16];
        doc[0] = 0x20;
        doc[1] = 0x01;
        doc[2] = 0x0d;
        doc[3] = 0xb8;
        doc[15] = 1;
        assert_eq!(format_ipv6(doc), "2001:db8::1");
        let mut tail = [0u8; 16];
        tail[0] = 0xfe;
        tail[1] = 0x80;
        assert_eq!(format_ipv6(tail), "fe80::");
    }

    #[test]
    fn bluetooth_class_names_headphones_and_keyboards() {
        let (kind, label) = bluetooth_kind(0x418);
        assert_eq!(kind, "audio");
        assert_eq!(label, "Headphones");
        let (kind, label) = bluetooth_kind(0x540);
        assert_eq!(kind, "peripheral");
        assert_eq!(label, "Keyboard");
    }

    #[test]
    fn mac_addresses_use_uppercase_octets() {
        assert_eq!(format_mac(&[0x0a, 0x1b, 0x2c]), "0A:1B:2C");
    }

    #[test]
    fn xml_escape_covers_markup() {
        assert_eq!(xml_escape(r#"A&B<C>"'"#), "A&amp;B&lt;C&gt;&quot;&apos;");
    }
}
