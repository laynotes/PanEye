use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Global};
use paneye_core::{
    AppSettings, ChartData, ChartProvider, CoreState, DisplayMode, FlashDirection, KlinePeriod,
    Market, Quote, QuoteEngine, SearchResult, SortMode, Source, ThemePreference, TradingCalendar,
    WatchlistItem, format_menubar,
};
use paneye_providers::ProviderSuite;
use paneye_store::{
    AppPaths, QuoteCache, is_autostart_enabled, save_quote_cache, save_settings, save_watchlist,
    set_autostart,
};
use tokio::sync::{Mutex, oneshot};

use crate::tray_controller::TrayController;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketFilter {
    All,
    A,
    Hk,
    Index,
}

impl MarketFilter {
    pub const ALL: [MarketFilter; 4] = [
        MarketFilter::All,
        MarketFilter::A,
        MarketFilter::Hk,
        MarketFilter::Index,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::A => "A股",
            Self::Hk => "港股",
            Self::Index => "指数",
        }
    }

    pub fn matches(self, market: Market) -> bool {
        match self {
            Self::All => true,
            Self::A => market == Market::A,
            Self::Hk => market == Market::Hk,
            Self::Index => market == Market::Index,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelRoute {
    Disclaimer,
    List,
    Detail(String),
    Search,
    Settings,
}

pub struct TrayGlobal {
    pub controller: Rc<RefCell<TrayController>>,
}

impl Global for TrayGlobal {}

#[cfg(target_os = "windows")]
pub struct TaskbarGlobal {
    pub widget: Rc<RefCell<Option<crate::windows::taskbar::TaskbarWidget>>>,
    pub event_tx: tokio::sync::mpsc::UnboundedSender<crate::windows::taskbar::TaskbarEvent>,
}

#[cfg(target_os = "windows")]
impl Global for TaskbarGlobal {}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarField {
    Name,
    Price,
    Pct,
    Chg,
    Arrow,
}

pub struct AppModelGlobal {
    pub model: Entity<AppModel>,
}

impl Global for AppModelGlobal {}

pub struct AppModel {
    pub core: CoreState,
    pub paths: AppPaths,
    pub runtime: tokio::runtime::Handle,
    pub providers: Arc<ProviderSuite>,
    pub engine: Arc<Mutex<QuoteEngine>>,
    pub flash_map: HashMap<String, (FlashDirection, Instant)>,
    pub route: PanelRoute,
    pub is_refreshing: bool,
    pub is_loading_chart: bool,
    pub chart_error: Option<String>,
    pub chart_loaded_at: HashMap<(String, KlinePeriod), Instant>,
    pub search_results: Vec<SearchResult>,
    pub is_searching: bool,
    pub search_error: Option<String>,
    pub rotate_index: usize,
    pub search_seq: u64,
    pub chart_req_seq: u64,
    pub trade_req_seq: u64,
    pub is_loading_trades: bool,
    pub trade_loaded_at: HashMap<String, Instant>,
    pub last_cache_saved_at: Option<Instant>,
    pub panel_window: Option<AnyWindowHandle>,
    /// While the native panel is opening, the last requested visibility.
    #[cfg(target_os = "windows")]
    pub pending_panel_open: Option<bool>,
    pub main_window: Option<AnyWindowHandle>,
    pub main_window_opening: bool,
    pub open_tabs: Vec<String>,
    pub main_active_symbol: Option<String>,
    pub main_chart_period: KlinePeriod,
    pub main_filter: MarketFilter,
    pub main_show_ma: bool,
    pub main_show_vol: bool,
    pub main_show_crosshair: bool,
    #[allow(dead_code)]
    pub floating_pill_window: Option<AnyWindowHandle>,
    #[allow(dead_code)]
    pub floating_pill_opening: bool,
    pub v2_notice: Option<String>,
    pub autostart_error: Option<String>,
}

impl AppModel {
    pub fn new(
        watchlist: Vec<WatchlistItem>,
        settings: AppSettings,
        cached_quotes: Option<QuoteCache>,
        paths: AppPaths,
        runtime: tokio::runtime::Handle,
        providers: Arc<ProviderSuite>,
    ) -> Self {
        let engine = Arc::new(Mutex::new(providers.build_quote_engine(&settings)));
        let route = if settings.disclaimer_accepted {
            PanelRoute::List
        } else {
            PanelRoute::Disclaimer
        };
        let open_tabs: Vec<String> = watchlist.iter().take(3).map(|w| w.symbol.clone()).collect();
        let main_active_symbol = watchlist.first().map(|w| w.symbol.clone());
        let mut core = CoreState::new(watchlist, settings);
        if let Some(cache) = cached_quotes {
            let now_utc = Utc::now();
            let cal = TradingCalendar::shared();
            for mut q in cache.quotes {
                if core.contains_symbol(&q.symbol) {
                    q.state = cal.market_state(q.market, now_utc);
                    core.quotes.insert(q.symbol.clone(), q);
                }
            }
            if !core.quotes.is_empty() {
                core.last_updated_ts = Some(cache.saved_ts);
            }
        }

        Self {
            core,
            paths,
            runtime,
            providers,
            engine,
            flash_map: HashMap::new(),
            route,
            is_refreshing: false,
            is_loading_chart: false,
            chart_error: None,
            chart_loaded_at: HashMap::new(),
            search_results: Vec::new(),
            is_searching: false,
            search_error: None,
            rotate_index: 0,
            search_seq: 0,
            chart_req_seq: 0,
            trade_req_seq: 0,
            is_loading_trades: false,
            trade_loaded_at: HashMap::new(),
            last_cache_saved_at: None,
            panel_window: None,
            #[cfg(target_os = "windows")]
            pending_panel_open: None,
            main_window: None,
            main_window_opening: false,
            open_tabs,
            main_active_symbol,
            main_chart_period: KlinePeriod::Day,
            main_filter: MarketFilter::All,
            main_show_ma: true,
            main_show_vol: true,
            main_show_crosshair: true,
            floating_pill_window: None,
            floating_pill_opening: false,
            v2_notice: None,
            autostart_error: None,
        }
    }

    pub fn is_auto_poll_allowed(&self, now_utc: DateTime<Utc>) -> bool {
        let markets: Vec<_> = self.core.watchlist.iter().map(|w| w.market).collect();
        TradingCalendar::shared().is_auto_poll_allowed(&self.core.settings, &markets, now_utc)
    }

    pub fn save_quote_cache_now(&mut self, force: bool) {
        if self.core.quotes.is_empty() {
            return;
        }
        if !force
            && self
                .last_cache_saved_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return;
        }
        let saved_ts = self
            .core
            .last_updated_ts
            .unwrap_or_else(|| Utc::now().timestamp());
        let quotes: Vec<_> = self.core.quotes.values().cloned().collect();
        if let Err(err) = save_quote_cache(&self.paths, &quotes, saved_ts) {
            tracing::warn!(error = %err, "failed to save quote cache");
        } else {
            self.last_cache_saved_at = Some(Instant::now());
        }
    }

    pub fn apply_quote_fetch_result(
        &mut self,
        res: Result<Vec<Quote>, paneye_core::ProviderError>,
        active_source: Source,
        force_cache_save: bool,
    ) -> bool {
        self.core.active_source = active_source;
        let mut had_flashes = false;
        match res {
            Ok(quotes) => {
                let now_inst = Instant::now();
                let flashed = self.core.apply_quotes(quotes);
                for (sym, dir) in flashed {
                    self.flash_map.insert(sym, (dir, now_inst));
                    had_flashes = true;
                }
                self.core.last_updated_ts = Some(Utc::now().timestamp());
                self.core.last_error = None;
                self.core.offline = false;
                self.save_quote_cache_now(force_cache_save);
            }
            Err(err) => {
                self.core.last_error = Some(err.to_string());
                self.core.offline = true;
            }
        }
        had_flashes
    }

    pub fn sync_tray(cx: &mut App) {
        let (summary, display_mode) = {
            let model = cx.global::<AppModelGlobal>().model.read(cx);
            (
                format_menubar(&model.core, model.rotate_index),
                model.core.settings.display_mode.normalize_for_menubar(),
            )
        };
        if cx.has_global::<TrayGlobal>() {
            let controller = cx.global::<TrayGlobal>().controller.clone();
            let mut ctrl = controller.borrow_mut();
            ctrl.sync_summary(&summary, cx);
            ctrl.sync_display_mode(display_mode);
        }
        Self::sync_taskbar(cx);
    }

    pub fn sync_taskbar(cx: &mut App) {
        #[cfg(target_os = "windows")]
        {
            if !cx.has_global::<TaskbarGlobal>() {
                return;
            }
            let (enabled, render, config, pill_enabled) = {
                let model = cx.global::<AppModelGlobal>().model.read(cx);
                let s = &model.core.settings;
                (
                    s.taskbar_enabled,
                    paneye_core::format_taskbar(&model.core, model.rotate_index),
                    crate::windows::taskbar::TaskbarVisualConfig {
                        font_scale: s.taskbar_font_scale,
                        color_style: s.taskbar_color_style,
                        align: s.taskbar_align,
                        offset_px: s.taskbar_offset_px,
                    },
                    s.floating_pill_enabled,
                )
            };
            let tg = cx.global::<TaskbarGlobal>();
            let widget_rc = tg.widget.clone();
            let event_tx = tg.event_tx.clone();
            let mut slot = widget_rc.borrow_mut();
            if !enabled {
                if let Some(mut w) = slot.take() {
                    w.close();
                }
                return;
            }
            match slot.as_mut() {
                Some(w) => w.sync(render, config, pill_enabled),
                None => match crate::windows::taskbar::TaskbarWidget::new(
                    render,
                    config,
                    pill_enabled,
                    event_tx,
                ) {
                    Ok(w) => *slot = Some(w),
                    Err(err) => {
                        tracing::error!(error = %err, "failed to create Windows taskbar widget");
                    }
                },
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = cx;
        }
    }

    /// 只有 macOS 的「靠右复位」按钮会调用；Windows 的看盘位置由任务栏偏移决定。
    #[cfg(target_os = "macos")]
    pub fn reset_menubar_position(cx: &mut App) {
        if cx.has_global::<TrayGlobal>() {
            let controller = cx.global::<TrayGlobal>().controller.clone();
            controller.borrow_mut().reset_position_right();
        }
        Self::sync_tray(cx);
    }

    #[allow(dead_code)]
    pub fn refresh_tray_menu(cx: &mut App) {
        if cx.has_global::<TrayGlobal>() {
            let controller = cx.global::<TrayGlobal>().controller.clone();
            controller.borrow_mut().refresh_menu(cx);
        }
    }

    pub fn quit_app(cx: &mut App) {
        if cx.has_global::<AppModelGlobal>() {
            let model_entity = cx.global::<AppModelGlobal>().model.clone();
            let (panel_win, main_win, pill_win) = model_entity.update(cx, |m, _| {
                m.save_quote_cache_now(true);
                (m.panel_window, m.main_window, m.floating_pill_window)
            });
            let active_windows = cx.windows();
            for handle in [panel_win, main_win, pill_win].into_iter().flatten() {
                if active_windows.contains(&handle) {
                    let _ = handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
            }
        }
        if cx.has_global::<TrayGlobal>() {
            let controller = cx.global::<TrayGlobal>().controller.clone();
            controller.borrow_mut().close(cx);
        }
        #[cfg(target_os = "windows")]
        if cx.has_global::<TaskbarGlobal>() {
            let widget_rc = cx.global::<TaskbarGlobal>().widget.clone();
            if let Some(mut w) = widget_rc.borrow_mut().take() {
                w.close();
            }
        }
        cx.quit();
    }

    pub fn prune_flashes(&mut self) -> bool {
        let now = Instant::now();
        let before = self.flash_map.len();
        self.flash_map
            .retain(|_, (_, at)| now.duration_since(*at) < Duration::from_millis(450));
        before != self.flash_map.len()
    }

    pub fn refresh_now(&mut self, cx: &mut Context<Self>) {
        if self.is_refreshing {
            return;
        }
        let symbols = self.core.symbols();
        if symbols.is_empty() {
            return;
        }
        self.is_refreshing = true;
        cx.notify();

        let engine = self.engine.clone();
        let runtime = self.runtime.clone();

        cx.spawn(async move |this, cx| {
            let (tx, rx) = oneshot::channel();
            runtime.spawn(async move {
                let mut guard = engine.lock().await;
                let res = guard.fetch_batch(&symbols, Utc::now()).await;
                let active = guard.active_source();
                let _ = tx.send((res, active));
            });

            let Ok((res, active_source)) = rx.await else {
                let _ = this.update(cx, |model, cx| {
                    model.is_refreshing = false;
                    cx.notify();
                });
                return;
            };

            let had_flashes = this
                .update(cx, |model, cx| {
                    model.is_refreshing = false;
                    let flashed_any = model.apply_quote_fetch_result(res, active_source, true);
                    cx.notify();
                    flashed_any
                })
                .unwrap_or(false);

            cx.update(Self::sync_tray);

            if had_flashes {
                cx.background_executor()
                    .timer(Duration::from_millis(480))
                    .await;
                let _ = this.update(cx, |model, cx| {
                    if model.prune_flashes() {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn open_detail(&mut self, symbol: String, cx: &mut Context<Self>) {
        self.core.selected_symbol = Some(symbol.clone());
        self.route = PanelRoute::Detail(symbol.clone());
        let period = self.core.chart_period;
        self.load_chart_for(symbol, period, false, cx);
        cx.notify();
    }

    pub fn set_chart_period(&mut self, period: KlinePeriod, cx: &mut Context<Self>) {
        self.core.chart_period = period;
        if let PanelRoute::Detail(sym) = &self.route {
            let symbol = sym.clone();
            self.load_chart_for(symbol, period, false, cx);
        }
        cx.notify();
    }

    pub fn load_chart_for(
        &mut self,
        symbol: String,
        period: KlinePeriod,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let ttl = if period == KlinePeriod::Minute {
            Duration::from_secs(25)
        } else {
            Duration::from_secs(300)
        };
        let key = (symbol.clone(), period);
        if !force
            && let Some(loaded_at) = self.chart_loaded_at.get(&key)
            && loaded_at.elapsed() < ttl
            && self.core.chart_cache.contains_key(&key)
        {
            self.is_loading_chart = false;
            self.chart_error = None;
            return;
        }

        self.chart_req_seq = self.chart_req_seq.wrapping_add(1);
        let req_seq = self.chart_req_seq;
        self.is_loading_chart = true;
        self.chart_error = None;
        cx.notify();

        let primary_chart = self.providers.chart_provider(self.core.active_source);
        let fallback_chart = self.providers.tencent.clone();
        let runtime = self.runtime.clone();

        cx.spawn(async move |this, cx| {
            let sym_req = symbol.clone();
            let (tx, rx) = oneshot::channel();
            runtime.spawn(async move {
                let res: Result<ChartData, paneye_core::ProviderError> = match period {
                    KlinePeriod::Minute => {
                        match primary_chart.fetch_minute(&sym_req).await {
                            Ok((prev, pts)) => Ok(ChartData::Minute {
                                prev_close: prev,
                                points: pts,
                            }),
                            Err(e) if primary_chart.source() != Source::Tencent => {
                                match fallback_chart.fetch_minute(&sym_req).await {
                                    Ok((prev, pts)) => Ok(ChartData::Minute {
                                        prev_close: prev,
                                        points: pts,
                                    }),
                                    Err(_) => Err(e),
                                }
                            }
                            Err(e) => Err(e),
                        }
                    }
                    _ => match primary_chart.fetch_kline(&sym_req, period, 70).await {
                        Ok(candles) => Ok(ChartData::Candles(candles)),
                        Err(e) if primary_chart.source() != Source::Tencent => {
                            match fallback_chart.fetch_kline(&sym_req, period, 70).await {
                                Ok(candles) => Ok(ChartData::Candles(candles)),
                                Err(_) => Err(e),
                            }
                        }
                        Err(e) => Err(e),
                    },
                };
                let _ = tx.send(res);
            });

            let Ok(res) = rx.await else {
                let _ = this.update(cx, |model, cx| {
                    if model.chart_req_seq == req_seq {
                        model.is_loading_chart = false;
                        cx.notify();
                    }
                });
                return;
            };

            let _ = this.update(cx, |model, cx| {
                let is_current = model.chart_req_seq == req_seq;
                if is_current {
                    model.is_loading_chart = false;
                }
                match res {
                    Ok(data) => {
                        if let ChartData::Minute { points, .. } = &data {
                            model.core.seed_sparkline_from_minute(&symbol, points);
                        }
                        model.core.chart_cache.insert((symbol, period), data);
                        model.chart_loaded_at.insert(key, Instant::now());
                        if is_current {
                            model.chart_error = None;
                        }
                    }
                    Err(err) if is_current => {
                        model.chart_error = Some(err.to_string());
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_trades_for(&mut self, symbol: String, force: bool, cx: &mut Context<Self>) {
        let ttl = if self.is_auto_poll_allowed(Utc::now()) {
            Duration::from_secs(6)
        } else {
            Duration::from_secs(60)
        };
        if !force
            && let Some(loaded_at) = self.trade_loaded_at.get(&symbol)
            && loaded_at.elapsed() < ttl
            && self.core.trade_cache.contains_key(&symbol)
        {
            self.is_loading_trades = false;
            return;
        }

        self.trade_req_seq = self.trade_req_seq.wrapping_add(1);
        let req_seq = self.trade_req_seq;
        self.is_loading_trades = true;
        cx.notify();

        let providers = self.providers.clone();
        let runtime = self.runtime.clone();
        let sym_req = symbol.clone();

        cx.spawn(async move |this, cx| {
            let (tx, rx) = oneshot::channel();
            runtime.spawn(async move {
                let res = providers.fetch_trades(&sym_req, 30).await;
                let _ = tx.send(res);
            });

            let Ok(res) = rx.await else {
                let _ = this.update(cx, |model, cx| {
                    if model.trade_req_seq == req_seq {
                        model.is_loading_trades = false;
                        cx.notify();
                    }
                });
                return;
            };

            let _ = this.update(cx, |model, cx| {
                if model.trade_req_seq == req_seq {
                    model.is_loading_trades = false;
                }
                if let Ok(trades) = res
                    && !trades.is_empty()
                {
                    model.trade_loaded_at.insert(symbol.clone(), Instant::now());
                    model.core.trade_cache.insert(symbol, trades);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_main_stock(&mut self, symbol: String, cx: &mut Context<Self>) {
        self.main_active_symbol = Some(symbol.clone());
        if !self.open_tabs.contains(&symbol) {
            if self.open_tabs.len() >= 8
                && let Some(pos) = self.open_tabs.iter().position(|s| s != &symbol)
            {
                self.open_tabs.remove(pos);
            }
            self.open_tabs.push(symbol.clone());
        }
        let period = self.main_chart_period;
        self.load_chart_for(symbol.clone(), period, false, cx);
        self.load_trades_for(symbol, false, cx);
        cx.notify();
    }

    pub fn close_main_tab(&mut self, symbol: &str, cx: &mut Context<Self>) {
        if self.open_tabs.len() <= 1 {
            return;
        }
        let Some(pos) = self.open_tabs.iter().position(|s| s == symbol) else {
            return;
        };
        self.open_tabs.remove(pos);
        if self.main_active_symbol.as_deref() == Some(symbol) {
            let next_idx = pos.min(self.open_tabs.len().saturating_sub(1));
            if let Some(next_sym) = self.open_tabs.get(next_idx).cloned() {
                self.main_active_symbol = Some(next_sym.clone());
                let period = self.main_chart_period;
                self.load_chart_for(next_sym.clone(), period, false, cx);
                self.load_trades_for(next_sym, false, cx);
            }
        }
        cx.notify();
    }

    pub fn set_main_chart_period(&mut self, period: KlinePeriod, cx: &mut Context<Self>) {
        self.main_chart_period = period;
        if let Some(sym) = self.main_active_symbol.clone() {
            self.load_chart_for(sym, period, false, cx);
        }
        cx.notify();
    }

    pub fn set_main_filter(&mut self, filter: MarketFilter, cx: &mut Context<Self>) {
        self.main_filter = filter;
        cx.notify();
    }

    pub fn toggle_main_ma(&mut self, cx: &mut Context<Self>) {
        self.main_show_ma = !self.main_show_ma;
        cx.notify();
    }

    pub fn toggle_main_vol(&mut self, cx: &mut Context<Self>) {
        self.main_show_vol = !self.main_show_vol;
        cx.notify();
    }

    pub fn toggle_main_crosshair(&mut self, cx: &mut Context<Self>) {
        self.main_show_crosshair = !self.main_show_crosshair;
        cx.notify();
    }

    pub fn search_stocks(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_seq = self.search_seq.wrapping_add(1);
        let req_seq = self.search_seq;
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() {
            self.search_results.clear();
            self.is_searching = false;
            self.search_error = None;
            cx.notify();
            return;
        }

        self.is_searching = true;
        self.search_error = None;
        cx.notify();

        let providers = self.providers.clone();
        let runtime = self.runtime.clone();

        cx.spawn(async move |this, cx| {
            // Debounce typing to prevent spamming search APIs on every keystroke.
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let still_current = this
                .read_with(cx, |m, _| m.search_seq == req_seq)
                .unwrap_or(false);
            if !still_current {
                return;
            }

            let q_clone = trimmed.clone();
            let (tx, rx) = oneshot::channel();
            runtime.spawn(async move {
                let mut res = providers.search(&q_clone).await;
                if let Ok(list) = &mut res
                    && list.is_empty()
                    && let Some(sym) = paneye_core::normalize_symbol(&q_clone)
                {
                    list.push(SearchResult {
                        market: paneye_core::infer_market(&sym),
                        symbol: sym.clone(),
                        name: paneye_core::display_code(&sym),
                        source: Source::Tencent,
                    });
                }
                let _ = tx.send(res);
            });

            let Ok(res) = rx.await else {
                let _ = this.update(cx, |model, cx| {
                    if model.search_seq == req_seq {
                        model.is_searching = false;
                        cx.notify();
                    }
                });
                return;
            };

            let _ = this.update(cx, |model, cx| {
                if model.search_seq != req_seq {
                    return;
                }
                model.is_searching = false;
                match res {
                    Ok(list) => {
                        model.search_results = list;
                        model.search_error = None;
                    }
                    Err(err) => {
                        if let Some(sym) = paneye_core::normalize_symbol(&trimmed) {
                            model.search_results = vec![SearchResult {
                                market: paneye_core::infer_market(&sym),
                                symbol: sym.clone(),
                                name: paneye_core::display_code(&sym),
                                source: Source::Tencent,
                            }];
                            model.search_error = None;
                        } else {
                            model.search_results.clear();
                            model.search_error = Some(err.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn add_stock(
        &mut self,
        symbol: String,
        name: String,
        market: Market,
        cx: &mut Context<Self>,
    ) {
        let item = WatchlistItem {
            symbol,
            name,
            market,
        };
        if self.core.add_watchlist_item(item) {
            if let Err(err) = save_watchlist(&self.paths, &self.core.watchlist) {
                tracing::error!(error = %err, "failed to save watchlist");
            }
            self.refresh_now(cx);
            cx.notify();
        }
    }

    pub fn remove_stock(&mut self, symbol: &str, cx: &mut Context<Self>) {
        if self.core.remove_watchlist_item(symbol) {
            let mut settings_dirty = false;
            if self.core.settings.locked_symbol.as_deref() == Some(symbol) {
                self.core.settings.locked_symbol = None;
                settings_dirty = true;
            }
            let before_pinned = self.core.settings.taskbar_pinned_symbols.len();
            self.core
                .settings
                .taskbar_pinned_symbols
                .retain(|s| s != symbol);
            if self.core.settings.taskbar_pinned_symbols.len() != before_pinned {
                settings_dirty = true;
            }
            if settings_dirty {
                let _ = save_settings(&self.paths, &self.core.settings);
            }
            if let Err(err) = save_watchlist(&self.paths, &self.core.watchlist) {
                tracing::error!(error = %err, "failed to save watchlist");
            }
            if matches!(&self.route, PanelRoute::Detail(s) if s == symbol) {
                self.route = PanelRoute::List;
            }
            if self.open_tabs.len() > 1 || self.core.watchlist.is_empty() {
                self.open_tabs.retain(|s| s != symbol);
            }
            if self.main_active_symbol.as_deref() == Some(symbol) {
                let next_sym = self
                    .open_tabs
                    .first()
                    .cloned()
                    .or_else(|| self.core.watchlist.first().map(|w| w.symbol.clone()));
                self.main_active_symbol = next_sym.clone();
                if let Some(sym) = next_sym {
                    if !self.open_tabs.contains(&sym) {
                        self.open_tabs.push(sym.clone());
                    }
                    let period = self.main_chart_period;
                    self.load_chart_for(sym.clone(), period, false, cx);
                    self.load_trades_for(sym, false, cx);
                }
            }
            cx.notify();
        }
    }

    pub fn accept_disclaimer(&mut self, cx: &mut Context<Self>) {
        self.core.settings.disclaimer_accepted = true;
        let _ = save_settings(&self.paths, &self.core.settings);
        self.route = PanelRoute::List;
        cx.notify();
    }

    pub fn set_display_mode(&mut self, mode: DisplayMode, cx: &mut Context<Self>) {
        self.core.settings.display_mode = mode;
        if mode == DisplayMode::Single && self.core.settings.locked_symbol.is_none() {
            self.core.settings.locked_symbol = self
                .core
                .watchlist
                .first()
                .map(|w| w.symbol.clone());
        }
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_locked_symbol(&mut self, symbol: String, cx: &mut Context<Self>) {
        self.core.settings.locked_symbol = Some(symbol);
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_rotate_interval(&mut self, secs: u64, cx: &mut Context<Self>) {
        self.core.settings.rotate_interval_secs = secs;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_poll_interval(&mut self, secs: u64, cx: &mut Context<Self>) {
        self.core.settings.poll_interval_secs = secs;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_sort_mode(&mut self, mode: SortMode, cx: &mut Context<Self>) {
        self.core.settings.sort_mode = mode;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn reorder_stock(&mut self, from_symbol: &str, to_symbol: &str, cx: &mut Context<Self>) {
        if from_symbol == to_symbol {
            return;
        }
        let mut changed = false;
        if self.core.settings.sort_mode != SortMode::Manual {
            self.core.materialize_sorted_watchlist();
            self.core.settings.sort_mode = SortMode::Manual;
            let _ = save_settings(&self.paths, &self.core.settings);
            changed = true;
        }
        if self.core.move_watchlist_item(from_symbol, to_symbol) {
            if let Err(err) = save_watchlist(&self.paths, &self.core.watchlist) {
                tracing::error!(error = %err, "failed to save watchlist");
            }
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub fn set_primary_source(&mut self, source: Source, cx: &mut Context<Self>) {
        self.core.settings.primary_source = source;
        if self.core.settings.backup_source == source {
            self.core.settings.backup_source = match source {
                Source::Tencent => Source::Sina,
                Source::Sina | Source::Eastmoney => Source::Tencent,
            };
        }
        self.core.active_source = source;
        let _ = save_settings(&self.paths, &self.core.settings);

        let engine = self.engine.clone();
        let backup = self.core.settings.backup_source;
        self.runtime.spawn(async move {
            let mut guard = engine.lock().await;
            guard.set_sources(source, backup);
        });
        if self.is_auto_poll_allowed(Utc::now()) {
            self.refresh_now(cx);
        }
        cx.notify();
    }

    pub fn set_backup_source(&mut self, source: Source, cx: &mut Context<Self>) {
        if source == self.core.settings.primary_source {
            return;
        }
        self.core.settings.backup_source = source;
        let _ = save_settings(&self.paths, &self.core.settings);

        let engine = self.engine.clone();
        let primary = self.core.settings.primary_source;
        self.runtime.spawn(async move {
            let mut guard = engine.lock().await;
            guard.set_sources(primary, source);
        });
        cx.notify();
    }

    pub fn set_theme(&mut self, pref: ThemePreference, cx: &mut Context<Self>) {
        self.core.settings.theme = pref;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        // Derive the next state from the real OS state (registry / plist),
        // not from settings.json, which may be stale after an installer
        // default or a Windows Task Manager toggle.
        let next = !is_autostart_enabled(&self.paths);
        let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("paneye-app"));
        match set_autostart(&self.paths, next, &exe) {
            Ok(()) => {
                self.autostart_error = None;
            }
            Err(err) => {
                self.autostart_error = Some(err.to_string());
            }
        }
        // Always mirror the real registry/plist state, even if the write
        // failed halfway through.
        self.core.settings.autostart = is_autostart_enabled(&self.paths);
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_poll_window_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.poll_window_enabled = enabled;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_poll_weekdays_only(&mut self, weekdays_only: bool, cx: &mut Context<Self>) {
        self.core.settings.poll_weekdays_only = weekdays_only;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    pub fn set_poll_window_minutes(&mut self, start: u16, end: u16, cx: &mut Context<Self>) {
        let s = start.min(1425);
        let e = end.clamp(s + 15, 1440);
        self.core.settings.poll_start_minute = s;
        self.core.settings.poll_end_minute = e;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn set_floating_pill_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.floating_pill_enabled = enabled;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn set_floating_pill_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        self.core.settings.floating_pill_compact = compact;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn set_floating_pill_opacity(&mut self, opacity: u8, cx: &mut Context<Self>) {
        self.core.settings.floating_pill_opacity = opacity.clamp(70, 100);
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn set_floating_pill_pos(&mut self, pos: Option<(i32, i32)>, cx: &mut Context<Self>) {
        if let (Some((nx, ny)), Some((ox, oy))) = (pos, self.core.settings.floating_pill_pos)
            && (nx - ox).abs() < 2
            && (ny - oy).abs() < 2
        {
            return;
        }
        if self.core.settings.floating_pill_pos == pos {
            return;
        }
        self.core.settings.floating_pill_pos = pos;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.taskbar_enabled = enabled;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_source_mode(
        &mut self,
        mode: paneye_core::TaskbarSourceMode,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_source_mode = mode;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_slot_count(&mut self, count: u8, cx: &mut Context<Self>) {
        self.core.settings.taskbar_slot_count = count.clamp(2, 4);
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_multi_pick(
        &mut self,
        pick: paneye_core::TaskbarMultiPick,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_multi_pick = pick;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_multi_rotate(&mut self, rotate: bool, cx: &mut Context<Self>) {
        self.core.settings.taskbar_multi_rotate = rotate;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn toggle_taskbar_pinned_symbol(&mut self, symbol: String, cx: &mut Context<Self>) {
        let limit = (self.core.settings.taskbar_slot_count as usize).clamp(2, 4);
        let pinned = &mut self.core.settings.taskbar_pinned_symbols;
        if let Some(pos) = pinned.iter().position(|s| s == &symbol) {
            pinned.remove(pos);
        } else {
            while pinned.len() >= limit {
                pinned.remove(0);
            }
            pinned.push(symbol);
        }
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_layout(
        &mut self,
        layout: paneye_core::TaskbarLayout,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_layout = layout;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_font_scale(
        &mut self,
        scale: paneye_core::TaskbarFontScale,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_font_scale = scale;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_color_style(
        &mut self,
        style: paneye_core::TaskbarColorStyle,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_color_style = style;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_name_style(
        &mut self,
        style: paneye_core::TaskbarNameStyle,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.taskbar_name_style = style;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn toggle_taskbar_field(&mut self, field: TaskbarField, cx: &mut Context<Self>) {
        let current = match field {
            TaskbarField::Name => self.core.settings.taskbar_show_name,
            TaskbarField::Price => self.core.settings.taskbar_show_price,
            TaskbarField::Pct => self.core.settings.taskbar_show_pct,
            TaskbarField::Chg => self.core.settings.taskbar_show_chg,
            TaskbarField::Arrow => self.core.settings.taskbar_show_arrow,
        };
        if current && self.core.settings.taskbar_enabled_field_count() <= 1 {
            return;
        }
        let target = match field {
            TaskbarField::Name => &mut self.core.settings.taskbar_show_name,
            TaskbarField::Price => &mut self.core.settings.taskbar_show_price,
            TaskbarField::Pct => &mut self.core.settings.taskbar_show_pct,
            TaskbarField::Chg => &mut self.core.settings.taskbar_show_chg,
            TaskbarField::Arrow => &mut self.core.settings.taskbar_show_arrow,
        };
        *target = !current;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn set_taskbar_align(
        &mut self,
        align: paneye_core::TaskbarAlign,
        cx: &mut Context<Self>,
    ) {
        if self.core.settings.taskbar_align == align {
            return;
        }
        self.core.settings.taskbar_align = align;
        self.core.settings.taskbar_offset_px = 0;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    /// 直接把看盘的水平偏移设为某个值（拖动结束或"重置水平偏移"时用）。
    pub fn set_taskbar_offset_px(&mut self, offset: i32, cx: &mut Context<Self>) {
        let offset = offset.clamp(-3000, 3000);
        if self.core.settings.taskbar_offset_px == offset {
            return;
        }
        self.core.settings.taskbar_offset_px = offset;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn nudge_taskbar_offset_px(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.core.settings.taskbar_offset_px =
            (self.core.settings.taskbar_offset_px + delta).clamp(-3000, 3000);
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub fn reset_taskbar_offset_px(&mut self, cx: &mut Context<Self>) {
        if self.core.settings.taskbar_offset_px == 0 {
            return;
        }
        self.core.settings.taskbar_offset_px = 0;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }
}
