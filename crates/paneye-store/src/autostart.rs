#[cfg(not(target_os = "windows"))]
use std::fs;
use std::path::Path;

use crate::{AppPaths, StoreError};

pub const LAUNCH_AGENT_LABEL: &str = "io.paneye.app";

pub fn format_windows_run_command(executable_path: &Path) -> String {
    format!("\"{}\"", executable_path.to_string_lossy())
}

#[cfg(not(target_os = "windows"))]
pub fn is_autostart_enabled(paths: &AppPaths) -> bool {
    paths.launch_agent_plist_path().exists()
}

#[cfg(not(target_os = "windows"))]
pub fn set_autostart(
    paths: &AppPaths,
    enabled: bool,
    executable_path: &Path,
) -> Result<(), StoreError> {
    let plist_path = paths.launch_agent_plist_path();
    if !enabled {
        if plist_path.exists() {
            fs::remove_file(plist_path)?;
        }
        return Ok(());
    }

    if let Some(parent) = plist_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let escaped_exe = escape_xml(&executable_path.to_string_lossy());
    let stdout_log = escape_xml(&paths.logs_dir.join("paneye.stdout.log").to_string_lossy());
    let stderr_log = escape_xml(&paths.logs_dir.join("paneye.stderr.log").to_string_lossy());

    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LAUNCH_AGENT_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped_exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
    <key>StandardOutPath</key>
    <string>{stdout_log}</string>
    <key>StandardErrorPath</key>
    <string>{stderr_log}</string>
</dict>
</plist>
"#
    );

    fs::create_dir_all(&paths.logs_dir)?;
    fs::write(plist_path, content)?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "windows")]
const WINDOWS_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const WINDOWS_RUN_VALUE: &str = "PanEye";
#[cfg(target_os = "windows")]
const WINDOWS_STARTUP_APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Windows stores whether a Run entry is enabled in `StartupApproved\Run`
/// (written when the user toggles it in Task Manager / Settings > Startup).
/// The first byte's low bit is 1 when the entry is disabled (0x03/0x07) and
/// 0 when enabled (0x02/0x06).
#[cfg(target_os = "windows")]
fn is_startup_approved_disabled(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(byte) if byte & 1 == 1)
}

#[cfg(target_os = "windows")]
fn open_startup_key_read_write(path: &str) -> Result<windows_registry::Key, StoreError> {
    // `CURRENT_USER.open(path)` only requests KEY_READ, which silently fails
    // RegDeleteValueW with ERROR_ACCESS_DENIED. Deleting values needs
    // KEY_WRITE too, so open/create the key with read+write access.
    windows_registry::CURRENT_USER
        .options()
        .read()
        .write()
        .create()
        .open(path)
        .map_err(|err| StoreError::Platform(err.to_string()))
}

#[cfg(target_os = "windows")]
fn remove_value_if_present(key: &windows_registry::Key, name: &str) -> Result<(), StoreError> {
    if key.get_value(name).is_err() {
        return Ok(());
    }
    key.remove_value(name)
        .map_err(|err| StoreError::Platform(err.to_string()))
}

#[cfg(target_os = "windows")]
fn clear_startup_approved() -> Result<(), StoreError> {
    let key = open_startup_key_read_write(WINDOWS_STARTUP_APPROVED_KEY)?;
    remove_value_if_present(&key, WINDOWS_RUN_VALUE)
}

#[cfg(target_os = "windows")]
pub fn is_autostart_enabled(_paths: &AppPaths) -> bool {
    let Ok(key) = windows_registry::CURRENT_USER.open(WINDOWS_RUN_KEY) else {
        return false;
    };
    if !matches!(key.get_string(WINDOWS_RUN_VALUE), Ok(val) if !val.trim().is_empty()) {
        return false;
    }
    if let Ok(approved) = windows_registry::CURRENT_USER.open(WINDOWS_STARTUP_APPROVED_KEY) {
        if let Ok(bytes) = approved.get_value(WINDOWS_RUN_VALUE) {
            if is_startup_approved_disabled(&bytes) {
                return false;
            }
        }
    }
    true
}

#[cfg(target_os = "windows")]
pub fn set_autostart(
    _paths: &AppPaths,
    enabled: bool,
    executable_path: &Path,
) -> Result<(), StoreError> {
    if !enabled {
        let key = open_startup_key_read_write(WINDOWS_RUN_KEY)?;
        remove_value_if_present(&key, WINDOWS_RUN_VALUE)?;
        clear_startup_approved()?;
        return Ok(());
    }

    let key = open_startup_key_read_write(WINDOWS_RUN_KEY)?;
    let cmd = format_windows_run_command(executable_path);
    key.set_string(WINDOWS_RUN_VALUE, &cmd)
        .map_err(|err| StoreError::Platform(err.to_string()))?;
    // A previous disable via Task Manager leaves a disabled marker behind;
    // clear it so the entry is actually active again.
    clear_startup_approved()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_windows_run_command_with_quotes() {
        let cmd = format_windows_run_command(Path::new(r"C:\Program Files\PanEye\paneye-app.exe"));
        assert_eq!(cmd, "\"C:\\Program Files\\PanEye\\paneye-app.exe\"");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_startup_approved_disabled_flag() {
        assert!(is_startup_approved_disabled(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_disabled(&[0x07, 0, 0, 0]));
        assert!(!is_startup_approved_disabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_startup_approved_disabled(&[0x06, 0, 0, 0]));
        assert!(!is_startup_approved_disabled(&[]));
    }
}
