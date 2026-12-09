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
        if self.settings.sort_mode == SortMode::PctDesc {
            items.sort_by(|a, b| {
                let pa = self
                    .quotes
                    .get(&a.symbol)
                    .map(Quote::pct_change)
                    .unwrap_or(f64::NEG_INFINITY);
                let pb = self
                    .quotes
                    .get(&b.symbol)
                    .map(Quote::pct_change)
                    .unwrap_or(f64::NEG_INFINITY);
                pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        items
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
