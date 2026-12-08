use std::{collections::HashSet, sync::OnceLock};

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveTime, Utc, Weekday};
use serde::Deserialize;

use crate::model::{AppSettings, Market, TradingState};

const HOLIDAYS_JSON: &str = include_str!("holidays.json");

#[derive(Deserialize)]
struct HolidayFile {
    cn_holidays: Vec<String>,
    hk_holidays: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TradingCalendar {
    cn_holidays: HashSet<NaiveDate>,
    hk_holidays: HashSet<NaiveDate>,
    tz: FixedOffset,
}

impl Default for TradingCalendar {
    fn default() -> Self {
        Self::new()
    }
}

impl TradingCalendar {
    pub fn shared() -> &'static TradingCalendar {
        static SHARED: OnceLock<TradingCalendar> = OnceLock::new();
        SHARED.get_or_init(Self::new)
    }

    pub fn new() -> Self {
        let parsed: HolidayFile = serde_json::from_str(HOLIDAYS_JSON).unwrap_or(HolidayFile {
            cn_holidays: Vec::new(),
            hk_holidays: Vec::new(),
        });

        let parse_dates = |items: Vec<String>| -> HashSet<NaiveDate> {
            items
                .into_iter()
                .filter_map(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
                .collect()
        };

        Self {
            cn_holidays: parse_dates(parsed.cn_holidays),
            hk_holidays: parse_dates(parsed.hk_holidays),
            tz: FixedOffset::east_opt(8 * 3600).expect("valid +08:00 offset"),
        }
    }

    pub fn market_state(&self, market: Market, now_utc: DateTime<Utc>) -> TradingState {
        let local = now_utc.with_timezone(&self.tz);
        let date = local.date_naive();
        let time = local.time();

        if matches!(local.weekday(), Weekday::Sat | Weekday::Sun) {
            return TradingState::Closed;
        }

        let is_holiday = match market {
            Market::A | Market::Index => self.cn_holidays.contains(&date),
            Market::Hk => self.hk_holidays.contains(&date),
        };
        if is_holiday {
            return TradingState::Holiday;
        }

        match market {
            Market::A | Market::Index => classify_cn_time(time),
            Market::Hk => classify_hk_time(time),
        }
    }

    pub fn overall_state(&self, markets: &[Market], now_utc: DateTime<Utc>) -> TradingState {
        if markets.is_empty() {
            return self.market_state(Market::A, now_utc);
        }

        let mut best = TradingState::Holiday;
        for &market in markets {
            let state = self.market_state(market, now_utc);
            if state_priority(state) > state_priority(best) {
                best = state;
            }
        }
        best
    }

    pub fn recommended_poll_secs(&self, base_secs: u64, state: TradingState) -> u64 {
        match state {
            TradingState::Trading | TradingState::PreOpen => base_secs.max(2),
            TradingState::Lunch => 30,
            TradingState::Closed | TradingState::Holiday => 60,
        }
    }

    pub fn is_auto_poll_allowed(
        &self,
        settings: &AppSettings,
        markets: &[Market],
        now_utc: DateTime<Utc>,
    ) -> bool {
        if !settings.poll_window_enabled {
            return true;
        }
        let local = now_utc.with_timezone(&self.tz);
        if settings.poll_weekdays_only {
            if matches!(local.weekday(), Weekday::Sat | Weekday::Sun) {
                return false;
            }
            if self.overall_state(markets, now_utc) == TradingState::Holiday {
                return false;
            }
        }
        let start = settings.poll_start_minute.min(1439);
        let end = settings.poll_end_minute.min(1440);
        if start >= end {
            return false;
        }
        let time = local.time();
        let Some(start_t) = NaiveTime::from_hms_opt(u32::from(start / 60), u32::from(start % 60), 0)
        else {
            return false;
        };
        if end >= 1440 {
            time >= start_t
        } else {
            let Some(end_t) =
                NaiveTime::from_hms_opt(u32::from(end / 60), u32::from(end % 60), 0)
            else {
                return false;
            };
            time >= start_t && time <= end_t
        }
    }
}

pub fn fmt_minute_of_day(minute: u16) -> String {
    let clamped = minute.min(1440);
    if clamped >= 1440 {
        "24:00".to_string()
    } else {
        format!("{:02}:{:02}", clamped / 60, clamped % 60)
    }
}

fn state_priority(state: TradingState) -> u8 {
    match state {
        TradingState::Trading => 5,
        TradingState::PreOpen => 4,
        TradingState::Lunch => 3,
        TradingState::Closed => 2,
        TradingState::Holiday => 1,
    }
}

fn classify_cn_time(time: NaiveTime) -> TradingState {
    let t0915 = NaiveTime::from_hms_opt(9, 15, 0).unwrap();
    let t0930 = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
    let t1130 = NaiveTime::from_hms_opt(11, 30, 0).unwrap();
    let t1300 = NaiveTime::from_hms_opt(13, 0, 0).unwrap();
    let t1500 = NaiveTime::from_hms_opt(15, 0, 0).unwrap();

    if time < t0915 {
        TradingState::Closed
    } else if time < t0930 {
        TradingState::PreOpen
    } else if time <= t1130 {
        TradingState::Trading
    } else if time < t1300 {
        TradingState::Lunch
    } else if time <= t1500 {
        TradingState::Trading
    } else {
        TradingState::Closed
    }
}

fn classify_hk_time(time: NaiveTime) -> TradingState {
    let t0900 = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
    let t0930 = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
    let t1200 = NaiveTime::from_hms_opt(12, 0, 0).unwrap();
    let t1300 = NaiveTime::from_hms_opt(13, 0, 0).unwrap();
    let t1600 = NaiveTime::from_hms_opt(16, 0, 0).unwrap();

    if time < t0900 {
        TradingState::Closed
    } else if time < t0930 {
        TradingState::PreOpen
    } else if time <= t1200 {
        TradingState::Trading
    } else if time < t1300 {
        TradingState::Lunch
    } else if time <= t1600 {
        TradingState::Trading
    } else {
        TradingState::Closed
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn bj_dt(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> DateTime<Utc> {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        tz.with_ymd_and_hms(y, m, d, hh, mm, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn classifies_a_and_hk_sessions() {
        let cal = TradingCalendar::new();
        // Tuesday 2026-12-08
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 8, 9, 20)), TradingState::PreOpen);
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 8, 10, 15)), TradingState::Trading);
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 8, 11, 45)), TradingState::Lunch);
        assert_eq!(cal.market_state(Market::Hk, bj_dt(2026, 12, 8, 11, 45)), TradingState::Trading);
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 8, 15, 30)), TradingState::Closed);
        assert_eq!(cal.market_state(Market::Hk, bj_dt(2026, 12, 8, 15, 30)), TradingState::Trading);
        assert_eq!(cal.market_state(Market::Hk, bj_dt(2026, 12, 8, 16, 10)), TradingState::Closed);

        // Overall prioritizes active HK over closed A-share at 15:30
        assert_eq!(
            cal.overall_state(&[Market::A, Market::Hk], bj_dt(2026, 12, 8, 15, 30)),
            TradingState::Trading
        );
    }

    #[test]
    fn classifies_holidays_and_weekends() {
        let cal = TradingCalendar::new();
        // 2026-10-01 Thursday National Day
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 10, 1, 10, 0)), TradingState::Holiday);
        assert_eq!(cal.market_state(Market::Hk, bj_dt(2026, 10, 1, 10, 0)), TradingState::Holiday);
        // 2026-12-25 Friday HK Christmas (A-share open)
        assert_eq!(cal.market_state(Market::Hk, bj_dt(2026, 12, 25, 10, 0)), TradingState::Holiday);
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 25, 10, 0)), TradingState::Trading);
        // Saturday 2026-12-05
        assert_eq!(cal.market_state(Market::A, bj_dt(2026, 12, 5, 10, 0)), TradingState::Closed);
    }

    #[test]
    fn respects_auto_poll_window_settings() {
        let cal = TradingCalendar::shared();
        let mut settings = AppSettings::default();
        let markets = [Market::A, Market::Hk];

        let bj_sec = |y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32| -> DateTime<Utc> {
            let tz = FixedOffset::east_opt(8 * 3600).unwrap();
            tz.with_ymd_and_hms(y, m, d, hh, mm, ss)
                .unwrap()
                .with_timezone(&Utc)
        };

        // Tuesday 2026-12-08: default Workdays 09:00..=16:00
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 8, 59, 59)));
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 9, 0, 0)));
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 12, 30, 0)));
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 16, 0, 0)));
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 16, 0, 1)));
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 20, 4, 0)));

        // Weekend Saturday 2026-12-05
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 5, 10, 0, 0)));
        settings.poll_weekdays_only = false;
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 5, 10, 0, 0)));
        settings.poll_weekdays_only = true;

        // National Day holiday 2026-10-01
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 10, 1, 10, 0, 0)));

        // HK Christmas 2026-12-25: A-share is open so mixed watchlist is allowed, HK-only is not
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 25, 10, 0, 0)));
        assert!(!cal.is_auto_poll_allowed(
            &settings,
            &[Market::Hk],
            bj_sec(2026, 12, 25, 10, 0, 0)
        ));

        // Custom 09:30~15:00
        settings.poll_start_minute = 570;
        settings.poll_end_minute = 900;
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 9, 15, 0)));
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 9, 30, 0)));
        assert!(!cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 15, 30, 0)));

        // Custom 00:00~24:00 covers end-of-day
        settings.poll_start_minute = 0;
        settings.poll_end_minute = 1440;
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 8, 23, 59, 59)));

        // Disabled window allows anytime including weekends
        settings.poll_window_enabled = false;
        assert!(cal.is_auto_poll_allowed(&settings, &markets, bj_sec(2026, 12, 5, 22, 0, 0)));

        assert_eq!(fmt_minute_of_day(540), "09:00");
        assert_eq!(fmt_minute_of_day(960), "16:00");
        assert_eq!(fmt_minute_of_day(1440), "24:00");
    }
}
