pub mod eastmoney;
pub mod http;
pub mod sina;
pub mod tencent;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use paneye_core::{
    AppSettings, ChartProvider, ProviderError, QuoteEngine, QuoteProvider, SearchProvider,
    SearchResult, Source, TickTrade,
};

pub use eastmoney::EastmoneyProvider;
pub use sina::SinaProvider;
pub use tencent::TencentProvider;

pub struct ProviderSuite {
    pub tencent: Arc<TencentProvider>,
    pub eastmoney: Arc<EastmoneyProvider>,
    pub sina: Arc<SinaProvider>,
}

impl Default for ProviderSuite {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderSuite {
    pub fn new() -> Self {
        let client = http::build_http_client();
        Self {
            tencent: Arc::new(TencentProvider::new(client.clone())),
            eastmoney: Arc::new(EastmoneyProvider::new(client.clone())),
            sina: Arc::new(SinaProvider::new(client)),
        }
    }

    pub fn quote_provider(&self, source: Source) -> Arc<dyn QuoteProvider> {
        match source {
            Source::Tencent => self.tencent.clone(),
            Source::Eastmoney => self.eastmoney.clone(),
            Source::Sina => self.sina.clone(),
        }
    }

    pub fn chart_provider(&self, source: Source) -> Arc<dyn ChartProvider> {
        match source {
            Source::Tencent => self.tencent.clone(),
            Source::Eastmoney => self.eastmoney.clone(),
            // Sina has no chart endpoints used in PanEye; fallback to Tencent charts.
            Source::Sina => self.tencent.clone(),
        }
    }

    pub fn build_quote_engine(&self, settings: &AppSettings) -> QuoteEngine {
        let mut map: HashMap<Source, Arc<dyn QuoteProvider>> = HashMap::new();
        map.insert(Source::Tencent, self.tencent.clone());
        map.insert(Source::Eastmoney, self.eastmoney.clone());
        map.insert(Source::Sina, self.sina.clone());

        QuoteEngine::new(map, settings.primary_source, settings.backup_source)
    }

    /// Searches Eastmoney suggest API first and falls back to Tencent Smartbox.
    pub async fn search(&self, query: &str) -> Result<Vec<SearchResult>, ProviderError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let mut results = match self.eastmoney.search(trimmed).await {
            Ok(list) if !list.is_empty() => list,
            _ => self.tencent.search(trimmed).await?,
        };

        let mut seen = HashSet::new();
        results.retain(|item| seen.insert(item.symbol.clone()));
        Ok(results)
    }

    /// Fetches latest tick-by-tick trades via Eastmoney details API, falling back to Tencent.
    pub async fn fetch_trades(
        &self,
        symbol: &str,
        count: usize,
    ) -> Result<Vec<TickTrade>, ProviderError> {
        match self.eastmoney.fetch_trades(symbol, count).await {
            Ok(list) if !list.is_empty() => Ok(list),
            _ => self.tencent.fetch_trades(symbol, count).await,
        }
    }
}
