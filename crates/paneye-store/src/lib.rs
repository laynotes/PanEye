pub mod autostart;
pub mod settings;
pub mod watchlist;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

pub use autostart::{LAUNCH_AGENT_LABEL, is_autostart_enabled, set_autostart};
pub use settings::{load_settings, save_settings};
pub use watchlist::{default_watchlist, load_watchlist, save_watchlist};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("platform error: {0}")]
    Platform(String),
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub launch_agents_dir: PathBuf,
}

impl AppPaths {
    pub fn default_macos() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        Self {
            data_dir: home.join("Library/Application Support/PanEye"),
            logs_dir: home.join("Library/Logs/PanEye"),
            launch_agents_dir: home.join("Library/LaunchAgents"),
        }
    }

    pub fn default_windows_from(
        appdata: Option<PathBuf>,
        localappdata: Option<PathBuf>,
        userprofile: Option<PathBuf>,
    ) -> Self {
        let base_data = appdata
            .or_else(|| localappdata.clone())
            .or(userprofile)
            .unwrap_or_else(std::env::temp_dir);
        let data_dir = base_data.join("PanEye");
        let logs_dir = localappdata
            .map(|p| p.join("PanEye").join("Logs"))
            .unwrap_or_else(|| data_dir.join("Logs"));
        let launch_agents_dir = data_dir.join("Startup");
        Self {
            data_dir,
            logs_dir,
            launch_agents_dir,
        }
    }

    pub fn default_windows() -> Self {
        Self::default_windows_from(
            std::env::var_os("APPDATA").map(PathBuf::from),
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            std::env::var_os("USERPROFILE").map(PathBuf::from),
        )
    }

    pub fn default_for_os() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::default_macos()
        }
        #[cfg(target_os = "windows")]
        {
            Self::default_windows()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            Self {
                data_dir: home.join(".config/paneye"),
                logs_dir: home.join(".local/state/paneye/logs"),
                launch_agents_dir: home.join(".config/autostart"),
            }
        }
    }

    pub fn from_base_dir(base: PathBuf) -> Self {
        Self {
            data_dir: base.join("data"),
            logs_dir: base.join("logs"),
            launch_agents_dir: base.join("launch_agents"),
        }
    }

    pub fn watchlist_path(&self) -> PathBuf {
        self.data_dir.join("watchlist.json")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    pub fn quote_cache_path(&self) -> PathBuf {
        self.data_dir.join("quotes_cache.json")
    }

    pub fn launch_agent_plist_path(&self) -> PathBuf {
        self.launch_agents_dir
            .join(format!("{LAUNCH_AGENT_LABEL}.plist"))
    }
}

pub fn atomic_write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let tmp_path = path.with_file_name(format!("{file_name}.tmp.{}", std::process::id()));

    let bytes = serde_json::to_vec_pretty(value)?;
    let write_res: Result<(), std::io::Error> = (|| {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuoteCache {
    pub saved_ts: i64,
    pub quotes: Vec<paneye_core::Quote>,
}

pub fn load_quote_cache(paths: &AppPaths) -> Option<QuoteCache> {
    match load_json_with_backup::<QuoteCache>(&paths.quote_cache_path()) {
        Ok(cache) => cache,
        Err(err) => {
            tracing::warn!(error = %err, "failed to load quote cache");
            None
        }
    }
}

pub fn save_quote_cache(
    paths: &AppPaths,
    quotes: &[paneye_core::Quote],
    saved_ts: i64,
) -> Result<(), StoreError> {
    let payload = QuoteCache {
        saved_ts,
        quotes: quotes.to_vec(),
    };
    atomic_write_json(&paths.quote_cache_path(), &payload)
}

pub fn load_json_with_backup<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    if !path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(path)?;
    match serde_json::from_str::<T>(&raw) {
        Ok(val) => Ok(Some(val)),
        Err(err) => {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("corrupt.json");
            let backup_path = path.with_file_name(format!("{file_name}.corrupt.{ts}.bak"));
            tracing::warn!(
                path = %path.display(),
                backup = %backup_path.display(),
                error = %err,
                "corrupt JSON file backed up; falling back to defaults"
            );
            let _ = fs::rename(path, backup_path);
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use paneye_core::{DisplayMode, Market, WatchlistItem};

    use super::*;

    fn temp_paths(name: &str) -> AppPaths {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("paneye_store_test_{name}_{ts}"));
        AppPaths::from_base_dir(dir)
    }

    #[test]
    fn watchlist_roundtrip_and_corrupt_backup() {
        let paths = temp_paths("watchlist");
        let list = vec![WatchlistItem {
            symbol: "sh600519".into(),
            name: "贵州茅台".into(),
            market: Market::A,
        }];
        save_watchlist(&paths, &list).unwrap();
        let loaded = load_watchlist(&paths).unwrap();
        assert_eq!(loaded, list);

        // Corrupt the file and verify backup + default fallback
        fs::write(paths.watchlist_path(), "{not valid json").unwrap();
        let recovered = load_watchlist(&paths).unwrap();
        assert_eq!(recovered, default_watchlist());

        let backups: Vec<_> = fs::read_dir(&paths.data_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .collect();
        assert_eq!(backups.len(), 1);

        let _ = fs::remove_dir_all(paths.data_dir.parent().unwrap());
    }

    #[test]
    fn settings_and_autostart_roundtrip() {
        let paths = temp_paths("settings");
        let s = paneye_core::AppSettings {
            display_mode: DisplayMode::Multi,
            disclaimer_accepted: true,
            taskbar_enabled: true,
            taskbar_source_mode: paneye_core::TaskbarSourceMode::MultiStock,
            taskbar_slot_count: 3,
            taskbar_multi_pick: paneye_core::TaskbarMultiPick::Pinned,
            taskbar_multi_rotate: true,
            taskbar_pinned_symbols: vec!["sh600519".into(), "hk00700".into()],
            taskbar_layout: paneye_core::TaskbarLayout::SingleLine,
            taskbar_font_scale: paneye_core::TaskbarFontScale::Large,
            taskbar_color_style: paneye_core::TaskbarColorStyle::StealthMono,
            taskbar_name_style: paneye_core::TaskbarNameStyle::Code,
            taskbar_show_chg: true,
            taskbar_show_arrow: true,
            taskbar_align: paneye_core::TaskbarAlign::Left,
            taskbar_offset_px: -16,
            ..Default::default()
        };
        save_settings(&paths, &s).unwrap();
        let loaded = load_settings(&paths).unwrap();
        assert_eq!(loaded, s);

        #[cfg(not(target_os = "windows"))]
        {
            let exe = Path::new("/Applications/PanEye.app/Contents/MacOS/paneye-app");
            set_autostart(&paths, true, exe).unwrap();
            assert!(is_autostart_enabled(&paths));
            let plist = fs::read_to_string(paths.launch_agent_plist_path()).unwrap();
            assert!(plist.contains(LAUNCH_AGENT_LABEL));
            assert!(plist.contains("/Applications/PanEye.app/Contents/MacOS/paneye-app"));

            set_autostart(&paths, false, exe).unwrap();
            assert!(!is_autostart_enabled(&paths));
        }

        let _ = fs::remove_dir_all(paths.data_dir.parent().unwrap());
    }

    #[test]
    fn windows_paths_resolution() {
        let full = AppPaths::default_windows_from(
            Some(PathBuf::from(r"C:\Users\demo\AppData\Roaming")),
            Some(PathBuf::from(r"C:\Users\demo\AppData\Local")),
            Some(PathBuf::from(r"C:\Users\demo")),
        );
        assert_eq!(
            full.data_dir,
            PathBuf::from(r"C:\Users\demo\AppData\Roaming").join("PanEye")
        );
        assert_eq!(
            full.logs_dir,
            PathBuf::from(r"C:\Users\demo\AppData\Local")
                .join("PanEye")
                .join("Logs")
        );

        let fallback = AppPaths::default_windows_from(
            None,
            None,
            Some(PathBuf::from(r"C:\Users\demo")),
        );
        assert_eq!(fallback.data_dir, PathBuf::from(r"C:\Users\demo").join("PanEye"));
        assert_eq!(fallback.logs_dir, fallback.data_dir.join("Logs"));
    }

    #[test]
    fn quote_cache_roundtrip() {
        let paths = temp_paths("quotes_cache");
        assert!(load_quote_cache(&paths).is_none());

        let quote = paneye_core::Quote {
            symbol: "sh600519".into(),
            name: "贵州茅台".into(),
            market: Market::A,
            price: 1502.0,
            prev_close: 1532.88,
            open: 1530.0,
            high: 1535.0,
            low: 1499.0,
            volume: 40335.0,
            amount: 6_113_999_599.0,
            turnover_pct: Some(0.32),
            pe_ratio: None,
            bid: [None; 5],
            ask: [None; 5],
            ts: 1_700_000_000,
            source: paneye_core::Source::Tencent,
            delayed: false,
            suspect: false,
            state: paneye_core::TradingState::Closed,
        };
        save_quote_cache(&paths, std::slice::from_ref(&quote), 1_700_000_123).unwrap();
        let loaded = load_quote_cache(&paths).expect("quote cache loads");
        assert_eq!(loaded.saved_ts, 1_700_000_123);
        assert_eq!(loaded.quotes, vec![quote]);

        let _ = fs::remove_dir_all(paths.data_dir.parent().unwrap());
    }
}
