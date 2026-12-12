//! Event log and hotfix queries. These use a fixed PowerShell script, never user input.

use serde_json::Value;

use super::{EventRow, EventSnapshot, Hotfix};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
function Iso($value) {
  if (-not $value) { return '' }
  try { ([datetime]$value).ToUniversalTime().ToString('o') } catch { [string]$value }
}
$exhaustion = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 2004; StartTime = (Get-Date).AddDays(-14) } |
  Select-Object -First 10 @{n='time';e={Iso $_.TimeCreated}}, @{n='id';e={$_.Id}}, @{n='provider';e={$_.ProviderName}}, @{n='message';e={$_.Message}})
$hardware = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; StartTime = (Get-Date).AddDays(-7); Level = 1,2,3 } |
  Where-Object { $_.ProviderName -match 'WHEA|Display|AMD|BugCheck|Disk|Ntfs|stornvme|storport|volmgr' } |
  Select-Object -First 20 @{n='time';e={Iso $_.TimeCreated}}, @{n='id';e={$_.Id}}, @{n='provider';e={$_.ProviderName}}, @{n='message';e={$_.Message}})
$hotfixes = @(Get-HotFix | Sort-Object InstalledOn -Descending | Select-Object -First 10 @{n='id';e={$_.HotFixID}}, @{n='installedOn';e={Iso $_.InstalledOn}})
[pscustomobject]@{ exhaustion = $exhaustion; hardware = $hardware; hotfixes = $hotfixes } | ConvertTo-Json -Depth 4 -Compress
"#;

pub fn collect() -> (EventSnapshot, Vec<Hotfix>) {
    match run_json() {
        Ok(value) => (
            EventSnapshot {
                error: String::new(),
                exhaustion: event_rows(value.get("exhaustion")),
                hardware: event_rows(value.get("hardware")),
            },
            hotfix_rows(value.get("hotfixes")),
        ),
        Err(error) => (
            EventSnapshot {
                error,
                exhaustion: Vec::new(),
                hardware: Vec::new(),
            },
            Vec::new(),
        ),
    }
}

fn event_rows(value: Option<&Value>) -> Vec<EventRow> {
    items(value)
        .into_iter()
        .map(|item| EventRow {
            time_unix: parse_time(item.get("time").and_then(Value::as_str).unwrap_or("")),
            id: item.get("id").and_then(Value::as_u64).unwrap_or(0) as u32,
            provider: text(item.get("provider")),
            message: text(item.get("message")),
        })
        .collect()
}

fn hotfix_rows(value: Option<&Value>) -> Vec<Hotfix> {
    items(value)
        .into_iter()
        .map(|item| Hotfix {
            id: text(item.get("id")),
            installed_on: text(item.get("installedOn")),
        })
        .collect()
}

fn items(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(rows)) => rows.clone(),
        Some(Value::Object(_)) => vec![value.cloned().unwrap_or(Value::Null)],
        _ => Vec::new(),
    }
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn parse_time(text: &str) -> u64 {
    // RFC3339 from PowerShell, such as 2026-12-12T20:00:00.0000000Z
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    chrono_lite(trimmed).unwrap_or(0)
}

fn chrono_lite(text: &str) -> Option<u64> {
    let date = text.get(0..10)?;
    let time = text.get(11..19).unwrap_or("00:00:00");
    let year: i32 = date.get(0..4)?.parse().ok()?;
    let month: u32 = date.get(5..7)?.parse().ok()?;
    let day: u32 = date.get(8..10)?.parse().ok()?;
    let hour: u32 = time.get(0..2)?.parse().ok()?;
    let minute: u32 = time.get(3..5)?.parse().ok()?;
    let second: u32 = time.get(6..8)?.parse().ok()?;
    let days = days_from_civil(year, month, day)?;
    Some((days as u64) * 86400 + (hour as u64) * 3600 + (minute as u64) * 60 + second as u64)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era as i64 * 146097 + doe as i64 - 719468)
}

fn run_json() -> Result<Value, String> {
    #[cfg(windows)]
    {
        let stdout = run_powershell(SCRIPT, 25)?;
        serde_json::from_str(stdout.trim()).map_err(|error| format!("Couldn't read event data: {error}"))
    }
    #[cfg(not(windows))]
    {
        Err("Event logs are only available on Windows.".into())
    }
}

#[cfg(windows)]
fn run_powershell(script: &str, timeout_secs: u64) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let encoded = encode_command(script);
    let powershell = std::env::var("SystemRoot")
        .map(|root| format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"))
        .unwrap_or_else(|_| "powershell.exe".into());
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let spawned = Command::new(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        let output = match spawned {
            Ok(mut child) => {
                let deadline = std::time::Instant::now() + Duration::from_secs(timeout_secs);
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => break child.wait_with_output(),
                        Ok(None) if std::time::Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        Ok(None) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break Err(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "The event log query timed out.",
                            ));
                        }
                        Err(error) => break Err(error),
                    }
                }
            }
            Err(error) => Err(error),
        };
        let _ = sender.send(output);
    });
    let output = receiver
        .recv_timeout(Duration::from_secs(timeout_secs + 2))
        .map_err(|_| "The event log query timed out.".to_string())?
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::TimedOut {
                "The event log query timed out.".to_string()
            } else {
                format!("Couldn't start PowerShell: {error}")
            }
        })?;
    if !output.status.success() {
        let stderr = decode_output(&output.stderr);
        let message = stderr.trim();
        return Err(if message.is_empty() {
            "PowerShell couldn't read the event log.".into()
        } else {
            message.lines().last().unwrap_or(message).to_string()
        });
    }
    Ok(decode_output(&output.stdout))
}

#[cfg(windows)]
fn encode_command(script: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut utf16 = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    STANDARD.encode(utf16)
}

#[cfg(windows)]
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

#[cfg(windows)]
fn from_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}
