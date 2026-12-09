use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Market {
    A,
    Hk,
    Index,
}

impl Market {
    pub fn tag_zh(self) -> &'static str {
        match self {
            Self::A => "A股",
            Self::Hk => "港股",
            Self::Index => "指数",
        }
    }

    pub fn short_badge_zh(self) -> Option<&'static str> {
        match self {
            Self::A => None,
            Self::Hk => Some("港"),
            Self::Index => Some("指"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Tencent,
    Eastmoney,
    Sina,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Tencent, Source::Eastmoney, Source::Sina];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Tencent => "腾讯",
            Self::Eastmoney => "东财",
            Self::Sina => "新浪",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TradingState {
    PreOpen,
    Trading,
    Lunch,
    Closed,
    Holiday,
}

impl TradingState {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::PreOpen => "盘前",
            Self::Trading => "实时",
            Self::Lunch => "午休",
            Self::Closed => "已收盘",
            Self::Holiday => "休市",
        }
    }

    pub fn is_live(self) -> bool {
        matches!(self, Self::Trading | Self::PreOpen)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub symbol: String,
    pub name: String,
    pub market: Market,
    pub price: f64,
    pub prev_close: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    /// A-share / CN Index: 手 (lots of 100 shares); HK: 股 (shares)
    pub volume: f64,
    /// Normalized to quote currency (CNY Yuan or HKD)
    pub amount: f64,
    pub turnover_pct: Option<f64>,
    #[serde(default)]
    pub pe_ratio: Option<f64>,
    pub bid: [Option<(f64, f64)>; 5],
    pub ask: [Option<(f64, f64)>; 5],
    pub ts: i64,
    pub source: Source,
    pub delayed: bool,
    pub suspect: bool,
    pub state: TradingState,
}

impl Quote {
    pub fn change(&self) -> f64 {
        if self.prev_close > 0.0 {
            self.price - self.prev_close
        } else {
            0.0
        }
    }

    pub fn pct_change(&self) -> f64 {
        if self.prev_close > 0.0 {
            (self.price - self.prev_close) / self.prev_close * 100.0
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeSide {
    Buy,
    Sell,
    Neutral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickTrade {
    pub time: String,
    pub price: f64,
    pub volume: f64,
    pub side: TradeSide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinutePoint {
    pub time: String,
    pub price: f64,
    pub avg_price: Option<f64>,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    pub time: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KlinePeriod {
    Minute,
    Min5,
    Day,
    Week,
    Month,
}

impl KlinePeriod {
    pub const ALL: [KlinePeriod; 5] = [
        KlinePeriod::Minute,
        KlinePeriod::Min5,
        KlinePeriod::Day,
        KlinePeriod::Week,
        KlinePeriod::Month,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Minute => "分时",
            Self::Min5 => "5分",
            Self::Day => "日K",
            Self::Week => "周K",
            Self::Month => "月K",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ChartData {
    Minute {
        prev_close: f64,
        points: Vec<MinutePoint>,
    },
    Candles(Vec<Candle>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub symbol: String,
    pub name: String,
    pub market: Market,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub symbol: String,
    pub name: String,
    pub market: Market,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    Leader,
    Single,
    Rotate,
    Index,
    Average,
    Multi,
    IconOnly,
}

impl DisplayMode {
    pub const ALL: [DisplayMode; 7] = [
        DisplayMode::Leader,
        DisplayMode::Single,
        DisplayMode::Rotate,
        DisplayMode::Index,
        DisplayMode::Average,
        DisplayMode::Multi,
        DisplayMode::IconOnly,
    ];

    pub const UI_MODES: [DisplayMode; 5] = [
        DisplayMode::Leader,
        DisplayMode::Single,
        DisplayMode::Rotate,
        DisplayMode::Index,
        DisplayMode::Average,
    ];

    pub fn normalize_for_menubar(self) -> Self {
        match self {
            Self::Multi | Self::IconOnly => Self::Leader,
            other => other,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Leader => "领涨股",
            Self::Single => "单股锁定",
            Self::Rotate => "轮播",
            Self::Index => "大盘指数",
            Self::Average => "自选均值",
            Self::Multi => "多股极简",
            Self::IconOnly => "极简图标",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortMode {
    Manual,
    PctDesc,
    PctAsc,
    PriceDesc,
    PriceAsc,
}

impl SortMode {
    pub const ALL: [SortMode; 5] = [
        SortMode::Manual,
        SortMode::PctDesc,
        SortMode::PctAsc,
        SortMode::PriceDesc,
        SortMode::PriceAsc,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Manual => "自定义顺序",
            Self::PctDesc => "涨跌幅降序",
            Self::PctAsc => "涨跌幅升序",
            Self::PriceDesc => "最新价降序",
            Self::PriceAsc => "最新价升序",
        }
    }

    pub fn toggle_pct(self) -> Self {
        match self {
            Self::PctDesc => Self::PctAsc,
            Self::PctAsc => Self::Manual,
            _ => Self::PctDesc,
        }
    }

    pub fn toggle_price(self) -> Self {
        match self {
            Self::PriceDesc => Self::PriceAsc,
            Self::PriceAsc => Self::Manual,
            _ => Self::PriceDesc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreference {
    System,
    Dark,
    Light,
}

impl ThemePreference {
    pub const ALL: [ThemePreference; 3] = [
        ThemePreference::System,
        ThemePreference::Dark,
        ThemePreference::Light,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::System => "跟随系统",
            Self::Dark => "深色",
            Self::Light => "浅色",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarSourceMode {
    FollowDisplayMode,
    MultiStock,
}

impl TaskbarSourceMode {
    pub const ALL: [TaskbarSourceMode; 2] = [
        TaskbarSourceMode::FollowDisplayMode,
        TaskbarSourceMode::MultiStock,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::FollowDisplayMode => "跟随显示模式",
            Self::MultiStock => "多只同屏",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarMultiPick {
    WatchlistOrder,
    Pinned,
}

impl TaskbarMultiPick {
    pub const ALL: [TaskbarMultiPick; 2] = [
        TaskbarMultiPick::WatchlistOrder,
        TaskbarMultiPick::Pinned,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::WatchlistOrder => "按自选顺序",
            Self::Pinned => "手动指定",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarLayout {
    DoubleLine,
    SingleLine,
}

impl TaskbarLayout {
    pub const ALL: [TaskbarLayout; 2] = [
        TaskbarLayout::DoubleLine,
        TaskbarLayout::SingleLine,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::DoubleLine => "双行列表",
            Self::SingleLine => "单行横向",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarFontScale {
    Compact,
    Standard,
    Large,
}

impl TaskbarFontScale {
    pub const ALL: [TaskbarFontScale; 3] = [
        TaskbarFontScale::Compact,
        TaskbarFontScale::Standard,
        TaskbarFontScale::Large,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Compact => "紧凑",
            Self::Standard => "标准",
            Self::Large => "大",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarColorStyle {
    RedUpGreenDown,
    StealthMono,
}

impl TaskbarColorStyle {
    pub const ALL: [TaskbarColorStyle; 2] = [
        TaskbarColorStyle::RedUpGreenDown,
        TaskbarColorStyle::StealthMono,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::RedUpGreenDown => "红涨绿跌",
            Self::StealthMono => "摸鱼单色",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarNameStyle {
    ShortName,
    Code,
}

impl TaskbarNameStyle {
    pub const ALL: [TaskbarNameStyle; 2] = [
        TaskbarNameStyle::ShortName,
        TaskbarNameStyle::Code,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::ShortName => "简称",
            Self::Code => "代码",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarAlign {
    Auto,
    Left,
    Right,
}

impl TaskbarAlign {
    pub const ALL: [TaskbarAlign; 3] = [
        TaskbarAlign::Auto,
        TaskbarAlign::Left,
        TaskbarAlign::Right,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Left => "左侧",
            Self::Right => "右侧",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub display_mode: DisplayMode,
    pub locked_symbol: Option<String>,
    pub rotate_interval_secs: u64,
    pub poll_interval_secs: u64,
    pub sort_mode: SortMode,
    pub primary_source: Source,
    pub backup_source: Source,
    pub theme: ThemePreference,
    pub autostart: bool,
    pub disclaimer_accepted: bool,
    pub floating_pill_enabled: bool,
    pub floating_pill_compact: bool,
    pub floating_pill_opacity: u8,
    pub floating_pill_pos: Option<(i32, i32)>,
    pub taskbar_enabled: bool,
    pub taskbar_source_mode: TaskbarSourceMode,
    pub taskbar_slot_count: u8,
    pub taskbar_multi_pick: TaskbarMultiPick,
    pub taskbar_multi_rotate: bool,
    pub taskbar_pinned_symbols: Vec<String>,
    pub taskbar_layout: TaskbarLayout,
    pub taskbar_font_scale: TaskbarFontScale,
    pub taskbar_color_style: TaskbarColorStyle,
    pub taskbar_name_style: TaskbarNameStyle,
    pub taskbar_show_name: bool,
    pub taskbar_show_price: bool,
    pub taskbar_show_pct: bool,
    pub taskbar_show_chg: bool,
    pub taskbar_show_arrow: bool,
    pub taskbar_align: TaskbarAlign,
    pub taskbar_offset_px: i32,
    pub poll_window_enabled: bool,
    pub poll_weekdays_only: bool,
    pub poll_start_minute: u16,
    pub poll_end_minute: u16,
}

impl AppSettings {
    pub fn taskbar_enabled_field_count(&self) -> usize {
        [
            self.taskbar_show_name,
            self.taskbar_show_price,
            self.taskbar_show_pct,
            self.taskbar_show_chg,
            self.taskbar_show_arrow,
        ]
        .into_iter()
        .filter(|&v| v)
        .count()
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Leader,
            locked_symbol: None,
            rotate_interval_secs: 5,
            poll_interval_secs: 3,
            sort_mode: SortMode::Manual,
            primary_source: Source::Tencent,
            backup_source: Source::Sina,
            theme: ThemePreference::System,
            autostart: false,
            disclaimer_accepted: false,
            floating_pill_enabled: false,
            floating_pill_compact: false,
            floating_pill_opacity: 90,
            floating_pill_pos: None,
            taskbar_enabled: false,
            taskbar_source_mode: TaskbarSourceMode::FollowDisplayMode,
            taskbar_slot_count: 2,
            taskbar_multi_pick: TaskbarMultiPick::WatchlistOrder,
            taskbar_multi_rotate: false,
            taskbar_pinned_symbols: Vec::new(),
            taskbar_layout: TaskbarLayout::DoubleLine,
            taskbar_font_scale: TaskbarFontScale::Standard,
            taskbar_color_style: TaskbarColorStyle::RedUpGreenDown,
            taskbar_name_style: TaskbarNameStyle::ShortName,
            taskbar_show_name: true,
            taskbar_show_price: true,
            taskbar_show_pct: true,
            taskbar_show_chg: false,
            taskbar_show_arrow: false,
            taskbar_align: TaskbarAlign::Auto,
            taskbar_offset_px: 0,
            poll_window_enabled: true,
            poll_weekdays_only: true,
            poll_start_minute: 540,
            poll_end_minute: 960,
        }
    }
}
