//! Starts a long-lived program that is not a child of this app.
//!
//! Windows files a program under whatever started it. MEGA Sync started from
//! here was listed inside ce-desktop-tools in Task Manager, and its memory and
//! CPU were added to this app's. A short-lived `cmd` starts the program
//! and exits, so nothing links the two.

#[cfg(windows)]
pub fn start(program: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let line = command_line(program)
        .ok_or_else(|| format!("Couldn't start {}: unsupported path.", program.display()))?;
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let status = Command::new(
        std::path::Path::new(&windows)
            .join("System32")
            .join("cmd.exe"),
    )
    .raw_arg(line)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .creation_flags(CREATE_NO_WINDOW)
    .status()
    .map_err(|error| format!("Couldn't start {}: {error}", program.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Couldn't start {}.", program.display()))
    }
}

/// `cmd` expands `%name%` even inside quotes, so such a path is refused.
#[cfg(any(windows, test))]
fn command_line(program: &std::path::Path) -> Option<String> {
    let path = program.to_str()?;
    if path.contains(['%', '"']) {
        return None;
    }
    Some(format!(r#"/d /s /c "start "" "{path}"""#))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::command_line;

    #[test]
    fn a_path_with_spaces_and_symbols_stays_one_argument() {
        assert_eq!(
            command_line(Path::new(r"C:\A & B\MEGA sync.exe")).as_deref(),
            Some(r#"/d /s /c "start "" "C:\A & B\MEGA sync.exe"""#)
        );
    }

    #[test]
    fn a_path_cmd_would_rewrite_is_refused() {
        assert_eq!(command_line(Path::new(r"C:\%TEMP%\a.exe")), None);
    }
}
