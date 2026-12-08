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
pub struct ColoredSpan {
    pub text: String,
    pub direction: PriceDirection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenubarSummary {
    pub title: String,
    pub spans: Vec<ColoredSpan>,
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

fn spans_to_title(spans: &[ColoredSpan]) -> String {
    let mut out = String::new();
    for sp in spans {
        out.push_str(&sp.text);
    }
    out
}

fn pick_leader<'a>(quotes: &[&'a Quote]) -> &'a Quote {
    quotes
        .iter()
        .copied()
        .max_by(|a, b| {
            a.pct_change()
                .abs()
                .partial_cmp(&b.pct_change().abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap()
}

fn compact_pct_1(pct: f64) -> String {
    if pct > 0.0001 {
        format!("+{pct:.1}%")
    } else if pct < -0.0001 {
        format!("{pct:.1}%")
    } else {
        "0.0%".to_string()
    }
}

fn compact_pct_no_sign(pct: f64) -> String {
    if pct > 0.0001 {
        format!("+{pct:.1}")
    } else if pct < -0.0001 {
        format!("{pct:.1}")
    } else {
        "0.0".to_string()
    }
}

fn format_with_mode(
    state: &CoreState,
    rotate_index: usize,
    mode: DisplayMode,
    compact: bool,
) -> MenubarSummary {
    let ordered_quotes: Vec<&Quote> = state
        .watchlist
        .iter()
        .filter_map(|item| state.quotes.get(&item.symbol))
        .collect();

    if ordered_quotes.is_empty() {
        let mut spans = Vec::new();
        if mode != DisplayMode::IconOnly {
            spans.push(ColoredSpan {
                text: if state.offline {
                    if compact { "离线" } else { "盘眼 离线" }.to_string()
                } else {
                    "盘眼 --".to_string()
                },
                direction: if state.offline {
                    PriceDirection::Offline
                } else {
                    PriceDirection::Flat
                },
            });
        }
        return MenubarSummary {
            title: spans_to_title(&spans),
            spans,
            direction: if state.offline {
                PriceDirection::Offline
            } else {
                PriceDirection::Flat
            },
            tooltip: "盘眼 PanEye · 等待行情数据".to_string(),
        };
    }

    let (mut spans, direction, tooltip) = match mode {
        DisplayMode::Leader => {
            let best = pick_leader(&ordered_quotes);
            let pct = best.pct_change();
            let dir = PriceDirection::from_pct(pct);
            let spans = if compact {
                let sname = short_name(&best.name);
                let ch = sname.chars().next().unwrap_or('股');
                vec![
                    ColoredSpan {
                        text: format!("{ch} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: compact_pct_1(pct),
                        direction: dir,
                    },
                ]
            } else {
                vec![
                    ColoredSpan {
                        text: format!("{} ", best.name),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_pct(pct),
                        direction: dir,
                    },
                ]
            };
            (
                spans,
                dir,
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
            let dir = PriceDirection::from_pct(pct);
            let spans = if compact {
                let sname = short_name(&picked.name);
                let ch = sname.chars().next().unwrap_or('股');
                vec![
                    ColoredSpan {
                        text: format!("{ch} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: compact_pct_1(pct),
                        direction: dir,
                    },
                ]
            } else {
                vec![
                    ColoredSpan {
                        text: format!("{} ", picked.name),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_pct(pct),
                        direction: dir,
                    },
                ]
            };
            (
                spans,
                dir,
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
            let dir = PriceDirection::from_pct(pct);
            let spans = if compact {
                let sname = short_name(&picked.name);
                let ch = sname.chars().next().unwrap_or('股');
                vec![
                    ColoredSpan {
                        text: format!("{ch} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: compact_pct_1(pct),
                        direction: dir,
                    },
                ]
            } else {
                vec![
                    ColoredSpan {
                        text: format!("{} ", picked.name),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_pct(pct),
                        direction: dir,
                    },
                ]
            };
            (
                spans,
                dir,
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
            let dir = PriceDirection::from_pct(pct);
            let spans = if compact {
                let sname = short_name(&idx.name);
                let short: String = sname.chars().take(2).collect();
                vec![
                    ColoredSpan {
                        text: format!("{short} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: compact_pct_1(pct),
                        direction: dir,
                    },
                ]
            } else {
                vec![
                    ColoredSpan {
                        text: format!("{} ", idx.name),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: format!("{:.2} {}", idx.price, fmt_pct(pct)),
                        direction: dir,
                    },
                ]
            };
            (
                spans,
                dir,
                format!("{} {:.2} ({})", idx.name, idx.price, fmt_pct(pct)),
            )
        }
        DisplayMode::Average => {
            let sum: f64 = ordered_quotes.iter().map(|q| q.pct_change()).sum();
            let avg = sum / ordered_quotes.len() as f64;
            let dir = PriceDirection::from_pct(avg);
            let spans = if compact {
                vec![
                    ColoredSpan {
                        text: "均 ".to_string(),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: compact_pct_1(avg),
                        direction: dir,
                    },
                ]
            } else {
                vec![
                    ColoredSpan {
                        text: "自选 ".to_string(),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_pct(avg),
                        direction: dir,
                    },
                ]
            };
            (
                spans,
                dir,
                format!("自选 {} 只均涨跌 {}", ordered_quotes.len(), fmt_pct(avg)),
            )
        }
        DisplayMode::Multi => {
            let mut spans = Vec::new();
            for (i, q) in ordered_quotes.iter().take(3).enumerate() {
                if i > 0 {
                    spans.push(ColoredSpan {
                        text: " ".to_string(),
                        direction: PriceDirection::Flat,
                    });
                }
                let ch = short_name(&q.name).chars().next().unwrap_or('股');
                let pct = q.pct_change();
                let dir = PriceDirection::from_pct(pct);
                spans.push(ColoredSpan {
                    text: ch.to_string(),
                    direction: PriceDirection::Flat,
                });
                spans.push(ColoredSpan {
                    text: compact_pct_no_sign(pct),
                    direction: dir,
                });
            }
            let first_dir = PriceDirection::from_pct(ordered_quotes[0].pct_change());
            (
                spans,
                first_dir,
                ordered_quotes
                    .iter()
                    .take(3)
                    .map(|q| format!("{} {}", short_name(&q.name), fmt_pct(q.pct_change())))
                    .collect::<Vec<_>>()
                    .join(" · "),
            )
        }
        DisplayMode::IconOnly => {
            let best = pick_leader(&ordered_quotes);
            let pct = best.pct_change();
            (
                Vec::new(),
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
    };

    let final_dir = if state.offline {
        if mode != DisplayMode::IconOnly {
            spans.push(ColoredSpan {
                text: if compact { " !" } else { " (离线)" }.to_string(),
                direction: PriceDirection::Offline,
            });
        }
        PriceDirection::Offline
    } else {
        direction
    };

    MenubarSummary {
        title: spans_to_title(&spans),
        spans,
        direction: final_dir,
        tooltip,
    }
}

pub fn format_menubar(state: &CoreState, rotate_index: usize) -> MenubarSummary {
    let mode = state.settings.display_mode.normalize_for_menubar();
    format_with_mode(state, rotate_index, mode, false)
}

/// Format menu bar at a specific adaptive width tier:
/// - `0`: User's configured `DisplayMode`
/// - `1`: Single compact item (~58pt) to survive crowded menu bars
/// - `2+`: Icon-only dot (~22pt, minimal footprint)
pub fn format_menubar_tier(state: &CoreState, rotate_index: usize, tier: u8) -> MenubarSummary {
    match tier {
        0 => format_menubar(state, rotate_index),
        1 => match state.settings.display_mode {
            DisplayMode::IconOnly => format_with_mode(state, rotate_index, DisplayMode::IconOnly, true),
            DisplayMode::Multi => format_with_mode(state, rotate_index, DisplayMode::Leader, true),
            other => format_with_mode(state, rotate_index, other, true),
        },
        _ => format_with_mode(state, rotate_index, DisplayMode::IconOnly, true),
    }
}

pub fn format_floating_pill(state: &CoreState, rotate_index: usize) -> MenubarSummary {
    let mode = if state.settings.display_mode == DisplayMode::IconOnly {
        DisplayMode::Leader
    } else {
        state.settings.display_mode
    };
    format_with_mode(state, rotate_index, mode, state.settings.floating_pill_compact)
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
    fn formats_all_menubar_modes_and_colored_spans() {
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

        // Leader -> hk00700 (+2.94%), full name unshortened
        state.settings.display_mode = DisplayMode::Leader;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "腾讯控股 +2.94%");
        assert_eq!(s.direction, PriceDirection::Up);
        assert_eq!(s.spans.len(), 2);
        assert_eq!(s.spans[0].direction, PriceDirection::Flat);
        assert_eq!(s.spans[1].direction, PriceDirection::Up);

        // Single -> locked sh600519 (-1.96%)
        state.settings.display_mode = DisplayMode::Single;
        state.settings.locked_symbol = Some("sh600519".into());
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "贵州茅台 -1.96%");
        assert_eq!(s.direction, PriceDirection::Down);

        // Rotate
        state.settings.display_mode = DisplayMode::Rotate;
        assert!(format_menubar(&state, 0).title.starts_with("贵州茅台"));
        assert!(format_menubar(&state, 1).title.starts_with("腾讯控股"));

        // Index
        state.settings.display_mode = DisplayMode::Index;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "上证指数 3640.00 +1.11%");

        // Average
        state.settings.display_mode = DisplayMode::Average;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "自选 +0.70%");

        // Legacy Multi / IconOnly normalize to single full-name Leader in menu bar
        state.settings.display_mode = DisplayMode::Multi;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "腾讯控股 +2.94%");
        assert_eq!(format_menubar_tier(&state, 0, 0).title, "腾讯控股 +2.94%");
        assert_eq!(format_menubar_tier(&state, 0, 1).title, "腾 +2.9%");
        assert_eq!(format_menubar_tier(&state, 0, 2).title, "");

        // Legacy IconOnly
        state.settings.display_mode = DisplayMode::IconOnly;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "腾讯控股 +2.94%");
        assert_eq!(s.direction, PriceDirection::Up);
        assert!(s.tooltip.contains("腾讯控股"));
    }

    #[test]
    fn formats_volumes_and_amounts() {
        assert_eq!(fmt_volume(40_335.0, Market::A), "4.0万手");
        assert_eq!(fmt_volume(463_646_977.0, Market::Index), "4.64亿手");
        assert_eq!(fmt_volume(18_808_570.0, Market::Hk), "1881万股");
        assert_eq!(fmt_amount(6_113_999_599.0), "61.14亿");
        assert_eq!(fmt_amount(39_209_353.0), "3921万");
    }

    #[test]
    fn formats_floating_pill_and_legacy_settings_defaults() {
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
            make_quote("sh600519", "贵州茅台", Market::A, 1500.0, 1530.0),
            make_quote("hk00700", "腾讯控股", Market::Hk, 350.0, 340.0),
            make_quote("sh000001", "上证指数", Market::Index, 3640.0, 3600.0),
        ]);

        assert_eq!(format_floating_pill(&state, 0).title, "腾讯控股 +2.94%");

        state.settings.display_mode = DisplayMode::IconOnly;
        assert_eq!(format_floating_pill(&state, 0).title, "腾讯控股 +2.94%");

        state.settings.display_mode = DisplayMode::Leader;
        state.settings.floating_pill_compact = true;
        assert_eq!(format_floating_pill(&state, 0).title, "腾 +2.9%");

        state.settings.display_mode = DisplayMode::IconOnly;
        assert_eq!(format_floating_pill(&state, 0).title, "腾 +2.9%");

        state.settings.display_mode = DisplayMode::Average;
        assert_eq!(format_floating_pill(&state, 0).title, "均 +0.7%");

        state.settings.display_mode = DisplayMode::Index;
        assert_eq!(format_floating_pill(&state, 0).title, "上证 +1.1%");

        // Legacy settings JSON defaults floating_pill_enabled to false
        let legacy: crate::model::AppSettings =
            serde_json::from_str(r#"{"disclaimer_accepted":true}"#).unwrap();
        assert!(legacy.disclaimer_accepted);
        assert!(!legacy.floating_pill_enabled);
        assert!(!legacy.floating_pill_compact);
        assert_eq!(legacy.floating_pill_opacity, 90);
        assert_eq!(legacy.floating_pill_pos, None);
    }
}
