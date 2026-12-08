use async_trait::async_trait;
use thiserror::Error;

use crate::model::{Candle, KlinePeriod, MinutePoint, Quote, SearchResult, Source};

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("network request failed: {0}")]
    Network(String),
    #[error("failed to parse provider response: {0}")]
    Parse(String),
    #[error("unsupported operation or symbol: {0}")]
    Unsupported(String),
    #[error("empty response from provider")]
    EmptyResponse,
}

#[async_trait]
pub trait QuoteProvider: Send + Sync {
    fn source(&self) -> Source;

    async fn fetch_quotes(&self, symbols: &[String]) -> Result<Vec<Quote>, ProviderError>;
}

#[async_trait]
pub trait ChartProvider: Send + Sync {
    fn source(&self) -> Source;

    async fn fetch_minute(&self, symbol: &str) -> Result<(f64, Vec<MinutePoint>), ProviderError>;

    async fn fetch_kline(
        &self,
        symbol: &str,
        period: KlinePeriod,
        count: usize,
    ) -> Result<Vec<Candle>, ProviderError>;
}

#[async_trait]
pub trait SearchProvider: Send + Sync {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, ProviderError>;
}
