use std::time::Duration;

use paneye_core::ProviderError;
use reqwest::Client;

pub fn build_http_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .expect("reqwest client builds")
}

pub fn map_reqwest_err(err: reqwest::Error) -> ProviderError {
    ProviderError::Network(err.to_string())
}
