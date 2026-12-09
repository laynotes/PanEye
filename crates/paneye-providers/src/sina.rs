use async_trait::async_trait;
use chrono::{FixedOffset, NaiveDateTime, TimeZone};
use encoding_rs::GB18030;
use paneye_core::{
    Market, ProviderError, Quote, QuoteProvider, Source, TradingState, infer_market,
    normalize_symbol, to_sina_code,
};
use reqwest::Client;

use crate::http::map_reqwest_err;

pub struct SinaProvider {
    client: Client,
}

impl SinaProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

#[async_trait]
impl QuoteProvider for SinaProvider {
    fn source(&self) -> Source {
        Source::Sina
    }

    async fn fetch_quotes(&self, symbols: &[String]) -> Result<Vec<Quote>, ProviderError> {
        let codes: Vec<String> = symbols.iter().filter_map(|s| to_sina_code(s)).collect();
        if codes.is_empty() {
            return Err(ProviderError::Unsupported(
                "no Sina-supported symbols in batch".into(),
            ));
        }

        let url = format!("https://hq.sinajs.cn/list={}", codes.join(","));
        let bytes = self
            .client
            .get(&url)
            .header("Referer", "https://finance.sina.com.cn")
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .bytes()
            .await
            .map_err(map_reqwest_err)?;

        let (text, _, _) = GB18030.decode(&bytes);
        let quotes = parse_sina_quotes(&text);
        if quotes.is_empty() {
            return Err(ProviderError::EmptyResponse);
        }
        Ok(quotes)
    }
}

pub fn parse_sina_quotes(body: &str) -> Vec<Quote> {
    let mut out = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let raw_key = lhs
            .trim()
            .strip_prefix("var ")
            .unwrap_or(lhs.trim())
            .trim()
            .strip_prefix("hq_str_")
            .unwrap_or("");
        let Some(symbol) = normalize_symbol(raw_key) else {
            continue;
        };
        let payload = rhs.trim().trim_end_matches(';').trim_matches('"');
        if payload.is_empty() {
            continue;
        }
        let parts: Vec<&str> = payload.split(',').collect();
        let market = infer_market(&symbol);

        if raw_key.starts_with("rt_hk") || symbol.starts_with("hk") {
            if parts.len() < 19 {
                continue;
            }
            let name = if !parts[1].trim().is_empty() {
                parts[1].trim().to_string()
            } else {
                parts[0].trim().to_string()
            };
            let open = parse_f64(parts[2]);
            let prev_close = parse_f64(parts[3]);
            let high = parse_f64(parts[4]);
            let low = parse_f64(parts[5]);
            let price = parse_f64(parts[6]);
            if price <= 0.0 && prev_close <= 0.0 {
                continue;
            }
            let bid1 = parse_f64(parts[9]);
            let ask1 = parse_f64(parts[10]);
            let raw_amount = parse_f64(parts[11]);
            let amount = if market == Market::Index {
                raw_amount * 1_000.0
            } else {
                raw_amount
            };
            let volume = parse_f64(parts[12]);
            let ts = parse_sina_datetime(parts[17], parts[18]);

            let mut bid = [None; 5];
            if bid1 > 0.0 {
                bid[0] = Some((bid1, 0.0));
            }
            let mut ask = [None; 5];
            if ask1 > 0.0 {
                ask[0] = Some((ask1, 0.0));
            }

            out.push(Quote {
                symbol,
                name,
                market,
                price: if price > 0.0 { price } else { prev_close },
                prev_close,
                open,
                high,
                low,
                volume,
                amount,
                turnover_pct: None,
                pe_ratio: None,
                bid,
                ask,
                ts,
                source: Source::Sina,
                delayed: false,
                suspect: false,
                state: TradingState::Trading,
            });
        } else {
            if parts.len() < 32 {
                continue;
            }
            let name = parts[0].trim().to_string();
            let open = parse_f64(parts[1]);
            let prev_close = parse_f64(parts[2]);
            let price = parse_f64(parts[3]);
            let high = parse_f64(parts[4]);
            let low = parse_f64(parts[5]);
            if price <= 0.0 && prev_close <= 0.0 {
                continue;
            }
            // Sina A-share volume is in shares; convert to lots (手 = shares / 100)
            let volume = parse_f64(parts[8]) / 100.0;
            let amount = parse_f64(parts[9]);

            let mut bid = [None; 5];
            for (i, slot) in bid.iter_mut().enumerate() {
                let v = parse_f64(parts[10 + i * 2]) / 100.0;
                let p = parse_f64(parts[11 + i * 2]);
                if p > 0.0 {
                    *slot = Some((p, v));
                }
            }
            let mut ask = [None; 5];
            for (i, slot) in ask.iter_mut().enumerate() {
                let v = parse_f64(parts[20 + i * 2]) / 100.0;
                let p = parse_f64(parts[21 + i * 2]);
                if p > 0.0 {
                    *slot = Some((p, v));
                }
            }

            let ts = parse_sina_datetime(parts[30], parts[31]);

            out.push(Quote {
                symbol,
                name,
                market,
                price: if price > 0.0 { price } else { prev_close },
                prev_close,
                open,
                high,
                low,
                volume,
                amount,
                turnover_pct: None,
                pe_ratio: None,
                bid,
                ask,
                ts,
                source: Source::Sina,
                delayed: false,
                suspect: false,
                state: TradingState::Trading,
            });
        }
    }
    out
}

fn parse_f64(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

fn parse_sina_datetime(date_str: &str, time_str: &str) -> i64 {
    let combined = format!("{} {}", date_str.trim(), time_str.trim());
    let tz = FixedOffset::east_opt(8 * 3600).expect("valid +08:00");
    let naive = NaiveDateTime::parse_from_str(&combined, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(&combined, "%Y/%m/%d %H:%M:%S"));
    match naive {
        Ok(dt) => tz
            .from_local_datetime(&dt)
            .single()
            .map(|d| d.timestamp())
            .unwrap_or(0),
        Err(_) => 0,
    }
}
