use async_trait::async_trait;
use paneye_core::{
    Candle, ChartProvider, KlinePeriod, Market, MinutePoint, ProviderError, Quote, QuoteProvider,
    SearchProvider, SearchResult, Source, TickTrade, TradeSide, TradingState, infer_market,
    normalize_symbol, to_eastmoney_secid,
};
use reqwest::Client;
use serde_json::Value;

use crate::http::map_reqwest_err;

const QUOTE_HOSTS: &[&str] = &[
    "https://82.push2.eastmoney.com",
    "https://push2.eastmoney.com",
];

pub struct EastmoneyProvider {
    client: Client,
}

impl EastmoneyProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    async fn get_text_with_hosts(&self, hosts: &[&str], path: &str, query: &[(&str, &str)]) -> Result<String, ProviderError> {
        let mut last_err = ProviderError::EmptyResponse;
        for host in hosts {
            let url = format!("{host}{path}");
            match self
                .client
                .get(&url)
                .header("Referer", "https://quote.eastmoney.com/")
                .query(query)
                .send()
                .await
            {
                Ok(resp) => match resp.error_for_status() {
                    Ok(ok) => match ok.text().await {
                        Ok(text) if !text.trim().is_empty() => return Ok(text),
                        Ok(_) => last_err = ProviderError::EmptyResponse,
                        Err(e) => last_err = map_reqwest_err(e),
                    },
                    Err(e) => last_err = map_reqwest_err(e),
                },
                Err(e) => last_err = map_reqwest_err(e),
            }
        }
        Err(last_err)
    }

    pub async fn fetch_trades(
        &self,
        symbol: &str,
        count: usize,
    ) -> Result<Vec<TickTrade>, ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let secid = to_eastmoney_secid(&canonical)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let pos = format!("-{}", count.max(1));

        let body = self
            .get_text_with_hosts(
                QUOTE_HOSTS,
                "/api/qt/stock/details/get",
                &[
                    ("secid", secid.as_str()),
                    ("pos", pos.as_str()),
                    ("fields1", "f1,f2,f3,f4"),
                    ("fields2", "f51,f52,f53,f54,f55"),
                ],
            )
            .await?;

        parse_eastmoney_details_json(&body, count)
    }
}

#[async_trait]
impl QuoteProvider for EastmoneyProvider {
    fn source(&self) -> Source {
        Source::Eastmoney
    }

    async fn fetch_quotes(&self, symbols: &[String]) -> Result<Vec<Quote>, ProviderError> {
        let secids: Vec<String> = symbols
            .iter()
            .filter_map(|s| to_eastmoney_secid(s))
            .collect();
        if secids.is_empty() {
            return Err(ProviderError::Unsupported("no Eastmoney secids".into()));
        }

        let secids_param = secids.join(",");
        let body = self
            .get_text_with_hosts(
                QUOTE_HOSTS,
                "/api/qt/ulist.np/get",
                &[
                    ("secids", secids_param.as_str()),
                    ("fltt", "2"),
                    ("fields", "f2,f3,f4,f5,f6,f9,f12,f13,f14,f15,f16,f17,f18,f124,f152"),
                ],
            )
            .await?;

        let quotes = parse_eastmoney_batch_json(&body)?;
        if quotes.is_empty() {
            return Err(ProviderError::EmptyResponse);
        }
        Ok(quotes)
    }
}

#[async_trait]
impl ChartProvider for EastmoneyProvider {
    fn source(&self) -> Source {
        Source::Eastmoney
    }

    async fn fetch_minute(&self, symbol: &str) -> Result<(f64, Vec<MinutePoint>), ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let secid = to_eastmoney_secid(&canonical)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;

        let body = self
            .get_text_with_hosts(
                &["https://push2his.eastmoney.com"],
                "/api/qt/stock/trends2/get",
                &[
                    ("secid", secid.as_str()),
                    ("fields1", "f1,f2,f3,f4,f5,f6,f7,f8"),
                    ("fields2", "f51,f52,f53,f54,f55,f56,f57,f58"),
                    ("iscr", "0"),
                    ("ndays", "1"),
                ],
            )
            .await?;

        parse_eastmoney_trends_json(&body)
    }

    async fn fetch_kline(
        &self,
        symbol: &str,
        period: KlinePeriod,
        count: usize,
    ) -> Result<Vec<Candle>, ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let secid = to_eastmoney_secid(&canonical)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;

        let klt = match period {
            KlinePeriod::Min5 => "5",
            KlinePeriod::Day => "101",
            KlinePeriod::Week => "102",
            KlinePeriod::Month => "103",
            KlinePeriod::Minute => return Err(ProviderError::Unsupported("Minute".into())),
        };
        let lmt = count.to_string();

        let body = self
            .get_text_with_hosts(
                &["https://push2his.eastmoney.com"],
                "/api/qt/stock/kline/get",
                &[
                    ("secid", secid.as_str()),
                    ("klt", klt),
                    ("fqt", "1"),
                    ("end", "20500101"),
                    ("lmt", lmt.as_str()),
                    ("fields1", "f1,f2,f3,f4,f5,f6"),
                    ("fields2", "f51,f52,f53,f54,f55,f56,f57,f58,f59,f60,f61"),
                ],
            )
            .await?;

        parse_eastmoney_kline_json(&body)
    }
}

#[async_trait]
impl SearchProvider for EastmoneyProvider {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, ProviderError> {
        let body = self
            .client
            .get("https://searchapi.eastmoney.com/api/suggest/get")
            .query(&[("input", query), ("type", "14")])
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .text()
            .await
            .map_err(map_reqwest_err)?;

        parse_eastmoney_search_json(&body)
    }
}

fn secid_to_symbol(mkt_num: i64, code: &str) -> Option<String> {
    match mkt_num {
        1 => normalize_symbol(&format!("sh{code}")),
        0 => {
            if code.starts_with(['4', '8', '9']) {
                normalize_symbol(&format!("bj{code}"))
            } else {
                normalize_symbol(&format!("sz{code}"))
            }
        }
        116 | 100 => normalize_symbol(&format!("hk{code}")),
        _ => None,
    }
}

fn scale_if_needed(val: Option<&Value>, decimals: Option<i64>) -> f64 {
    let Some(v) = val else {
        return 0.0;
    };
    if let Some(f) = v.as_f64() {
        // When `fltt=2` is honored, Eastmoney returns direct floating point numbers.
        // If integer scaling is returned (f152/f59 set and value looks unscaled integer), scale down.
        if v.is_i64()
            && let Some(dec) = decimals
            && (1..=4).contains(&dec)
        {
            return f / 10_f64.powi(dec as i32);
        }
        return f;
    }
    0.0
}

pub fn parse_eastmoney_batch_json(body: &str) -> Result<Vec<Quote>, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let diff = root
        .get("data")
        .and_then(|d| d.get("diff"))
        .and_then(|d| d.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let mut out = Vec::with_capacity(diff.len());
    for item in diff {
        let code = item.get("f12").and_then(|v| v.as_str()).unwrap_or("");
        let mkt = item.get("f13").and_then(|v| v.as_i64()).unwrap_or(-1);
        let Some(symbol) = secid_to_symbol(mkt, code) else {
            continue;
        };
        let decimals = item.get("f152").and_then(|v| v.as_i64());
        let price = scale_if_needed(item.get("f2"), decimals);
        let prev_close = scale_if_needed(item.get("f18"), decimals);
        if price <= 0.0 && prev_close <= 0.0 {
            continue;
        }
        let market = infer_market(&symbol);
        let name = item
            .get("f14")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let volume = item.get("f5").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let amount = item.get("f6").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let high = scale_if_needed(item.get("f15"), decimals);
        let low = scale_if_needed(item.get("f16"), decimals);
        let open = scale_if_needed(item.get("f17"), decimals);
        let ts = item.get("f124").and_then(|v| v.as_i64()).unwrap_or(0);
        let pe_ratio = item
            .get("f9")
            .and_then(|v| v.as_f64())
            .filter(|&v| v > 0.0 && market != Market::Index);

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
            pe_ratio,
            bid: [None; 5],
            ask: [None; 5],
            ts,
            source: Source::Eastmoney,
            delayed: false,
            suspect: false,
            state: TradingState::Trading,
        });
    }
    Ok(out)
}

pub fn parse_eastmoney_single_json(body: &str) -> Result<Quote, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let data = root.get("data").ok_or(ProviderError::EmptyResponse)?;
    let code = data
        .get("f57")
        .and_then(|v| v.as_str())
        .ok_or(ProviderError::EmptyResponse)?;
    let decimals = data.get("f59").and_then(|v| v.as_i64()).unwrap_or(2);
    let scale = 10_f64.powi(decimals as i32);

    // Heuristic: single stock/get returns integer fields scaled by 10^f59.
    let read_scaled = |k: &str| -> f64 {
        data.get(k)
            .and_then(|v| v.as_f64())
            .map(|v| if data.get(k).is_some_and(|raw| raw.is_i64()) { v / scale } else { v })
            .unwrap_or(0.0)
    };

    let symbol = normalize_symbol(code).ok_or_else(|| ProviderError::Parse(code.to_string()))?;
    let market = infer_market(&symbol);
    let name = data
        .get("f58")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let price = read_scaled("f43");
    let high = read_scaled("f44");
    let low = read_scaled("f45");
    let open = read_scaled("f46");
    let prev_close = read_scaled("f60");
    let volume = data.get("f47").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let amount = data.get("f48").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let ts = data.get("f86").and_then(|v| v.as_i64()).unwrap_or(0);
    let turnover_pct = data
        .get("f168")
        .and_then(|v| v.as_f64())
        .map(|v| v / 100.0)
        .filter(|&v| v > 0.0);

    Ok(Quote {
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
        turnover_pct,
        pe_ratio: None,
        bid: [None; 5],
        ask: [None; 5],
        ts,
        source: Source::Eastmoney,
        delayed: false,
        suspect: false,
        state: TradingState::Trading,
    })
}

pub fn parse_eastmoney_trends_json(body: &str) -> Result<(f64, Vec<MinutePoint>), ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let data = root.get("data").ok_or(ProviderError::EmptyResponse)?;
    let prev_close = data.get("preClose").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let trends = data
        .get("trends")
        .and_then(|v| v.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let mut points = Vec::with_capacity(trends.len());
    for row in trends {
        let Some(s) = row.as_str() else {
            continue;
        };
        let cols: Vec<&str> = s.split(',').collect();
        if cols.len() < 8 {
            continue;
        }
        let time = cols[0]
            .split_whitespace()
            .nth(1)
            .unwrap_or(cols[0])
            .to_string();
        let price = cols[2].parse::<f64>().unwrap_or(0.0);
        let volume = cols[5].parse::<f64>().unwrap_or(0.0);
        let avg = cols[7].parse::<f64>().ok().filter(|&v| v > 0.0);
        if price > 0.0 {
            points.push(MinutePoint {
                time,
                price,
                avg_price: avg,
                volume,
            });
        }
    }

    if points.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    Ok((if prev_close > 0.0 { prev_close } else { points[0].price }, points))
}

pub fn parse_eastmoney_kline_json(body: &str) -> Result<Vec<Candle>, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let klines = root
        .get("data")
        .and_then(|d| d.get("klines"))
        .and_then(|v| v.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let mut candles = Vec::with_capacity(klines.len());
    for row in klines {
        let Some(s) = row.as_str() else {
            continue;
        };
        let cols: Vec<&str> = s.split(',').collect();
        if cols.len() < 6 {
            continue;
        }
        let time = cols[0].to_string();
        let open = cols[1].parse::<f64>().unwrap_or(0.0);
        let close = cols[2].parse::<f64>().unwrap_or(0.0);
        let high = cols[3].parse::<f64>().unwrap_or(0.0);
        let low = cols[4].parse::<f64>().unwrap_or(0.0);
        let volume = cols[5].parse::<f64>().unwrap_or(0.0);
        if open > 0.0 && close > 0.0 {
            candles.push(Candle {
                time,
                open,
                high,
                low,
                close,
                volume,
            });
        }
    }

    if candles.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    Ok(candles)
}

pub fn parse_eastmoney_search_json(body: &str) -> Result<Vec<SearchResult>, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let rows = root
        .get("QuotationCodeTable")
        .and_then(|t| t.get("Data"))
        .and_then(|d| d.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let mut out = Vec::new();
    for item in rows {
        let code = item.get("Code").and_then(|v| v.as_str()).unwrap_or("");
        let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or("");
        let mkt_num = item
            .get("MktNum")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .or_else(|| item.get("MktNum").and_then(|v| v.as_i64()))
            .unwrap_or(-1);
        let classify = item.get("Classify").and_then(|v| v.as_str()).unwrap_or("");

        if !matches!(classify, "AStock" | "HK" | "Index") {
            continue;
        }
        let Some(symbol) = secid_to_symbol(mkt_num, code) else {
            continue;
        };
        let market = if classify == "Index" {
            Market::Index
        } else {
            infer_market(&symbol)
        };
        out.push(SearchResult {
            symbol,
            name: name.to_string(),
            market,
            source: Source::Eastmoney,
        });
    }
    Ok(out)
}

pub fn parse_eastmoney_details_json(
    body: &str,
    count: usize,
) -> Result<Vec<TickTrade>, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let details = root
        .get("data")
        .and_then(|d| d.get("details"))
        .and_then(|v| v.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let mut trades = Vec::with_capacity(details.len());
    for row in details {
        let Some(s) = row.as_str() else {
            continue;
        };
        let cols: Vec<&str> = s.split(',').collect();
        if cols.len() < 5 {
            continue;
        }
        let time = cols[0].trim().to_string();
        let price = cols[1].trim().parse::<f64>().unwrap_or(0.0);
        let volume = cols[2].trim().parse::<f64>().unwrap_or(0.0);
        let side = match cols[4].trim() {
            "2" => TradeSide::Buy,
            "1" => TradeSide::Sell,
            _ => TradeSide::Neutral,
        };
        if price <= 0.0 || time.is_empty() {
            continue;
        }
        trades.push(TickTrade {
            time,
            price,
            volume,
            side,
        });
    }
    if trades.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    trades.reverse();
    trades.truncate(count.max(1));
    Ok(trades)
}
