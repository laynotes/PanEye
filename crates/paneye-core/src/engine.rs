use std::{collections::HashMap, sync::Arc};

use chrono::{DateTime, Utc};

use crate::{
    calendar::TradingCalendar,
    model::{Quote, Source},
    provider::{ProviderError, QuoteProvider},
};

const FAILOVER_THRESHOLD: u32 = 3;
const MAX_BACKOFF_SECS: u64 = 60;
const SUSPECT_DIFF_THRESHOLD: f64 = 0.005;

#[derive(Debug, Clone, Default)]
pub struct SourceHealth {
    pub consecutive_failures: u32,
    pub backoff_secs: u64,
    pub last_error: Option<String>,
}

impl SourceHealth {
    fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.backoff_secs = 0;
        self.last_error = None;
    }

    fn record_failure(&mut self, err: &str) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        let shift = (self.consecutive_failures.saturating_sub(1)).min(6);
        self.backoff_secs = (1_u64 << shift).min(MAX_BACKOFF_SECS);
        self.last_error = Some(err.to_string());
    }
}

/// Returns `true` when `primary_price` and `reference_price` diverge by more than 0.5%.
pub fn cross_check_diff_pct(primary_price: f64, reference_price: f64) -> bool {
    if primary_price <= 0.0 || reference_price <= 0.0 {
        return false;
    }
    ((primary_price - reference_price).abs() / reference_price) > SUSPECT_DIFF_THRESHOLD
}

pub struct QuoteEngine {
    providers: HashMap<Source, Arc<dyn QuoteProvider>>,
    primary: Source,
    backup: Source,
    active_source: Source,
    cross_check: Option<Arc<dyn QuoteProvider>>,
    calendar: TradingCalendar,
    health: HashMap<Source, SourceHealth>,
}

impl QuoteEngine {
    pub fn new(
        providers: HashMap<Source, Arc<dyn QuoteProvider>>,
        primary: Source,
        backup: Source,
    ) -> Self {
        Self {
            providers,
            primary,
            backup,
            active_source: primary,
            cross_check: None,
            calendar: TradingCalendar::new(),
            health: HashMap::new(),
        }
    }

    pub fn with_cross_check(mut self, provider: Option<Arc<dyn QuoteProvider>>) -> Self {
        self.cross_check = provider;
        self
    }

    pub fn active_source(&self) -> Source {
        self.active_source
    }

    pub fn calendar(&self) -> &TradingCalendar {
        &self.calendar
    }

    pub fn health(&self, source: Source) -> SourceHealth {
        self.health.get(&source).cloned().unwrap_or_default()
    }

    pub fn current_backoff_secs(&self) -> u64 {
        self.health(self.active_source).backoff_secs
    }

    pub fn set_sources(&mut self, primary: Source, backup: Source) {
        self.primary = primary;
        self.backup = backup;
        self.active_source = primary;
    }

    fn alternate_source(&self, current: Source) -> Option<Source> {
        let candidate = if current == self.primary {
            self.backup
        } else {
            self.primary
        };
        if candidate != current && self.providers.contains_key(&candidate) {
            Some(candidate)
        } else {
            None
        }
    }

    pub async fn fetch_batch(
        &mut self,
        symbols: &[String],
        now_utc: DateTime<Utc>,
    ) -> Result<Vec<Quote>, ProviderError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }

        let current = self.active_source;
        let provider = self
            .providers
            .get(&current)
            .cloned()
            .ok_or_else(|| ProviderError::Unsupported(format!("missing provider {:?}", current)))?;

        let mut quotes = match provider.fetch_quotes(symbols).await {
            Ok(q) if !q.is_empty() => {
                self.health.entry(current).or_default().record_success();
                q
            }
            Ok(_) => {
                let err = ProviderError::EmptyResponse;
                self.handle_failure(current, &err.to_string());
                return self.try_failover_or_err(current, symbols, now_utc, err).await;
            }
            Err(err) => {
                let msg = err.to_string();
                self.handle_failure(current, &msg);
                return self.try_failover_or_err(current, symbols, now_utc, err).await;
            }
        };

        self.finalize_quotes(&mut quotes, symbols, now_utc).await;
        Ok(quotes)
    }

    fn handle_failure(&mut self, source: Source, err_msg: &str) {
        let failures = {
            let entry = self.health.entry(source).or_default();
            entry.record_failure(err_msg);
            entry.consecutive_failures
        };
        if failures >= FAILOVER_THRESHOLD {
            if let Some(next) = self.alternate_source(source) {
                tracing::warn!(
                    from = ?source,
                    to = ?next,
                    failures,
                    "switching active quote source after consecutive failures"
                );
                self.active_source = next;
            }
        }
    }

    async fn try_failover_or_err(
        &mut self,
        failed_source: Source,
        symbols: &[String],
        now_utc: DateTime<Utc>,
        original_err: ProviderError,
    ) -> Result<Vec<Quote>, ProviderError> {
        if self.active_source == failed_source {
            return Err(original_err);
        }

        let next = self.active_source;
        let Some(provider) = self.providers.get(&next).cloned() else {
            return Err(original_err);
        };

        match provider.fetch_quotes(symbols).await {
            Ok(mut q) if !q.is_empty() => {
                self.health.entry(next).or_default().record_success();
                self.finalize_quotes(&mut q, symbols, now_utc).await;
                Ok(q)
            }
            Ok(_) => {
                self.health
                    .entry(next)
                    .or_default()
                    .record_failure("empty response");
                Err(original_err)
            }
            Err(err) => {
                self.health
                    .entry(next)
                    .or_default()
                    .record_failure(&err.to_string());
                Err(original_err)
            }
        }
    }

    async fn finalize_quotes(
        &self,
        quotes: &mut [Quote],
        symbols: &[String],
        now_utc: DateTime<Utc>,
    ) {
        for q in quotes.iter_mut() {
            q.state = self.calendar.market_state(q.market, now_utc);
        }

        if let Some(cross) = &self.cross_check {
            if cross.source() != self.active_source {
                if let Ok(ref_quotes) = cross.fetch_quotes(symbols).await {
                    let ref_map: HashMap<String, f64> = ref_quotes
                        .into_iter()
                        .map(|q| (q.symbol, q.price))
                        .collect();
                    for q in quotes.iter_mut() {
                        if let Some(&ref_price) = ref_map.get(&q.symbol) {
                            if cross_check_diff_pct(q.price, ref_price) {
                                q.suspect = true;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::model::{Market, TradingState};

    struct MockProvider {
        source: Source,
        fail_times: AtomicUsize,
        price: f64,
    }

    #[async_trait]
    impl QuoteProvider for MockProvider {
        fn source(&self) -> Source {
            self.source
        }

        async fn fetch_quotes(&self, symbols: &[String]) -> Result<Vec<Quote>, ProviderError> {
            let left = self.fail_times.load(Ordering::SeqCst);
            if left > 0 {
                self.fail_times.fetch_sub(1, Ordering::SeqCst);
                return Err(ProviderError::Network("simulated outage".into()));
            }
            Ok(symbols
                .iter()
                .map(|sym| Quote {
                    symbol: sym.clone(),
                    name: "Mock".into(),
                    market: Market::A,
                    price: self.price,
                    prev_close: 100.0,
                    open: 100.0,
                    high: self.price,
                    low: 99.0,
                    volume: 1000.0,
                    amount: 100000.0,
                    turnover_pct: None,
                    bid: [None; 5],
                    ask: [None; 5],
                    ts: 0,
                    source: self.source,
                    delayed: false,
                    suspect: false,
                    state: TradingState::Trading,
                })
                .collect())
        }
    }

    #[tokio::test]
    async fn fails_over_after_three_consecutive_failures_and_backs_off() {
        let primary = Arc::new(MockProvider {
            source: Source::Tencent,
            fail_times: AtomicUsize::new(10),
            price: 100.0,
        });
        let backup = Arc::new(MockProvider {
            source: Source::Sina,
            fail_times: AtomicUsize::new(0),
            price: 101.0,
        });

        let mut providers: HashMap<Source, Arc<dyn QuoteProvider>> = HashMap::new();
        providers.insert(Source::Tencent, primary);
        providers.insert(Source::Sina, backup);

        let mut engine = QuoteEngine::new(providers, Source::Tencent, Source::Sina);
        let syms = vec!["sh600519".to_string()];
        let now = Utc::now();

        // Failure 1 -> backoff 1s
        assert!(engine.fetch_batch(&syms, now).await.is_err());
        assert_eq!(engine.health(Source::Tencent).backoff_secs, 1);
        assert_eq!(engine.active_source(), Source::Tencent);

        // Failure 2 -> backoff 2s
        assert!(engine.fetch_batch(&syms, now).await.is_err());
        assert_eq!(engine.health(Source::Tencent).backoff_secs, 2);
        assert_eq!(engine.active_source(), Source::Tencent);

        // Failure 3 -> switches to Sina and immediately serves backup quote
        let quotes = engine.fetch_batch(&syms, now).await.expect("failover succeeds");
        assert_eq!(engine.active_source(), Source::Sina);
        assert_eq!(quotes[0].source, Source::Sina);
        assert_eq!(quotes[0].price, 101.0);
    }

    #[tokio::test]
    async fn cross_check_marks_suspect_over_threshold() {
        let primary = Arc::new(MockProvider {
            source: Source::Tencent,
            fail_times: AtomicUsize::new(0),
            price: 101.0,
        });
        let cross = Arc::new(MockProvider {
            source: Source::Sina,
            fail_times: AtomicUsize::new(0),
            price: 100.0,
        });

        let mut providers: HashMap<Source, Arc<dyn QuoteProvider>> = HashMap::new();
        providers.insert(Source::Tencent, primary);

        let mut engine =
            QuoteEngine::new(providers, Source::Tencent, Source::Sina).with_cross_check(Some(cross));
        let syms = vec!["sh600519".to_string()];

        let quotes = engine.fetch_batch(&syms, Utc::now()).await.unwrap();
        assert!(quotes[0].suspect);
        assert!(!cross_check_diff_pct(100.2, 100.0));
        assert!(cross_check_diff_pct(100.6, 100.0));
    }
}
