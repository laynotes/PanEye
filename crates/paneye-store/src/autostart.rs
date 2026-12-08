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
pub fn is_autostart_enabled(_paths: &AppPaths) -> bool {
    let Ok(key) = windows_registry::CURRENT_USER.open(WINDOWS_RUN_KEY) else {
        return false;
    };
    matches!(key.get_string(WINDOWS_RUN_VALUE), Ok(val) if !val.trim().is_empty())
}

#[cfg(target_os = "windows")]
pub fn set_autostart(
    _paths: &AppPaths,
    enabled: bool,
    executable_path: &Path,
) -> Result<(), StoreError> {
    if !enabled {
        if let Ok(key) = windows_registry::CURRENT_USER.create(WINDOWS_RUN_KEY) {
            let _ = key.remove_value(WINDOWS_RUN_VALUE);
        }
        return Ok(());
    }

    let key = windows_registry::CURRENT_USER
        .create(WINDOWS_RUN_KEY)
        .map_err(|err| StoreError::Platform(err.to_string()))?;
    let cmd = format_windows_run_command(executable_path);
    key.set_string(WINDOWS_RUN_VALUE, &cmd)
        .map_err(|err| StoreError::Platform(err.to_string()))?;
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
}
