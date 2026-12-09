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

pub const MAX_MENUBAR_NAME_UNITS: usize = 8;

fn char_display_units(ch: char) -> usize {
    if ch.is_ascii() { 1 } else { 2 }
}

fn display_units(s: &str) -> usize {
    s.chars().map(char_display_units).sum()
}

fn truncate_display_units(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut used = 0_usize;
    for ch in s.chars() {
        let w = char_display_units(ch);
        if used + w > max_units {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.trim_end_matches(['-', ' ']).to_string()
}

/// Fits a stock name into a fixed menu bar budget (8 units = 4 Chinese characters).
/// Names that already fit (e.g. "哈药股份", "腾讯控股", "美团-W") are kept verbatim;
/// longer HK/verbose names first drop "-SW"/"-W"/"-B"/"-S" before capping at 4 CJK chars.
pub fn fit_menubar_name(name: &str, max_units: usize) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() || display_units(trimmed) <= max_units {
        return trimmed.to_string();
    }

    let mut candidate = trimmed;
    for suffix in ["-SW", "-W", "-B", "-S"] {
        if let Some(stripped) = candidate.strip_suffix(suffix) {
            candidate = stripped.trim();
            break;
        }
    }

    let fitted = truncate_display_units(candidate, max_units);
    if fitted.is_empty() {
        truncate_display_units(trimmed, max_units)
    } else {
        fitted
    }
}

pub fn fmt_menubar_pct(pct: f64) -> String {
    if pct.abs() >= 1000.0 {
        format!("{pct:+.0}%")
    } else if pct.abs() >= 100.0 {
        format!("{pct:+.1}%")
    } else {
        fmt_pct(pct)
    }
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

pub fn fmt_number_commas(price: f64, decimals: usize) -> String {
    let fixed = format!("{price:.decimals$}");
    let (neg, unsigned) = if let Some(rest) = fixed.strip_prefix('-') {
        (true, rest)
    } else {
        (false, fixed.as_str())
    };
    let (int_part, frac_part) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let bytes = int_part.as_bytes();
    let mut grouped = String::with_capacity(bytes.len() + bytes.len() / 3 + 8);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(b as char);
    }
    let mut out = String::with_capacity(grouped.len() + frac_part.len() + 2);
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac_part.is_empty() {
        out.push('.');
        out.push_str(frac_part);
    }
    out
}

pub fn fmt_price_commas(price: f64, market: Market) -> String {
    let decimals = if market == Market::Hk && price > 0.0 && price < 10.0 {
        3
    } else {
        2
    };
    fmt_number_commas(price, decimals)
}

pub fn compute_order_book_ratio(quote: &Quote) -> Option<f64> {
    let bid_sum: f64 = quote.bid.iter().flatten().map(|(_, vol)| *vol).sum();
    let ask_sum: f64 = quote.ask.iter().flatten().map(|(_, vol)| *vol).sum();
    let total = bid_sum + ask_sum;
    if total <= 0.0 {
        None
    } else {
        Some((bid_sum - ask_sum) / total * 100.0)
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
    let mut best = quotes[0];
    let mut best_abs = best.pct_change().abs();
    for &q in &quotes[1..] {
        let abs = q.pct_change().abs();
        if abs > best_abs {
            best = q;
            best_abs = abs;
        }
    }
    best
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
                let fname = fit_menubar_name(&best.name, MAX_MENUBAR_NAME_UNITS);
                vec![
                    ColoredSpan {
                        text: format!("{fname} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_menubar_pct(pct),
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
                let fname = fit_menubar_name(&picked.name, MAX_MENUBAR_NAME_UNITS);
                vec![
                    ColoredSpan {
                        text: format!("{fname} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_menubar_pct(pct),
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
                let fname = fit_menubar_name(&picked.name, MAX_MENUBAR_NAME_UNITS);
                vec![
                    ColoredSpan {
                        text: format!("{fname} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_menubar_pct(pct),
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
                let fname = fit_menubar_name(&idx.name, MAX_MENUBAR_NAME_UNITS);
                vec![
                    ColoredSpan {
                        text: format!("{fname} "),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_menubar_pct(pct),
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
                        text: "自选均值 ".to_string(),
                        direction: PriceDirection::Flat,
                    },
                    ColoredSpan {
                        text: fmt_menubar_pct(avg),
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

    let (final_dir, final_tooltip) = if state.offline {
        if mode != DisplayMode::IconOnly {
            if compact {
                spans.push(ColoredSpan {
                    text: " !".to_string(),
                    direction: PriceDirection::Offline,
                });
            } else if let Some(last) = spans.last_mut() {
                last.direction = PriceDirection::Offline;
            }
        }
        (PriceDirection::Offline, format!("{tooltip} · 离线"))
    } else {
        (direction, tooltip)
    };

    MenubarSummary {
        title: spans_to_title(&spans),
        spans,
        direction: final_dir,
        tooltip: final_tooltip,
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
            pe_ratio: None,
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
        assert_eq!(s.title, "上证指数 +1.11%");
        assert!(s.tooltip.contains("3640.00"));

        // Average
        state.settings.display_mode = DisplayMode::Average;
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "自选均值 +0.70%");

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

        // Legacy settings JSON defaults floating_pill_enabled to false and poll window to workdays 09:00-16:00
        let legacy: crate::model::AppSettings =
            serde_json::from_str(r#"{"disclaimer_accepted":true}"#).unwrap();
        assert!(legacy.disclaimer_accepted);
        assert!(!legacy.floating_pill_enabled);
        assert!(!legacy.floating_pill_compact);
        assert_eq!(legacy.floating_pill_opacity, 90);
        assert_eq!(legacy.floating_pill_pos, None);
        assert!(legacy.poll_window_enabled);
        assert!(legacy.poll_weekdays_only);
        assert_eq!(legacy.poll_start_minute, 540);
        assert_eq!(legacy.poll_end_minute, 960);
    }

    #[test]
    fn fits_menubar_names_pcts_ties_and_offline() {
        assert_eq!(fit_menubar_name("哈药股份", MAX_MENUBAR_NAME_UNITS), "哈药股份");
        assert_eq!(fit_menubar_name("腾讯控股", MAX_MENUBAR_NAME_UNITS), "腾讯控股");
        assert_eq!(fit_menubar_name("阿里巴巴-W", MAX_MENUBAR_NAME_UNITS), "阿里巴巴");
        assert_eq!(fit_menubar_name("京东集团-SW", MAX_MENUBAR_NAME_UNITS), "京东集团");
        assert_eq!(fit_menubar_name("中国石油股份", MAX_MENUBAR_NAME_UNITS), "中国石油");
        assert_eq!(fit_menubar_name("美团-W", MAX_MENUBAR_NAME_UNITS), "美团-W");
        assert_eq!(fit_menubar_name("*ST正平", MAX_MENUBAR_NAME_UNITS), "*ST正平");

        assert_eq!(fmt_menubar_pct(10.06), "+10.06%");
        assert_eq!(fmt_menubar_pct(125.43), "+125.4%");
        assert_eq!(fmt_menubar_pct(-125.43), "-125.4%");
        assert_eq!(fmt_menubar_pct(1250.0), "+1250%");
        assert_eq!(fmt_menubar_pct(-2.01), "-2.01%");
        assert_eq!(fmt_menubar_pct(0.0), "0.00%");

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
            ],
            Default::default(),
        );
        state.apply_quotes(vec![
            make_quote("sh600519", "贵州茅台", Market::A, 102.0, 100.0), // +2.00%
            make_quote("hk00700", "腾讯控股", Market::Hk, 98.0, 100.0),   // -2.00%
        ]);
        // Tie keeps earlier watchlist item cleanly
        let s = format_menubar(&state, 0);
        assert_eq!(s.title, "贵州茅台 +2.00%");

        // Offline keeps fixed width (no "(离线)" suffix overflow), turns pct amber & updates tooltip
        state.offline = true;
        let off = format_menubar(&state, 0);
        assert_eq!(off.title, "贵州茅台 +2.00%");
        assert_eq!(off.direction, PriceDirection::Offline);
        assert_eq!(off.spans[1].direction, PriceDirection::Offline);
        assert!(off.tooltip.ends_with(" · 离线"));

        assert_eq!(fmt_price_commas(1506.35, Market::A), "1,506.35");
        assert_eq!(fmt_price_commas(350.52, Market::Hk), "350.52");
        assert_eq!(fmt_price_commas(8.123, Market::Hk), "8.123");

        let mut book_q = make_quote("sh600519", "贵州茅台", Market::A, 1506.35, 1532.88);
        assert_eq!(compute_order_book_ratio(&book_q), None);
        book_q.bid[0] = Some((1506.34, 600.0));
        book_q.ask[0] = Some((1506.36, 400.0));
        let ratio = compute_order_book_ratio(&book_q).unwrap();
        assert!((ratio - 20.0).abs() < 1e-6);
    }
}
