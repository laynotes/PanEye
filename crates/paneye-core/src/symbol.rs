use crate::model::Market;

/// Normalize user or provider stock codes into canonical PanEye symbols:
/// - A-share / CN indices: lowercase `sh600519`, `sz300750`, `bj920002`, `sh000001`
/// - HK stocks: lowercase prefix + 5-digit zero-padded code `hk00700`
/// - HK indices: `hkHSI`, `hkHSCEI`, `hkHSTECH`
pub fn normalize_symbol(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return None;
    }

    // Strip provider-specific real-time HK prefixes first.
    if let Some(rest) = s.strip_prefix("rt_").or_else(|| s.strip_prefix("r_")) {
        s = rest.to_string();
    }

    // Handle `.HK` / `.SH` / `.SZ` / `.BJ` suffix formats.
    let upper = s.to_ascii_uppercase();
    if let Some(code) = upper.strip_suffix(".HK") {
        return normalize_hk_part(code);
    }
    if let Some(code) = upper.strip_suffix(".SH") {
        return normalize_a_part("sh", code);
    }
    if let Some(code) = upper.strip_suffix(".SZ") {
        return normalize_a_part("sz", code);
    }
    if let Some(code) = upper.strip_suffix(".BJ") {
        return normalize_a_part("bj", code);
    }

    if let Some(rest) = upper.strip_prefix("HK") {
        return normalize_hk_part(rest);
    }
    if let Some(rest) = upper.strip_prefix("SH") {
        return normalize_a_part("sh", rest);
    }
    if let Some(rest) = upper.strip_prefix("SZ") {
        return normalize_a_part("sz", rest);
    }
    if let Some(rest) = upper.strip_prefix("BJ") {
        return normalize_a_part("bj", rest);
    }

    // Bare index names
    if matches!(upper.as_str(), "HSI" | "HSCEI" | "HSTECH") {
        return Some(format!("hk{upper}"));
    }

    // Bare digits: 5 digits -> HK, 6 digits -> A-share exchange by prefix
    if s.chars().all(|c| c.is_ascii_digit()) {
        if s.len() == 5 {
            return Some(format!("hk{s}"));
        }
        if s.len() == 6 {
            let prefix = if s.starts_with('6') {
                "sh"
            } else if s.starts_with(['0', '3']) {
                "sz"
            } else if s.starts_with(['4', '8', '9']) {
                "bj"
            } else {
                return None;
            };
            return Some(format!("{prefix}{s}"));
        }
    }

    None
}

fn normalize_hk_part(part: &str) -> Option<String> {
    if part.is_empty() {
        return None;
    }
    if part.chars().all(|c| c.is_ascii_digit()) {
        let num = part.parse::<u32>().ok()?;
        if num == 0 || part.len() > 5 {
            return None;
        }
        return Some(format!("hk{num:05}"));
    }
    if part.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(format!("hk{}", part.to_ascii_uppercase()));
    }
    None
}

fn normalize_a_part(exchange: &str, part: &str) -> Option<String> {
    if part.len() == 6 && part.chars().all(|c| c.is_ascii_digit()) {
        Some(format!("{exchange}{part}"))
    } else {
        None
    }
}

/// Infer the market classification for a canonical symbol.
pub fn infer_market(symbol: &str) -> Market {
    let lower = symbol.to_ascii_lowercase();
    if lower.starts_with("sh000") || lower.starts_with("sz399") {
        return Market::Index;
    }
    if let Some(rest) = symbol.strip_prefix("hk").or_else(|| symbol.strip_prefix("HK")) {
        if !rest.chars().all(|c| c.is_ascii_digit()) {
            return Market::Index;
        }
        return Market::Hk;
    }
    Market::A
}

/// Uppercase code suitable for UI labels (e.g., `SH600519`, `HK00700`, `HKHSI`).
pub fn display_code(symbol: &str) -> String {
    symbol.to_ascii_uppercase()
}

/// Chinese market board label (e.g., `沪市主板`, `创业板`, `科创板`, `港股主板`).
pub fn board_label_zh(symbol: &str, market: Market) -> &'static str {
    if market == Market::Index {
        return "大盘指数";
    }
    if market == Market::Hk {
        return "港股主板";
    }
    let lower = symbol.to_ascii_lowercase();
    if lower.starts_with("sh688") {
        "科创板"
    } else if lower.starts_with("sz300") || lower.starts_with("sz301") {
        "创业板"
    } else if lower.starts_with("bj") {
        "北交所"
    } else if lower.starts_with("sh") {
        "沪市主板"
    } else if lower.starts_with("sz") {
        "深市主板"
    } else {
        "A股"
    }
}

/// Convert canonical symbol to Tencent quote code (`r_` prefix for real-time HK).
pub fn to_tencent_quote_code(symbol: &str) -> String {
    if symbol.starts_with("hk") {
        format!("r_{symbol}")
    } else {
        symbol.to_string()
    }
}

/// Convert canonical symbol to Sina quote code (`rt_` prefix for real-time HK, `None` for BJ).
pub fn to_sina_code(symbol: &str) -> Option<String> {
    if symbol.starts_with("bj") {
        None
    } else if symbol.starts_with("hk") {
        Some(format!("rt_{symbol}"))
    } else {
        Some(symbol.to_string())
    }
}

/// Convert canonical symbol to Eastmoney `secid` (`1.600519`, `0.300750`, `116.00700`, `100.HSI`).
pub fn to_eastmoney_secid(symbol: &str) -> Option<String> {
    if let Some(code) = symbol.strip_prefix("sh") {
        Some(format!("1.{code}"))
    } else if let Some(code) = symbol.strip_prefix("sz").or_else(|| symbol.strip_prefix("bj")) {
        Some(format!("0.{code}"))
    } else if let Some(code) = symbol.strip_prefix("hk") {
        if code.chars().all(|c| c.is_ascii_digit()) {
            Some(format!("116.{code}"))
        } else {
            Some(format!("100.{code}"))
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_various_formats() {
        assert_eq!(normalize_symbol("SH600519").as_deref(), Some("sh600519"));
        assert_eq!(normalize_symbol("600519").as_deref(), Some("sh600519"));
        assert_eq!(normalize_symbol("300750.SZ").as_deref(), Some("sz300750"));
        assert_eq!(normalize_symbol("920002").as_deref(), Some("bj920002"));
        assert_eq!(normalize_symbol("00700").as_deref(), Some("hk00700"));
        assert_eq!(normalize_symbol("hk700").as_deref(), Some("hk00700"));
        assert_eq!(normalize_symbol("r_hk00700").as_deref(), Some("hk00700"));
        assert_eq!(normalize_symbol("rt_hk09988").as_deref(), Some("hk09988"));
        assert_eq!(normalize_symbol("00700.HK").as_deref(), Some("hk00700"));
        assert_eq!(normalize_symbol("HSI").as_deref(), Some("hkHSI"));
        assert_eq!(normalize_symbol("r_hkHSI").as_deref(), Some("hkHSI"));
        assert_eq!(normalize_symbol("").as_deref(), None);
    }

    #[test]
    fn infers_market_and_provider_codes() {
        assert_eq!(infer_market("sh600519"), Market::A);
        assert_eq!(infer_market("sh000001"), Market::Index);
        assert_eq!(infer_market("sz399001"), Market::Index);
        assert_eq!(infer_market("hk00700"), Market::Hk);
        assert_eq!(infer_market("hkHSI"), Market::Index);

        assert_eq!(to_tencent_quote_code("hk00700"), "r_hk00700");
        assert_eq!(to_tencent_quote_code("hkHSI"), "r_hkHSI");
        assert_eq!(to_tencent_quote_code("sh600519"), "sh600519");

        assert_eq!(to_sina_code("hk00700").as_deref(), Some("rt_hk00700"));
        assert_eq!(to_sina_code("bj920002"), None);

        assert_eq!(to_eastmoney_secid("sh600519").as_deref(), Some("1.600519"));
        assert_eq!(to_eastmoney_secid("sz300750").as_deref(), Some("0.300750"));
        assert_eq!(to_eastmoney_secid("hk00700").as_deref(), Some("116.00700"));
        assert_eq!(to_eastmoney_secid("hkHSI").as_deref(), Some("100.HSI"));

        assert_eq!(board_label_zh("sh600519", Market::A), "沪市主板");
        assert_eq!(board_label_zh("sh688981", Market::A), "科创板");
        assert_eq!(board_label_zh("sz300750", Market::A), "创业板");
        assert_eq!(board_label_zh("sz002594", Market::A), "深市主板");
        assert_eq!(board_label_zh("bj920002", Market::A), "北交所");
        assert_eq!(board_label_zh("hk00700", Market::Hk), "港股主板");
        assert_eq!(board_label_zh("sh000001", Market::Index), "大盘指数");
    }
}
