use std::collections::HashMap;

use crate::model::{
    AppSettings, ChartData, KlinePeriod, Quote, SortMode, Source, TickTrade, WatchlistItem,
};

const MAX_SPARKLINE_POINTS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashDirection {
    Up,
    Down,
}

/// Pure business state shared across UI shells (v1 menubar and future v2 desktop window).
#[derive(Debug, Clone)]
pub struct CoreState {
    pub watchlist: Vec<WatchlistItem>,
    pub quotes: HashMap<String, Quote>,
    pub sparklines: HashMap<String, Vec<f64>>,
    pub selected_symbol: Option<String>,
    pub chart_period: KlinePeriod,
    pub chart_cache: HashMap<(String, KlinePeriod), ChartData>,
    pub trade_cache: HashMap<String, Vec<TickTrade>>,
    pub settings: AppSettings,
    pub active_source: Source,
    pub last_updated_ts: Option<i64>,
    pub last_error: Option<String>,
    pub offline: bool,
}

impl CoreState {
    pub fn new(watchlist: Vec<WatchlistItem>, settings: AppSettings) -> Self {
        let active_source = settings.primary_source;
        Self {
            watchlist,
            quotes: HashMap::new(),
            sparklines: HashMap::new(),
            selected_symbol: None,
            chart_period: KlinePeriod::Minute,
            chart_cache: HashMap::new(),
            trade_cache: HashMap::new(),
            settings,
            active_source,
            last_updated_ts: None,
            last_error: None,
            offline: false,
        }
    }

    pub fn symbols(&self) -> Vec<String> {
        self.watchlist.iter().map(|i| i.symbol.clone()).collect()
    }

    pub fn ordered_watchlist(&self) -> Vec<&WatchlistItem> {
        let mut items: Vec<&WatchlistItem> = self.watchlist.iter().collect();
        let mode = self.settings.sort_mode;
        if mode == SortMode::Manual {
            return items;
        }
        items.sort_by(|a, b| {
            let va = self.sort_metric(&a.symbol, mode);
            let vb = self.sort_metric(&b.symbol, mode);
            match (va, vb) {
                (Some(x), Some(y)) => match mode {
                    SortMode::PctDesc | SortMode::PriceDesc => y.total_cmp(&x),
                    SortMode::PctAsc | SortMode::PriceAsc => x.total_cmp(&y),
                    SortMode::Manual => std::cmp::Ordering::Equal,
                },
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
        items
    }

    fn sort_metric(&self, symbol: &str, mode: SortMode) -> Option<f64> {
        let quote = self.quotes.get(symbol)?;
        let val = match mode {
            SortMode::Manual => return None,
            SortMode::PctDesc | SortMode::PctAsc => quote.pct_change(),
            SortMode::PriceDesc | SortMode::PriceAsc => quote.price,
        };
        val.is_finite().then_some(val)
    }

    pub fn contains_symbol(&self, symbol: &str) -> bool {
        self.watchlist.iter().any(|i| i.symbol == symbol)
    }

    pub fn add_watchlist_item(&mut self, item: WatchlistItem) -> bool {
        if self.contains_symbol(&item.symbol) {
            return false;
        }
        self.watchlist.push(item);
        true
    }

    pub fn remove_watchlist_item(&mut self, symbol: &str) -> bool {
        let before = self.watchlist.len();
        self.watchlist.retain(|i| i.symbol != symbol);
        if self.selected_symbol.as_deref() == Some(symbol) {
            self.selected_symbol = None;
        }
        before != self.watchlist.len()
    }

    pub fn move_watchlist_item(&mut self, from_symbol: &str, to_symbol: &str) -> bool {
        if from_symbol == to_symbol {
            return false;
        }
        let Some(from_idx) = self.watchlist.iter().position(|i| i.symbol == from_symbol) else {
            return false;
        };
        let Some(to_idx) = self.watchlist.iter().position(|i| i.symbol == to_symbol) else {
            return false;
        };
        let item = self.watchlist.remove(from_idx);
        self.watchlist.insert(to_idx, item);
        true
    }

    pub fn materialize_sorted_watchlist(&mut self) -> bool {
        let sorted_symbols: Vec<String> = self
            .ordered_watchlist()
            .into_iter()
            .map(|i| i.symbol.clone())
            .collect();
        let changed = self
            .watchlist
            .iter()
            .map(|i| i.symbol.as_str())
            .ne(sorted_symbols.iter().map(String::as_str));
        if !changed {
            return false;
        }
        let mut by_symbol: HashMap<String, WatchlistItem> = self
            .watchlist
            .drain(..)
            .map(|item| (item.symbol.clone(), item))
            .collect();
        for sym in sorted_symbols {
            if let Some(item) = by_symbol.remove(&sym) {
                self.watchlist.push(item);
            }
        }
        true
    }

    pub fn apply_quotes(&mut self, quotes: Vec<Quote>) -> Vec<(String, FlashDirection)> {
        let mut flashed = Vec::new();
        for quote in quotes {
            // Keep watchlist names updated from live feed when available.
            if let Some(item) = self.watchlist.iter_mut().find(|w| w.symbol == quote.symbol)
                && !quote.name.is_empty()
            {
                item.name = quote.name.clone();
            }

            if let Some(prev) = self.quotes.get(&quote.symbol)
                && (quote.price - prev.price).abs() > f64::EPSILON
            {
                let dir = if quote.price >= prev.price {
                    FlashDirection::Up
                } else {
                    FlashDirection::Down
                };
                flashed.push((quote.symbol.clone(), dir));
            }

            let spark = self.sparklines.entry(quote.symbol.clone()).or_default();
            if spark.last().copied().map(|v| (v - quote.price).abs() > f64::EPSILON).unwrap_or(true) {
                spark.push(quote.price);
                if spark.len() > MAX_SPARKLINE_POINTS {
                    let drain = spark.len() - MAX_SPARKLINE_POINTS;
                    spark.drain(0..drain);
                }
            }

            self.quotes.insert(quote.symbol.clone(), quote);
        }
        flashed
    }

    pub fn seed_sparkline_from_minute(&mut self, symbol: &str, points: &[crate::model::MinutePoint]) {
        if points.len() < 2 {
            return;
        }
        let step = (points.len() / MAX_SPARKLINE_POINTS).max(1);
        let mut sampled: Vec<f64> = points
            .iter()
            .step_by(step)
            .map(|p| p.price)
            .collect();
        if let Some(last) = points.last()
            && sampled.last().copied() != Some(last.price)
        {
            sampled.push(last.price);
        }
        if sampled.len() > MAX_SPARKLINE_POINTS {
            let start = sampled.len() - MAX_SPARKLINE_POINTS;
            sampled = sampled[start..].to_vec();
        }
        self.sparklines.insert(symbol.to_string(), sampled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Market, TradingState};

    fn make_item(symbol: &str, name: &str) -> WatchlistItem {
        WatchlistItem {
            symbol: symbol.to_string(),
            name: name.to_string(),
            market: Market::A,
        }
    }

    fn make_quote(symbol: &str, price: f64, prev_close: f64) -> Quote {
        Quote {
            symbol: symbol.to_string(),
            name: symbol.to_string(),
            market: Market::A,
            price,
            prev_close,
            open: prev_close,
            high: price.max(prev_close),
            low: price.min(prev_close),
            volume: 100.0,
            amount: 1000.0,
            turnover_pct: None,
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

    fn ordered_symbols(core: &CoreState) -> Vec<&str> {
        core.ordered_watchlist()
            .into_iter()
            .map(|i| i.symbol.as_str())
            .collect()
    }

    #[test]
    fn ordered_watchlist_supports_all_sort_modes_with_unquoted_last() {
        let watchlist = vec![
            make_item("sh600519", "贵州茅台"), // price 1500, +2.0%
            make_item("sz000001", "平安银行"), // unquoted
            make_item("sz300750", "宁德时代"), // price 200, +5.0%
            make_item("sh600036", "招商银行"), // price 40, -3.0%
        ];
        let mut core = CoreState::new(watchlist, AppSettings::default());
        core.quotes.insert("sh600519".into(), make_quote("sh600519", 1500.0, 1500.0 / 1.02));
        core.quotes.insert("sz300750".into(), make_quote("sz300750", 200.0, 200.0 / 1.05));
        core.quotes.insert("sh600036".into(), make_quote("sh600036", 40.0, 40.0 / 0.97));

        assert_eq!(
            ordered_symbols(&core),
            vec!["sh600519", "sz000001", "sz300750", "sh600036"]
        );

        core.settings.sort_mode = SortMode::PctDesc;
        assert_eq!(
            ordered_symbols(&core),
            vec!["sz300750", "sh600519", "sh600036", "sz000001"]
        );

        core.settings.sort_mode = SortMode::PctAsc;
        assert_eq!(
            ordered_symbols(&core),
            vec!["sh600036", "sh600519", "sz300750", "sz000001"]
        );

        core.settings.sort_mode = SortMode::PriceDesc;
        assert_eq!(
            ordered_symbols(&core),
            vec!["sh600519", "sz300750", "sh600036", "sz000001"]
        );

        core.settings.sort_mode = SortMode::PriceAsc;
        assert_eq!(
            ordered_symbols(&core),
            vec!["sh600036", "sz300750", "sh600519", "sz000001"]
        );
    }

    #[test]
    fn move_watchlist_item_and_materialize_work_cleanly() {
        let watchlist = vec![
            make_item("a", "A"),
            make_item("b", "B"),
            make_item("c", "C"),
            make_item("d", "D"),
        ];
        let mut core = CoreState::new(watchlist, AppSettings::default());
        core.quotes.insert("a".into(), make_quote("a", 10.0, 10.0));
        core.quotes.insert("b".into(), make_quote("b", 30.0, 10.0));
        core.quotes.insert("c".into(), make_quote("c", 20.0, 10.0));
        core.quotes.insert("d".into(), make_quote("d", 5.0, 10.0));

        assert!(!core.move_watchlist_item("b", "b"));
        assert!(!core.move_watchlist_item("missing", "b"));
        assert!(!core.move_watchlist_item("a", "missing"));

        assert!(core.move_watchlist_item("a", "c"));
        assert_eq!(ordered_symbols(&core), vec!["b", "c", "a", "d"]);

        assert!(core.move_watchlist_item("d", "b"));
        assert_eq!(ordered_symbols(&core), vec!["d", "b", "c", "a"]);

        core.settings.sort_mode = SortMode::PriceDesc;
        assert!(core.materialize_sorted_watchlist());
        core.settings.sort_mode = SortMode::Manual;
        assert_eq!(ordered_symbols(&core), vec!["b", "c", "a", "d"]);
        assert!(!core.materialize_sorted_watchlist());
    }

    #[test]
    fn sort_mode_toggle_cycles() {
        assert_eq!(SortMode::Manual.toggle_pct(), SortMode::PctDesc);
        assert_eq!(SortMode::PctDesc.toggle_pct(), SortMode::PctAsc);
        assert_eq!(SortMode::PctAsc.toggle_pct(), SortMode::Manual);
        assert_eq!(SortMode::PriceDesc.toggle_pct(), SortMode::PctDesc);

        assert_eq!(SortMode::Manual.toggle_price(), SortMode::PriceDesc);
        assert_eq!(SortMode::PriceDesc.toggle_price(), SortMode::PriceAsc);
        assert_eq!(SortMode::PriceAsc.toggle_price(), SortMode::Manual);
        assert_eq!(SortMode::PctDesc.toggle_price(), SortMode::PriceDesc);
    }
}
