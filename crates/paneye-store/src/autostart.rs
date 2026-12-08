use std::{fs, path::Path};

use crate::{AppPaths, StoreError};

pub const LAUNCH_AGENT_LABEL: &str = "io.paneye.app";

pub fn is_autostart_enabled(paths: &AppPaths) -> bool {
    paths.launch_agent_plist_path().exists()
}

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

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
