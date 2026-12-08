use paneye_core::AppSettings;

use crate::{AppPaths, StoreError, atomic_write_json, load_json_with_backup};

pub fn load_settings(paths: &AppPaths) -> Result<AppSettings, StoreError> {
    let path = paths.settings_path();
    Ok(load_json_with_backup::<AppSettings>(&path)?.unwrap_or_default())
}

pub fn save_settings(paths: &AppPaths, settings: &AppSettings) -> Result<(), StoreError> {
    atomic_write_json(&paths.settings_path(), settings)
}
