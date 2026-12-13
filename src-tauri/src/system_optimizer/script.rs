//! Runs one user-reviewed PowerShell script with a timeout and cancel.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::SystemOptimizer;
use super::chat::clip;

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT: usize = 32 * 1024;
const MAX_SCRIPT: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub timed_out: bool,
    pub cancelled: bool,
    pub output: String,
}

pub fn run(state: &SystemOptimizer, script: &str) -> Result<ScriptResult, String> {
    let script = script.trim();
    if script.is_empty() {
        return Err("The script is empty.".into());
    }
    if script.len() > MAX_SCRIPT {
        return Err("That script is too long to run.".into());
    }
    if state
        .script_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A script is already running.".into());
    }
    state.script_cancel.store(false, Ordering::SeqCst);
    let result = run_inner(state, script);
    state.script_running.store(false, Ordering::SeqCst);
    if let Ok(mut pid) = state.script_pid.lock() {
        *pid = None;
    }
    result
}

pub fn cancel(state: &SystemOptimizer) {
    state.script_cancel.store(true, Ordering::SeqCst);
    let pid = state.script_pid.lock().ok().and_then(|guard| *guard);
    if let Some(pid) = pid {
        kill_pid(pid);
    }
}

fn run_inner(state: &SystemOptimizer, script: &str) -> Result<ScriptResult, String> {
    let path = temp_script_path();
    write_script(&path, script)?;
    let spawned = spawn(&path);
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
    };
    if let Ok(mut pid) = state.script_pid.lock() {
        *pid = Some(child.id());
    }
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_thread = std::thread::spawn(move || read_pipe(stdout_pipe));
    let stderr_thread = std::thread::spawn(move || read_pipe(stderr_pipe));
    let started = Instant::now();
    let mut timed_out = false;
    let mut cancelled = false;
    loop {
        if state.script_cancel.load(Ordering::SeqCst) {
            cancelled = true;
            let _ = child.kill();
            kill_pid(child.id());
            break;
        }
        if started.elapsed() >= TIMEOUT {
            timed_out = true;
            let _ = child.kill();
            kill_pid(child.id());
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(error) => {
                let _ = std::fs::remove_file(&path);
                return Err(format!("Couldn't wait for PowerShell: {error}"));
            }
        }
    }
    let status = child.wait().ok();
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    let exit_code = status.and_then(|status| status.code()).unwrap_or(-1);
    let mut output = String::new();
    if cancelled {
        output.push_str("The script was stopped.\n");
    } else if timed_out {
        output.push_str("The script timed out after 60 seconds.\n");
    }
    output.push_str(&format!("exit code {exit_code}\n"));
    if !stdout.is_empty() {
        output.push_str(&stdout);
        if !stdout.ends_with('\n') {
            output.push('\n');
        }
    }
    if !stderr.is_empty() {
        output.push_str(&stderr);
    }
    Ok(ScriptResult {
        stdout: clip(&stdout, MAX_OUTPUT),
        stderr: clip(&stderr, MAX_OUTPUT),
        exit_code,
        timed_out,
        cancelled,
        output: clip(&output, MAX_OUTPUT),
    })
}

fn temp_script_path() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("ce-optimizer-{stamp}.ps1"))
}

fn write_script(path: &PathBuf, script: &str) -> Result<(), String> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(script.as_bytes());
    std::fs::write(path, bytes).map_err(|error| format!("Couldn't write the script: {error}"))
}

fn spawn(path: &PathBuf) -> Result<std::process::Child, String> {
    let powershell = powershell_path();
    let mut command = Command::new(&powershell);
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("OPENAI_API_KEY");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map_err(|error| format!("Couldn't start PowerShell: {error}"))
}

fn powershell_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}

fn read_pipe(pipe: Option<impl Read>) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut bytes = Vec::new();
    let _ = pipe.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn kill_pid(pid: u32) {
    let mut command = Command::new(taskkill_path());
    command.args(["/PID", &pid.to_string(), "/T", "/F"]);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command.status();
}

fn taskkill_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32\\taskkill.exe")
}
