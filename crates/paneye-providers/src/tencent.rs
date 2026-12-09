use async_trait::async_trait;
use chrono::{FixedOffset, NaiveDateTime, TimeZone};
use encoding_rs::GBK;
use paneye_core::{
    Candle, ChartProvider, KlinePeriod, Market, MinutePoint, ProviderError, Quote, QuoteProvider,
    SearchProvider, SearchResult, Source, TickTrade, TradeSide, TradingState, infer_market,
    normalize_symbol, to_tencent_quote_code,
};
use reqwest::Client;
use serde_json::Value;

use crate::http::map_reqwest_err;

pub struct TencentProvider {
    client: Client,
}

impl TencentProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    pub async fn fetch_trades(
        &self,
        symbol: &str,
        count: usize,
    ) -> Result<Vec<TickTrade>, ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let bytes = self
            .client
            .get("https://stock.gtimg.cn/data/index.php")
            .query(&[
                ("appn", "detail"),
                ("action", "data"),
                ("c", canonical.as_str()),
                ("p", "0"),
            ])
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .bytes()
            .await
            .map_err(map_reqwest_err)?;
        let (text, _, _) = GBK.decode(&bytes);
        parse_tencent_detail_trades(&text, count)
    }
}

#[async_trait]
impl QuoteProvider for TencentProvider {
    fn source(&self) -> Source {
        Source::Tencent
    }

    async fn fetch_quotes(&self, symbols: &[String]) -> Result<Vec<Quote>, ProviderError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let codes: Vec<String> = symbols
            .iter()
            .map(|s| to_tencent_quote_code(s))
            .collect();
        let url = format!("https://qt.gtimg.cn/q={}", codes.join(","));

        let bytes = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .bytes()
            .await
            .map_err(map_reqwest_err)?;

        let (text, _, _) = GBK.decode(&bytes);
        let quotes = parse_tencent_quotes(&text);
        if quotes.is_empty() {
            return Err(ProviderError::EmptyResponse);
        }
        Ok(quotes)
    }
}

#[async_trait]
impl ChartProvider for TencentProvider {
    fn source(&self) -> Source {
        Source::Tencent
    }

    async fn fetch_minute(&self, symbol: &str) -> Result<(f64, Vec<MinutePoint>), ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;
        let resp = self
            .client
            .get("https://web.ifzq.gtimg.cn/appstock/app/minute/query")
            .query(&[("code", canonical.as_str())])
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .text()
            .await
            .map_err(map_reqwest_err)?;

        parse_tencent_minute_json(&resp, &canonical)
    }

    async fn fetch_kline(
        &self,
        symbol: &str,
        period: KlinePeriod,
        count: usize,
    ) -> Result<Vec<Candle>, ProviderError> {
        let canonical = normalize_symbol(symbol)
            .ok_or_else(|| ProviderError::Unsupported(symbol.to_string()))?;

        if period == KlinePeriod::Min5 {
            let param = format!("{canonical},m5,,{count}");
            let resp = self
                .client
                .get("https://ifzq.gtimg.cn/appstock/app/kline/mkline")
                .query(&[("param", param.as_str())])
                .send()
                .await
                .map_err(map_reqwest_err)?
                .error_for_status()
                .map_err(map_reqwest_err)?
                .text()
                .await
                .map_err(map_reqwest_err)?;

            if let Ok(candles) = parse_tencent_kline_json(&resp, &canonical, KlinePeriod::Min5)
                && !candles.is_empty()
            {
                return Ok(candles);
            }

            // HK stocks do not support mkline on ifzq; fall back to aggregating 1-minute intraday bars.
            let (_, minute_points) = self.fetch_minute(&canonical).await?;
            let aggregated = aggregate_minute_to_5min(&minute_points);
            if aggregated.is_empty() {
                return Err(ProviderError::EmptyResponse);
            }
            return Ok(aggregated);
        }

        let period_str = match period {
            KlinePeriod::Day => "day",
            KlinePeriod::Week => "week",
            KlinePeriod::Month => "month",
            KlinePeriod::Minute | KlinePeriod::Min5 => {
                return Err(ProviderError::Unsupported(format!("{period:?}")));
            }
        };
        let param = format!("{canonical},{period_str},,,{count},qfq");
        let resp = self
            .client
            .get("https://web.ifzq.gtimg.cn/appstock/app/fqkline/get")
            .query(&[("param", param.as_str())])
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .text()
            .await
            .map_err(map_reqwest_err)?;

        parse_tencent_kline_json(&resp, &canonical, period)
    }
}

#[async_trait]
impl SearchProvider for TencentProvider {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, ProviderError> {
        let resp = self
            .client
            .get("https://smartbox.gtimg.cn/s3/")
            .query(&[("v", "2"), ("q", query), ("t", "all")])
            .send()
            .await
            .map_err(map_reqwest_err)?
            .error_for_status()
            .map_err(map_reqwest_err)?
            .text()
            .await
            .map_err(map_reqwest_err)?;

        Ok(parse_tencent_smartbox(&resp))
    }
}

pub fn parse_tencent_quotes(body: &str) -> Vec<Quote> {
    let mut out = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let raw_key = lhs.trim().strip_prefix("v_").unwrap_or(lhs.trim());
        let Some(symbol) = normalize_symbol(raw_key) else {
            continue;
        };
        let payload = rhs.trim().trim_end_matches(';').trim_matches('"');
        if payload.is_empty() {
            continue;
        }
        let parts: Vec<&str> = payload.split('~').collect();
        if parts.len() < 38 {
            continue;
        }

        let name = parts[1].trim().to_string();
        let price = parse_f64(parts[3]);
        let prev_close = parse_f64(parts[4]);
        let open = parse_f64(parts[5]);
        if price <= 0.0 && prev_close <= 0.0 {
            continue;
        }

        let market = infer_market(&symbol);
        let volume = parse_f64(parts[6]);
        let high = parse_f64(parts[33]);
        let low = parse_f64(parts[34]);

        // Bid/ask 5 levels occupy indices 9..29: (price, vol) pairs.
        let mut bid = [None; 5];
        for (i, slot) in bid.iter_mut().enumerate() {
            let p = parse_f64(parts[9 + i * 2]);
            let v = parse_f64(parts[10 + i * 2]);
            if p > 0.0 {
                *slot = Some((p, v));
            }
        }
        let mut ask = [None; 5];
        for (i, slot) in ask.iter_mut().enumerate() {
            let p = parse_f64(parts[19 + i * 2]);
            let v = parse_f64(parts[20 + i * 2]);
            if p > 0.0 {
                *slot = Some((p, v));
            }
        }

        // Amount normalization:
        // - HK stocks: parts[37] is already HKD (Yuan)
        // - HK indices (e.g. hkHSI): parts[37] is in 万元 (* 10_000)
        // - A-share / BJ: prefer exact Yuan from parts[35] ("px/vol/amount"), fallback parts[37] * 10_000
        let amount = if parts[0].trim() == "100" {
            let raw = parse_f64(parts[37]);
            if market == Market::Index {
                raw * 10_000.0
            } else {
                raw
            }
        } else {
            parts[35]
                .split('/')
                .nth(2)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|&v| v > 0.0)
                .unwrap_or_else(|| parse_f64(parts[37]) * 10_000.0)
        };

        let turnover_pct = parts
            .get(38)
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|&v| v > 0.0 && market != Market::Index);

        let pe_ratio = parts
            .get(39)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|&v| v > 0.0 && market != Market::Index);

        let ts = parse_tencent_timestamp(parts[30]);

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
            turnover_pct,
            pe_ratio,
            bid,
            ask,
            ts,
            source: Source::Tencent,
            delayed: false,
            suspect: false,
            state: TradingState::Trading,
        });
    }
    out
}

pub fn parse_tencent_minute_json(
    body: &str,
    symbol: &str,
) -> Result<(f64, Vec<MinutePoint>), ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    let entry = root
        .get("data")
        .and_then(|d| d.get(symbol))
        .ok_or(ProviderError::EmptyResponse)?;

    let prev_close = entry
        .get("qt")
        .and_then(|qt| qt.get(symbol))
        .and_then(|arr| arr.get(4))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let rows = entry
        .get("data")
        .and_then(|d| d.get("data"))
        .and_then(|d| d.as_array())
        .ok_or(ProviderError::EmptyResponse)?;

    let market = infer_market(symbol);
    let share_mult = match market {
        Market::A => 100.0,
        Market::Hk => 1.0,
        Market::Index => 1.0,
    };

    let mut points = Vec::with_capacity(rows.len());
    let mut prev_cum_vol = 0.0_f64;

    for row in rows {
        let Some(s) = row.as_str() else {
            continue;
        };
        let cols: Vec<&str> = s.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let hhmm = cols[0];
        let time = if hhmm.len() == 4 && hhmm.is_ascii() {
            format!("{}:{}", &hhmm[..2], &hhmm[2..])
        } else {
            hhmm.to_string()
        };
        let price = parse_f64(cols[1]);
        let cum_vol = parse_f64(cols[2]);
        let cum_amt = cols.get(3).map(|c| parse_f64(c)).unwrap_or(0.0);
        if price <= 0.0 {
            continue;
        }

        let delta_vol = (cum_vol - prev_cum_vol).max(0.0);
        prev_cum_vol = cum_vol;

        let avg_price = if market != Market::Index && cum_vol > 0.0 && cum_amt > 0.0 {
            let vwap = cum_amt / (cum_vol * share_mult);
            if (vwap - price).abs() / price < 0.35 {
                Some(vwap)
            } else {
                None
            }
        } else {
            None
        };

        points.push(MinutePoint {
            time,
            price,
            avg_price,
            volume: delta_vol,
        });
    }

    if points.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    let resolved_prev = if prev_close > 0.0 {
        prev_close
    } else {
        points[0].price
    };

    Ok((resolved_prev, points))
}

pub fn parse_tencent_kline_json(
    body: &str,
    symbol: &str,
    period: KlinePeriod,
) -> Result<Vec<Candle>, ProviderError> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| ProviderError::Parse(e.to_string()))?;
    if root.get("code").and_then(|c| c.as_i64()).unwrap_or(0) != 0 {
        return Err(ProviderError::EmptyResponse);
    }

    let entry = root
        .get("data")
        .and_then(|d| d.get(symbol))
        .ok_or(ProviderError::EmptyResponse)?;

    let keys: &[&str] = match period {
        KlinePeriod::Min5 => &["m5"],
        KlinePeriod::Day => &["qfqday", "day"],
        KlinePeriod::Week => &["qfqweek", "week"],
        KlinePeriod::Month => &["qfqmonth", "month"],
        KlinePeriod::Minute => return Err(ProviderError::Unsupported("Minute".into())),
    };

    let rows = keys
        .iter()
        .find_map(|k| entry.get(*k).and_then(|v| v.as_array()))
        .ok_or(ProviderError::EmptyResponse)?;

    let mut candles = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(arr) = row.as_array() else {
            continue;
        };
        if arr.len() < 6 {
            continue;
        }
        let Some(raw_time) = arr[0].as_str() else {
            continue;
        };
        let open = parse_json_num(&arr[1]);
        let close = parse_json_num(&arr[2]);
        let high = parse_json_num(&arr[3]);
        let low = parse_json_num(&arr[4]);
        let volume = parse_json_num(&arr[5]);
        if open <= 0.0 || close <= 0.0 {
            continue;
        }
        let time = if raw_time.len() == 12 && raw_time.chars().all(|c| c.is_ascii_digit()) {
            format!(
                "{}-{}-{} {}:{}",
                &raw_time[0..4],
                &raw_time[4..6],
                &raw_time[6..8],
                &raw_time[8..10],
                &raw_time[10..12]
            )
        } else {
            raw_time.to_string()
        };

        candles.push(Candle {
            time,
            open,
            high,
            low,
            close,
            volume,
        });
    }

    if candles.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    Ok(candles)
}

/// Aggregates 1-minute intraday points into 5-minute OHLCV candles (used for HK 5-min fallback).
pub fn aggregate_minute_to_5min(points: &[MinutePoint]) -> Vec<Candle> {
    let mut candles: Vec<Candle> = Vec::new();
    let mut current_bucket: Option<String> = None;

    for pt in points {
        let bucket = five_min_bucket(&pt.time);
        if current_bucket.as_deref() != Some(&bucket) {
            current_bucket = Some(bucket.clone());
            candles.push(Candle {
                time: bucket,
                open: pt.price,
                high: pt.price,
                low: pt.price,
                close: pt.price,
                volume: pt.volume,
            });
        } else if let Some(last) = candles.last_mut() {
            last.high = last.high.max(pt.price);
            last.low = last.low.min(pt.price);
            last.close = pt.price;
            last.volume += pt.volume;
        }
    }

    candles
}

fn five_min_bucket(hhmm: &str) -> String {
    if let Some((h_str, m_str)) = hhmm.split_once(':')
        && let (Ok(h), Ok(m)) = (h_str.parse::<u32>(), m_str.parse::<u32>())
    {
        let bucket_m = (m / 5) * 5;
        return format!("{h:02}:{bucket_m:02}");
    }
    hhmm.to_string()
}

pub fn parse_tencent_smartbox(body: &str) -> Vec<SearchResult> {
    let Some((_, rhs)) = body.split_once('=') else {
        return Vec::new();
    };
    let quoted = rhs.trim().trim_end_matches(';');
    let decoded: String = serde_json::from_str(quoted).unwrap_or_else(|_| {
        quoted.trim_matches('"').to_string()
    });

    let mut results = Vec::new();
    for entry in decoded.split('^') {
        let fields: Vec<&str> = entry.split('~').collect();
        if fields.len() < 5 {
            continue;
        }
        let mkt = fields[0].trim();
        let code = fields[1].trim();
        let name = fields[2].trim();
        let sec_type = fields[4].trim();

        if !matches!(mkt, "sh" | "sz" | "bj" | "hk") {
            continue;
        }
        if !matches!(sec_type, "GP" | "ZS") {
            continue;
        }
        let Some(symbol) = normalize_symbol(&format!("{mkt}{code}")) else {
            continue;
        };
        let market = if sec_type == "ZS" {
            Market::Index
        } else {
            infer_market(&symbol)
        };
        results.push(SearchResult {
            symbol,
            name: name.to_string(),
            market,
            source: Source::Tencent,
        });
    }
    results
}

pub fn parse_tencent_detail_trades(
    body: &str,
    count: usize,
) -> Result<Vec<TickTrade>, ProviderError> {
    let start = body.find('"').ok_or(ProviderError::EmptyResponse)?;
    let end = body.rfind('"').ok_or(ProviderError::EmptyResponse)?;
    if end <= start + 1 {
        return Err(ProviderError::EmptyResponse);
    }
    let payload = &body[start + 1..end];
    let mut trades = Vec::new();
    for entry in payload.split('|') {
        let cols: Vec<&str> = entry.split('/').collect();
        if cols.len() < 7 {
            continue;
        }
        let time = cols[1].trim().to_string();
        let price = parse_f64(cols[2]);
        let volume = parse_f64(cols[4]);
        let side = match cols[6].trim() {
            "B" => TradeSide::Buy,
            "S" => TradeSide::Sell,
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

fn parse_f64(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

fn parse_json_num(val: &Value) -> f64 {
    if let Some(s) = val.as_str() {
        parse_f64(s)
    } else {
        val.as_f64().unwrap_or(0.0)
    }
}

fn parse_tencent_timestamp(raw: &str) -> i64 {
    let trimmed = raw.trim();
    let tz = FixedOffset::east_opt(8 * 3600).expect("valid +08:00");
    let naive = NaiveDateTime::parse_from_str(trimmed, "%Y%m%d%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y/%m/%d %H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S"));
    match naive {
        Ok(dt) => tz
            .from_local_datetime(&dt)
            .single()
            .map(|d| d.timestamp())
            .unwrap_or(0),
        Err(_) => 0,
    }
}
