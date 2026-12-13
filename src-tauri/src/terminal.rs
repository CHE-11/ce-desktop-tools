//! Interactive shells on a pseudo console. Each session owns a ConPTY pair; a
//! reader thread streams output as `terminal-output` events and a waiter
//! thread reports `terminal-exit` and drops the session.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellInfo {
    pub id: String,
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSession {
    pub id: String,
    pub shell: String,
    pub cwd: String,
    pub title: String,
    pub admin: bool,
}

/// An embedded ConPTY tab, or an elevated console opened outside this app after UAC.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SpawnResult {
    Session { session: TerminalSession },
    ExternalWindow,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputEvent<'a> {
    id: &'a str,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExitEvent<'a> {
    id: &'a str,
    code: Option<u32>,
}

struct Session {
    info: TerminalSession,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

#[derive(Clone, Default)]
pub struct Terminals {
    sessions: Arc<Mutex<HashMap<String, Arc<Session>>>>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn shells() -> Vec<ShellInfo> {
    let mut found = vec![ShellInfo {
        id: "cmd".into(),
        label: "Command Prompt".into(),
        path: system_exe("cmd.exe"),
    }];
    let powershell = windows_powershell();
    if Path::new(&powershell).is_file() || which("powershell.exe").is_some() {
        found.push(ShellInfo {
            id: "powershell".into(),
            label: "Windows PowerShell".into(),
            path: powershell,
        });
    }
    if let Some(pwsh) = pwsh_path() {
        found.push(ShellInfo {
            id: "pwsh".into(),
            label: "PowerShell 7".into(),
            path: pwsh.display().to_string(),
        });
    }
    found
}

pub fn open_windows_terminal_admin(cwd: Option<String>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};

        let executable = which("wt.exe")
            .ok_or_else(|| "Windows Terminal could not be found.".to_string())?;
        let directory = cwd
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty() && Path::new(path).is_dir())
            .or_else(|| std::env::var("USERPROFILE").ok())
            .unwrap_or_else(|| "C:\\".into());
        let file: Vec<u16> = executable.as_os_str().encode_wide().chain(Some(0)).collect();
        let params: Vec<u16> = OsStr::new("-w new new-tab -- pwsh.exe -NoLogo")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let dir: Vec<u16> = OsStr::new(&directory).encode_wide().chain(Some(0)).collect();
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                PCWSTR(file.as_ptr()),
                PCWSTR(params.as_ptr()),
                PCWSTR(dir.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        let code = code.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(match code {
                5 => "Elevation was refused or cancelled.".into(),
                2 => "Windows Terminal could not be found.".into(),
                other => format!("Couldn't start Windows Terminal as administrator (Windows error {other})."),
            })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = cwd;
        Err("Windows Terminal elevation only works on Windows.".into())
    }
}

pub fn open_powershell_admin(cwd: Option<String>) -> Result<(), String> {
    let shell = shells()
        .into_iter()
        .find(|shell| shell.id == "pwsh")
        .ok_or_else(|| "PowerShell 7 is not installed.".to_string())?;
    let directory = cwd
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty() && Path::new(path).is_dir())
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".into());
    spawn_elevated_external(&shell.path, &shell.id, &directory)
}

impl Terminals {
    pub fn spawn(
        &self,
        app: AppHandle,
        shell: &str,
        cwd: Option<String>,
        cols: u16,
        rows: u16,
        admin: bool,
    ) -> Result<SpawnResult, String> {
        let info = shells()
            .into_iter()
            .find(|candidate| candidate.id == shell)
            .ok_or_else(|| format!("{shell} is not installed."))?;
        let cwd = cwd
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty() && Path::new(path).is_dir())
            .or_else(|| std::env::var("USERPROFILE").ok())
            .unwrap_or_else(|| "C:\\".into());

        // Mixed elevation in one window is unsafe: a medium-IL UI would drive a high-IL shell.
        // If this process is not elevated, open a separate elevated console after UAC instead.
        let elevated = is_elevated();
        if admin && !elevated {
            spawn_elevated_external(&info.path, &info.id, &cwd)?;
            return Ok(SpawnResult::ExternalWindow);
        }
        let admin = admin || elevated;

        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(|error| format!("Couldn't open a console: {error}"))?;
        let mut command = CommandBuilder::new(&info.path);
        if info.id != "cmd" {
            command.arg("-NoLogo");
        }
        command.cwd(&cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("Couldn't start {}: {error}", info.label))?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| format!("Couldn't read the console: {error}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| format!("Couldn't write to the console: {error}"))?;

        let id = format!("term-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
        let title = if info.id == "cmd" { "CMD" } else { "PS" }.to_string();
        let session = TerminalSession {
            id: id.clone(),
            shell: info.id.clone(),
            cwd,
            title,
            admin,
        };
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                id.clone(),
                Arc::new(Session {
                    info: session.clone(),
                    master: Mutex::new(pair.master),
                    writer: Mutex::new(writer),
                    killer: Mutex::new(child.clone_killer()),
                }),
            );

        let reader_app = app.clone();
        let reader_id = id.clone();
        let _ = std::thread::Builder::new()
            .name(format!("{id}-read"))
            .spawn(move || {
                let mut buffer = [0u8; 8192];
                let mut pending: Vec<u8> = Vec::new();
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => {
                            pending.extend_from_slice(&buffer[..count]);
                            let data = take_utf8(&mut pending);
                            if !data.is_empty() {
                                let _ = reader_app.emit(
                                    "terminal-output",
                                    OutputEvent {
                                        id: &reader_id,
                                        data,
                                    },
                                );
                            }
                        }
                    }
                }
            });

        let terminals = self.clone();
        let _ = std::thread::Builder::new()
            .name(format!("{id}-wait"))
            .spawn(move || {
                let code = child.wait().ok().map(|status| status.exit_code());
                terminals.remove(&id);
                let _ = app.emit("terminal-exit", ExitEvent { id: &id, code });
            });

        Ok(SpawnResult::Session { session })
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), String> {
        let session = self.get(id)?;
        let mut writer = session.writer.lock().unwrap_or_else(|p| p.into_inner());
        writer
            .write_all(data.as_bytes())
            .and_then(|_| writer.flush())
            .map_err(|error| format!("Couldn't write to the terminal: {error}"))
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let session = self.get(id)?;
        let master = session.master.lock().unwrap_or_else(|p| p.into_inner());
        master
            .resize(size(cols, rows))
            .map_err(|error| format!("Couldn't resize the terminal: {error}"))
    }

    pub fn kill(&self, id: &str) {
        if let Ok(session) = self.get(id) {
            let _ = session
                .killer
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .kill();
        }
        self.remove(id);
    }

    pub fn kill_all(&self) {
        let ids: Vec<String> = self
            .sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .cloned()
            .collect();
        for id in ids {
            self.kill(&id);
        }
    }

    pub fn list(&self) -> Vec<TerminalSession> {
        let mut sessions: Vec<TerminalSession> = self
            .sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .map(|session| session.info.clone())
            .collect();
        sessions.sort_by_key(|session| {
            session
                .id
                .trim_start_matches("term-")
                .parse::<u64>()
                .unwrap_or(0)
        });
        sessions
    }

    fn get(&self, id: &str) -> Result<Arc<Session>, String> {
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .cloned()
            .ok_or_else(|| "That terminal has closed.".into())
    }

    fn remove(&self, id: &str) {
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
    }
}

/// Saves the script to a temp file and returns that path.
/// PowerShell files start with a UTF-8 BOM so Windows PowerShell 5.1 reads them as Unicode.
/// Command Prompt files use CRLF.
pub fn prepare_script(body: &str, extension: &str) -> Result<String, String> {
    let extension = match extension {
        "ps1" | "cmd" | "bat" => extension,
        _ => return Err("That script type isn't supported.".into()),
    };
    let dir = std::env::temp_dir().join("ce-desktop-tools");
    std::fs::create_dir_all(&dir).map_err(|error| format!("Couldn't save the script: {error}"))?;
    let id = NEXT_SCRIPT.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("script-{id}.{extension}"));
    let text = to_crlf(body.trim_start_matches('\u{feff}'));
    let bytes = if extension == "ps1" {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend(text.into_bytes());
        bytes
    } else {
        text.into_bytes()
    };
    std::fs::write(&path, bytes).map_err(|error| format!("Couldn't save the script: {error}"))?;
    Ok(path.display().to_string())
}

static NEXT_SCRIPT: AtomicU64 = AtomicU64::new(1);

fn to_crlf(body: &str) -> String {
    body.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(2),
        cols: cols.max(10),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::IsUserAnAdmin;
        unsafe { IsUserAnAdmin().as_bool() }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Opens the shell in a new elevated console window. Cannot be hosted in this app's ConPTY.
fn spawn_elevated_external(shell_path: &str, shell_id: &str, cwd: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};

        let file: Vec<u16> = OsStr::new(shell_path)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let params: Vec<u16> = if shell_id == "cmd" {
            Vec::new()
        } else {
            OsStr::new("-NoLogo").encode_wide().chain(Some(0)).collect()
        };
        let dir: Vec<u16> = OsStr::new(cwd).encode_wide().chain(Some(0)).collect();
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                PCWSTR(file.as_ptr()),
                if params.is_empty() {
                    PCWSTR::null()
                } else {
                    PCWSTR(params.as_ptr())
                },
                PCWSTR(dir.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        let code = code.0 as isize;
        if code > 32 {
            return Ok(());
        }
        Err(match code {
            5 => "Elevation was refused or cancelled.".into(),
            2 => format!("Couldn't find {shell_path}."),
            other => format!("Couldn't start an elevated shell (Windows error {other})."),
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (shell_path, shell_id, cwd);
        Err("Elevated shells only work on Windows.".into())
    }
}

/// Decodes as much of `pending` as is valid UTF-8 and keeps a split character for the next read.
fn take_utf8(pending: &mut Vec<u8>) -> String {
    match std::str::from_utf8(pending) {
        Ok(text) => {
            let text = text.to_string();
            pending.clear();
            text
        }
        Err(error) if error.error_len().is_none() => {
            let valid = error.valid_up_to();
            let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
            pending.drain(..valid);
            text
        }
        Err(_) => {
            let text = String::from_utf8_lossy(pending).into_owned();
            pending.clear();
            text
        }
    }
}

fn system_root() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
}

fn system_exe(name: &str) -> String {
    system_root()
        .join("System32")
        .join(name)
        .display()
        .to_string()
}

fn windows_powershell() -> String {
    system_root()
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
        .display()
        .to_string()
}

fn pwsh_path() -> Option<PathBuf> {
    if let Some(found) = which("pwsh.exe") {
        return Some(found);
    }
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
    let candidate = Path::new(&program_files).join(r"PowerShell\7\pwsh.exe");
    candidate.is_file().then_some(candidate)
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::{prepare_script, take_utf8};

    #[test]
    fn keeps_split_character() {
        let bytes = "é".as_bytes();
        let mut pending = vec![b'a', bytes[0]];
        assert_eq!(take_utf8(&mut pending), "a");
        pending.push(bytes[1]);
        assert_eq!(take_utf8(&mut pending), "é");
        assert!(pending.is_empty());
    }

    #[test]
    fn prepares_a_powershell_script_with_bom_and_crlf() {
        let path = prepare_script("Write-Host \"hi\"\nGet-Date\r\n", "ps1").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert_eq!(text, "Write-Host \"hi\"\r\nGet-Date\r\n");
        assert!(path.ends_with(".ps1"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn prepares_a_batch_script_without_a_bom() {
        let path = prepare_script("echo hi\necho bye", "cmd").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes, b"echo hi\r\necho bye");
        assert!(path.ends_with(".cmd"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_an_unknown_script_extension() {
        assert!(prepare_script("echo hi", "exe").is_err());
    }
}
