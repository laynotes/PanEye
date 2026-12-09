use encoding_rs::{GB18030, GBK};
use paneye_core::{KlinePeriod, Market, Source, TradeSide};
use paneye_providers::{
    eastmoney::{
        parse_eastmoney_batch_json, parse_eastmoney_details_json, parse_eastmoney_kline_json,
        parse_eastmoney_search_json, parse_eastmoney_single_json, parse_eastmoney_trends_json,
    },
    sina::parse_sina_quotes,
    tencent::{
        aggregate_minute_to_5min, parse_tencent_detail_trades, parse_tencent_kline_json,
        parse_tencent_minute_json, parse_tencent_quotes, parse_tencent_smartbox,
    },
};

#[test]
fn parses_tencent_quotes_fixture_with_gbk_roundtrip() {
    let utf8 = include_str!("fixtures/tencent_quotes.txt");
    let (gbk_bytes, _, _) = GBK.encode(utf8);
    let (decoded, _, _) = GBK.decode(&gbk_bytes);

    let quotes = parse_tencent_quotes(&decoded);
    assert_eq!(quotes.len(), 5);

    let maotai = quotes.iter().find(|q| q.symbol == "sh600519").unwrap();
    assert_eq!(maotai.name, "贵州茅台");
    assert_eq!(maotai.market, Market::A);
    assert_eq!(maotai.price, 1502.00);
    assert_eq!(maotai.prev_close, 1532.88);
    assert_eq!(maotai.volume, 40335.0);
    assert_eq!(maotai.amount, 6_113_999_599.0);
    assert_eq!(maotai.turnover_pct, Some(0.32));
    assert_eq!(maotai.pe_ratio, Some(22.85));
    assert_eq!(maotai.bid[0], Some((1502.00, 120.0)));
    assert_eq!(maotai.ask[0], Some((1502.01, 1.0)));
    assert!(maotai.ts > 0);

    let tencent = quotes.iter().find(|q| q.symbol == "hk00700").unwrap();
    assert_eq!(tencent.name, "腾讯控股");
    assert_eq!(tencent.market, Market::Hk);
    assert_eq!(tencent.price, 349.8);
    assert_eq!(tencent.amount, 6_564_869_316.08);
    assert_eq!(tencent.turnover_pct, None);
    assert_eq!(tencent.pe_ratio, Some(12.77));

    let hsi = quotes.iter().find(|q| q.symbol == "hkHSI").unwrap();
    assert_eq!(hsi.market, Market::Index);
    assert!((hsi.amount - 155_477_769_090.0).abs() < 1.0);

    let bj = quotes.iter().find(|q| q.symbol == "bj920002").unwrap();
    assert_eq!(bj.market, Market::A);
    assert_eq!(bj.amount, 39_209_353.0);
}

#[test]
fn parses_tencent_minute_kline_and_5min_aggregation() {
    let min_json = include_str!("fixtures/tencent_minute.json");
    let (prev, pts) = parse_tencent_minute_json(min_json, "sh600519").unwrap();
    assert_eq!(prev, 1532.88);
    assert_eq!(pts.len(), 5);
    assert_eq!(pts[0].time, "09:30");
    assert_eq!(pts[0].volume, 585.0);
    assert!((pts[0].avg_price.unwrap() - 1535.0).abs() < 0.01);
    assert_eq!(pts[1].volume, 1698.0 - 585.0);

    let candles_5m = aggregate_minute_to_5min(&pts);
    assert_eq!(candles_5m.len(), 2);
    assert_eq!(candles_5m[0].time, "09:30");
    assert_eq!(candles_5m[0].open, 1535.0);
    assert_eq!(candles_5m[0].close, 1530.53);
    assert_eq!(candles_5m[1].time, "09:35");
    assert_eq!(candles_5m[1].open, 1527.96);
    assert_eq!(candles_5m[1].close, 1528.90);

    let day_json = include_str!("fixtures/tencent_kline_day.json");
    let day = parse_tencent_kline_json(day_json, "sh600519", KlinePeriod::Day).unwrap();
    assert_eq!(day.len(), 3);
    assert_eq!(day[2].open, 1535.0);
    assert_eq!(day[2].close, 1502.0);
    assert_eq!(day[2].high, 1535.0);
    assert_eq!(day[2].low, 1502.0);

    let m5_json = include_str!("fixtures/tencent_kline_m5.json");
    let m5 = parse_tencent_kline_json(m5_json, "sh600519", KlinePeriod::Min5).unwrap();
    assert_eq!(m5.len(), 3);
    assert_eq!(m5[0].time, "2026-12-08 14:50");
}

#[test]
fn parses_tencent_smartbox() {
    let raw = r#"v_hint="sh~600519~\u8d35\u5dde\u8305\u53f0~gzmt~GP^hk~00700~\u817e\u8baf\u63a7\u80a1~txkg~GP^hk~13005~\u6da1\u8f6e~wl~QZ^us~baba.n~ALIBABA~baba~GP";"#;
    let items = parse_tencent_smartbox(raw);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].symbol, "sh600519");
    assert_eq!(items[0].name, "贵州茅台");
    assert_eq!(items[1].symbol, "hk00700");
    assert_eq!(items[1].source, Source::Tencent);
}

#[test]
fn parses_sina_quotes_fixture_with_gb18030() {
    let utf8 = include_str!("fixtures/sina_quotes.txt");
    let (gb_bytes, _, _) = GB18030.encode(utf8);
    let (decoded, _, _) = GB18030.decode(&gb_bytes);

    let quotes = parse_sina_quotes(&decoded);
    assert_eq!(quotes.len(), 3);

    let maotai = quotes.iter().find(|q| q.symbol == "sh600519").unwrap();
    assert_eq!(maotai.volume, 40334.79); // converted from shares to lots
    assert_eq!(maotai.bid[0], Some((1502.0, 120.0)));
    assert_eq!(maotai.ask[0], Some((1502.01, 1.0)));

    let hsi = quotes.iter().find(|q| q.symbol == "hkHSI").unwrap();
    assert!((hsi.amount - 155_490_769_153.0).abs() < 1.0);
}

#[test]
fn parses_eastmoney_json_payloads() {
    let search_json = include_str!("fixtures/eastmoney_search.json");
    let results = parse_eastmoney_search_json(search_json).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].symbol, "hk00700");
    assert_eq!(results[1].symbol, "sh600519");

    let batch_json = r#"{"data":{"diff":[{"f2":1502.0,"f5":40335,"f6":6113999599,"f12":"600519","f13":1,"f14":"贵州茅台","f15":1535.0,"f16":1502.0,"f17":1535.0,"f18":1532.88,"f124":1765179456,"f152":2}]}}"#;
    let quotes = parse_eastmoney_batch_json(batch_json).unwrap();
    assert_eq!(quotes.len(), 1);
    assert_eq!(quotes[0].symbol, "sh600519");
    assert_eq!(quotes[0].price, 1502.0);

    let single_json = r#"{"data":{"f43":349800,"f44":352800,"f45":342400,"f46":343000,"f47":18808570,"f48":6564869316,"f57":"00700","f58":"腾讯控股","f59":3,"f60":339200,"f86":1765179457,"f168":32}}"#;
    let q = parse_eastmoney_single_json(single_json).unwrap();
    assert_eq!(q.symbol, "hk00700");
    assert_eq!(q.price, 349.8);

    let trends_json = r#"{"data":{"preClose":1532.88,"trends":["2026-12-08 09:30,1535.00,1535.00,1535.00,1530.00,585,89797500,1535.00"]}}"#;
    let (prev, pts) = parse_eastmoney_trends_json(trends_json).unwrap();
    assert_eq!(prev, 1532.88);
    assert_eq!(pts[0].time, "09:30");

    let kline_json = r#"{"data":{"klines":["2026-12-08,1535.00,1502.00,1535.00,1502.00,40335,6113999599,2.15,-2.01,-30.88,0.32"]}}"#;
    let candles = parse_eastmoney_kline_json(kline_json).unwrap();
    assert_eq!(candles.len(), 1);
    assert_eq!(candles[0].close, 1502.0);
}

#[test]
fn parses_eastmoney_and_tencent_tick_trades() {
    let em_json = r#"{"data":{"code":"600519","market":1,"decimal":2,"prePrice":1502.0,"details":["09:51:01,1512.60,15,12,1","09:51:04,1513.00,32,27,2","09:51:07,1513.66,5,2,4"]}}"#;
    let em_trades = parse_eastmoney_details_json(em_json, 10).unwrap();
    assert_eq!(em_trades.len(), 3);
    assert_eq!(em_trades[0].time, "09:51:07");
    assert_eq!(em_trades[0].price, 1513.66);
    assert_eq!(em_trades[0].volume, 5.0);
    assert_eq!(em_trades[0].side, TradeSide::Neutral);
    assert_eq!(em_trades[1].side, TradeSide::Buy);
    assert_eq!(em_trades[2].side, TradeSide::Sell);

    let em_hk = r#"{"data":{"code":"00700","market":116,"decimal":3,"prePrice":349.4,"details":["09:51:39,349.600,500,0,2","09:51:40,349.400,100,0,1"]}}"#;
    let hk_trades = parse_eastmoney_details_json(em_hk, 1).unwrap();
    assert_eq!(hk_trades.len(), 1);
    assert_eq!(hk_trades[0].time, "09:51:40");
    assert_eq!(hk_trades[0].side, TradeSide::Sell);

    let tx_raw = r#"v_detail_data_sh600519=[0,"0/09:25:01/1510.00/-1.96/479/72329000/S|1/09:30:02/1509.98/-0.02/114/17179424/M|2/09:30:10/1511.20/1.22/38/5721682/B"];"#;
    let tx_trades = parse_tencent_detail_trades(tx_raw, 10).unwrap();
    assert_eq!(tx_trades.len(), 3);
    assert_eq!(tx_trades[0].time, "09:30:10");
    assert_eq!(tx_trades[0].side, TradeSide::Buy);
    assert_eq!(tx_trades[1].side, TradeSide::Neutral);
    assert_eq!(tx_trades[2].side, TradeSide::Sell);
}
