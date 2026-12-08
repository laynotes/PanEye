use paneye_core::{Market, WatchlistItem};

use crate::{AppPaths, StoreError, atomic_write_json, load_json_with_backup};

pub fn default_watchlist() -> Vec<WatchlistItem> {
    vec![
        WatchlistItem {
            symbol: "sh600519".into(),
            name: "贵州茅台".into(),
            market: Market::A,
        },
        WatchlistItem {
            symbol: "hk00700".into(),
            name: "腾讯控股".into(),
            market: Market::Hk,
        },
        WatchlistItem {
            symbol: "sz300750".into(),
            name: "宁德时代".into(),
            market: Market::A,
        },
        WatchlistItem {
            symbol: "hk09988".into(),
            name: "阿里巴巴-W".into(),
            market: Market::Hk,
        },
        WatchlistItem {
            symbol: "sh000001".into(),
            name: "上证指数".into(),
            market: Market::Index,
        },
        WatchlistItem {
            symbol: "sz399001".into(),
            name: "深证成指".into(),
            market: Market::Index,
        },
        WatchlistItem {
            symbol: "hkHSI".into(),
            name: "恒生指数".into(),
            market: Market::Index,
        },
        WatchlistItem {
            symbol: "sh601318".into(),
            name: "中国平安".into(),
            market: Market::A,
        },
    ]
}

pub fn load_watchlist(paths: &AppPaths) -> Result<Vec<WatchlistItem>, StoreError> {
    let path = paths.watchlist_path();
    match load_json_with_backup::<Vec<WatchlistItem>>(&path)? {
        Some(list) if !list.is_empty() => Ok(list),
        _ => Ok(default_watchlist()),
    }
}

pub fn save_watchlist(paths: &AppPaths, list: &[WatchlistItem]) -> Result<(), StoreError> {
    atomic_write_json(&paths.watchlist_path(), list)
}
