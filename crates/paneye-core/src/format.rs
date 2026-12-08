use crate::{
    model::{DisplayMode, Market, Quote},
    state::CoreState,
    symbol::display_code,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceDirection {
    Up,
    Down,
    Flat,
    Offline,
}

impl PriceDirection {
    pub fn from_pct(pct: f64) -> Self {
        if pct > 0.0001 {
            Self::Up
        } else if pct < -0.0001 {
            Self::Down
        } else {
            Self::Flat
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenubarSummary {
    pub title: String,
    pub direction: PriceDirection,
    pub tooltip: String,
}

pub fn short_name(name: &str) -> String {
    let trimmed = name
        .trim()
        .trim_end_matches("-W")
        .trim_end_matches("-SW")
        .replace("控股", "")
        .replace("指数", "");
    let s = trimmed.trim();
    if s.is_empty() {
        name.to_string()
    } else {
        s.to_string()
    }
}

pub fn fmt_price(price: f64, market: Market) -> String {
    if market == Market::Hk && price > 0.0 && price < 10.0 {
        format!("{price:.3}")
    } else {
        format!("{price:.2}")
    }
}

pub fn fmt_pct(pct: f64) -> String {
    if pct > 0.0001 {
        format!("+{pct:.2}%")
    } else if pct < -0.0001 {
        format!("{pct:.2}%")
    } else {
        "0.00%".to_string()
    }
}

pub fn fmt_chg(chg: f64) -> String {
    if chg > 0.0001 {
        format!("+{chg:.2}")
    } else if chg < -0.0001 {
        format!("{chg:.2}")
    } else {
        "0.00".to_string()
    }
}

pub fn arrow_of(pct: f64) -> &'static str {
    if pct > 0.0001 {
        "▲"
    } else if pct < -0.0001 {
        "▼"
    } else {
        "—"
    }
}

pub fn fmt_volume(vol: f64, market: Market) -> String {
    if vol <= 0.0 {
        return "--".to_string();
    }
    match market {
        Market::A | Market::Index => {
            if vol >= 100_000_000.0 {
                format!("{:.2}亿手", vol / 100_000_000.0)
            } else if vol >= 10_000.0 {
                format!("{:.1}万手", vol / 10_000.0)
            } else {
                format!("{vol:.0}手")
            }
        }
        Market::Hk => {
            if vol >= 100_000_000.0 {
                format!("{:.2}亿股", vol / 100_000_000.0)
            } else if vol >= 10_000.0 {
                format!("{:.0}万股", vol / 10_000.0)
            } else {
                format!("{vol:.0}股")
            }
        }
    }
}

pub fn fmt_amount(amount: f64) -> String {
    if amount <= 0.0 {
        return "--".to_string();
    }
    if amount >= 100_000_000.0 {
        format!("{:.2}亿", amount / 100_000_000.0)
    } else if amount >= 10_000.0 {
        format!("{:.0}万", amount / 10_000.0)
    } else {
        format!("{amount:.0}")
    }
}

pub fn format_menubar(state: &CoreState, rotate_index: usize) -> MenubarSummary {
    let ordered_quotes: Vec<&Quote> = state
        .watchlist
        .iter()
        .filter_map(|item| state.quotes.get(&item.symbol))
        .collect();

    if ordered_quotes.is_empty() {
        return MenubarSummary {
            title: if state.offline {
                "盘眼 离线".to_string()
            } else {
                "盘眼 --".to_string()
            },
            direction: if state.offline {
                PriceDirection::Offline
            } else {
                PriceDirection::Flat
            },
            tooltip: "盘眼 PanEye · 等待行情数据".to_string(),
        };
    }

    let (mut title, direction, tooltip) = match state.settings.display_mode {
        DisplayMode::Leader => {
            let best = ordered_quotes
                .iter()
                .copied()
                .max_by(|a, b| {
                    a.pct_change()
                        .abs()
                        .partial_cmp(&b.pct_change().abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap();
            let pct = best.pct_change();
            (
                format!("{} {} {}", short_name(&best.name), fmt_pct(pct), arrow_of(pct)),
                PriceDirection::from_pct(pct),
                format!(
                    "{} ({}) {} {}",
                    best.name,
                    display_code(&best.symbol),
                    fmt_price(best.price, best.market),
                    fmt_pct(pct)
                ),
            )
        }
        DisplayMode::Single => {
            let picked = state
                .settings
                .locked_symbol
                .as_ref()
                .and_then(|sym| state.quotes.get(sym))
                .unwrap_or(ordered_quotes[0]);
            let pct = picked.pct_change();
            (
                format!("{} {} {}", short_name(&picked.name), fmt_pct(pct), arrow_of(pct)),
                PriceDirection::from_pct(pct),
                format!(
                    "{} ({}) {} {}",
                    picked.name,
                    display_code(&picked.symbol),
                    fmt_price(picked.price, picked.market),
                    fmt_pct(pct)
                ),
            )
        }
        DisplayMode::Rotate => {
            let picked = ordered_quotes[rotate_index % ordered_quotes.len()];
            let pct = picked.pct_change();
            (
                format!("{} {} {}", short_name(&picked.name), fmt_pct(pct), arrow_of(pct)),
                PriceDirection::from_pct(pct),
                format!(
                    "{} ({}) {} {}",
                    picked.name,
                    display_code(&picked.symbol),
                    fmt_price(picked.price, picked.market),
                    fmt_pct(pct)
                ),
            )
        }
        DisplayMode::Index => {
            let idx = state
                .quotes
                .get("sh000001")
                .or_else(|| {
                    ordered_quotes
                        .iter()
                        .copied()
                        .find(|q| q.market == Market::Index)
                })
                .unwrap_or(ordered_quotes[0]);
            let pct = idx.pct_change();
            (
                format!(
                    "{} {:.2} {} {}",
                    short_name(&idx.name),
                    idx.price,
                    fmt_pct(pct),
                    arrow_of(pct)
                ),
                PriceDirection::from_pct(pct),
                format!(
                    "{} {:.2} ({})",
                    idx.name,
                    idx.price,
                    fmt_pct(pct)
                ),
            )
        }
        DisplayMode::Average => {
            let sum: f64 = ordered_quotes.iter().map(|q| q.pct_change()).sum();
            let avg = sum / ordered_quotes.len() as f64;
            (
                format!("自选 {} {}", fmt_pct(avg), arrow_of(avg)),
                PriceDirection::from_pct(avg),
                format!("自选 {} 只均涨跌 {}", ordered_quotes.len(), fmt_pct(avg)),
            )
        }
        DisplayMode::Multi => {
            let items: Vec<String> = ordered_quotes
                .iter()
                .take(3)
                .map(|q| {
                    let first_char = short_name(&q.name)
                        .chars()
                        .next()
                        .map(|c| c.to_string())
                        .unwrap_or_default();
                    let pct = q.pct_change();
                    let compact_pct = if pct >= 0.0 {
                        format!("+{pct:.1}")
                    } else {
                        format!("{pct:.1}")
                    };
                    format!("{first_char}{compact_pct}")
                })
                .collect();
            let first_pct = ordered_quotes[0].pct_change();
            (
                items.join(" "),
                PriceDirection::from_pct(first_pct),
                ordered_quotes
                    .iter()
                    .take(3)
                    .map(|q| format!("{} {}", short_name(&q.name), fmt_pct(q.pct_change())))
                    .collect::<Vec<_>>()
                    .join(" · "),
            )
        }
    };

    let final_dir = if state.offline {
        title.push_str(" (离线)");
        PriceDirection::Offline
    } else {
        direction
    };

    MenubarSummary {
        title,
        direction: final_dir,
        tooltip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, TradingState, WatchlistItem};

    fn make_quote(symbol: &str, name: &str, market: Market, price: f64, prev: f64) -> Quote {
        Quote {
            symbol: symbol.into(),
            name: name.into(),
            market,
            price,
            prev_close: prev,
            open: prev,
            high: price.max(prev),
            low: price.min(prev),
            volume: 32_000.0,
            amount: 540_000_000.0,
            turnover_pct: Some(0.32),
            bid: [None; 5],
            ask: [None; 5],
            ts: 0,
            source: Source::Tencent,
            delayed: false,
            suspect: false,
            state: TradingState::Trading,
        }
    }

    #[test]
    fn formats_all_six_menubar_modes() {
        let mut state = CoreState::new(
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
                    symbol: "sh000001".into(),
                    name: "上证指数".into(),
                    market: Market::Index,
                },
            ],
            Default::default(),
        );
        state.apply_quotes(vec![
            make_quote("sh600519", "贵州茅台", Market::A, 1500.0, 1530.0), // -1.96%
            make_quote("hk00700", "腾讯控股", Market::Hk, 350.0, 340.0),   // +2.94%
            make_quote("sh000001", "上证指数", Market::Index, 3640.0, 3600.0), // +1.11%
        ]);

        // Leader -> hk00700 (+2.94%)
        state.settings.display_mode = DisplayMode::Leader;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "腾讯 +2.94% ▲");
        assert_eq!(s.direction, PriceDirection::Up);

        // Single -> locked sh600519 (-1.96%)
        state.settings.display_mode = DisplayMode::Single;
        state.settings.locked_symbol = Some("sh600519".into());
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "贵州茅台 -1.96% ▼");
        assert_eq!(s.direction, PriceDirection::Down);

        // Rotate
        state.settings.display_mode = DisplayMode::Rotate;
        assert!(format_menubar(&state, 0).title.starts_with("贵州茅台"));
        assert!(format_menubar(&state, 1).title.starts_with("腾讯"));

        // Index
        state.settings.display_mode = DisplayMode::Index;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "上证 3640.00 +1.11% ▲");

        // Average
        state.settings.display_mode = DisplayMode::Average;
        let s = format_menubar(&state, 0);
        assert!(s.title.starts_with("自选 +0.70% ▲"));

        // Multi
        state.settings.display_mode = DisplayMode::Multi;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "贵-2.0 腾+2.9 上+1.1");
    }

    #[test]
    fn formats_volumes_and_amounts() {
        assert_eq!(fmt_volume(40_335.0, Market::A), "4.0万手");
        assert_eq!(fmt_volume(463_646_977.0, Market::Index), "4.64亿手");
        assert_eq!(fmt_volume(18_808_570.0, Market::Hk), "1881万股");
        assert_eq!(fmt_amount(6_113_999_599.0), "61.14亿");
        assert_eq!(fmt_amount(39_209_353.0), "3921万");
    }
}
