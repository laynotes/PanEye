use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::Utc;
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Global};
use paneye_core::{
    AppSettings, ChartData, ChartProvider, CoreState, DisplayMode, FlashDirection, KlinePeriod,
    Market, QuoteEngine, SearchResult, SortMode, Source, ThemePreference, WatchlistItem,
};
use paneye_providers::ProviderSuite;
use paneye_store::{AppPaths, save_settings, save_watchlist, set_autostart};
use tokio::sync::{Mutex, oneshot};

use crate::tray_controller::TrayController;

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
    pub menubar_fit_tier: u8,
    pub panel_window: Option<AnyWindowHandle>,
    /// While the native panel is opening, the last requested visibility.
    #[cfg(target_os = "windows")]
    pub pending_panel_open: Option<bool>,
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
        let core = CoreState::new(watchlist, settings);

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
            menubar_fit_tier: 0,
            panel_window: None,
            #[cfg(target_os = "windows")]
            pending_panel_open: None,
            floating_pill_window: None,
            floating_pill_opening: false,
            v2_notice: None,
            autostart_error: None,
        }
    }

    pub fn sync_tray(cx: &mut App) {
        let (core, rotate_idx, fit_tier) = {
            let model = cx.global::<AppModelGlobal>().model.read(cx);
            (model.core.clone(), model.rotate_index, model.menubar_fit_tier)
        };
        if cx.has_global::<TrayGlobal>() {
            let controller = cx.global::<TrayGlobal>().controller.clone();
            controller
                .borrow_mut()
                .sync_from_state(&core, rotate_idx, fit_tier, cx);
        }
    }

    pub fn reset_menubar_position(cx: &mut App) {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        model_entity.update(cx, |m, cx| {
            m.menubar_fit_tier = 0;
            cx.notify();
        });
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
            let (panel_win, pill_win) = {
                let m = model_entity.read(cx);
                (m.panel_window, m.floating_pill_window)
            };
            let active_windows = cx.windows();
            if let Some(handle) = panel_win {
                if active_windows.contains(&handle) {
                    let _ = handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
            }
            if let Some(handle) = pill_win {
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
                return;
            };

            let had_flashes = this
                .update(cx, |model, cx| {
                    model.is_refreshing = false;
                    model.core.active_source = active_source;
                    let mut flashed_any = false;
                    match res {
                        Ok(quotes) => {
                            let now_inst = Instant::now();
                            let flashed = model.core.apply_quotes(quotes);
                            for (sym, dir) in flashed {
                                model.flash_map.insert(sym, (dir, now_inst));
                                flashed_any = true;
                            }
                            model.core.last_updated_ts = Some(Utc::now().timestamp());
                            model.core.last_error = None;
                            model.core.offline = false;
                        }
                        Err(err) => {
                            model.core.last_error = Some(err.to_string());
                            model.core.offline = true;
                        }
                    }
                    cx.notify();
                    flashed_any
                })
                .unwrap_or(false);

            let _ = cx.update(Self::sync_tray);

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
        if !force {
            if let Some(loaded_at) = self.chart_loaded_at.get(&key) {
                if loaded_at.elapsed() < ttl && self.core.chart_cache.contains_key(&key) {
                    self.is_loading_chart = false;
                    self.chart_error = None;
                    return;
                }
            }
        }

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
                    _ => match primary_chart.fetch_kline(&sym_req, period, 48).await {
                        Ok(candles) => Ok(ChartData::Candles(candles)),
                        Err(e) if primary_chart.source() != Source::Tencent => {
                            match fallback_chart.fetch_kline(&sym_req, period, 48).await {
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
                return;
            };

            let _ = this.update(cx, |model, cx| {
                model.is_loading_chart = false;
                match res {
                    Ok(data) => {
                        if let ChartData::Minute { points, .. } = &data {
                            model.core.seed_sparkline_from_minute(&symbol, points);
                        }
                        model.core.chart_cache.insert((symbol, period), data);
                        model.chart_loaded_at.insert(key, Instant::now());
                        model.chart_error = None;
                    }
                    Err(err) => {
                        model.chart_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn search_stocks(&mut self, query: String, cx: &mut Context<Self>) {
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
            let q_clone = trimmed.clone();
            let (tx, rx) = oneshot::channel();
            runtime.spawn(async move {
                let mut res = providers.search(&q_clone).await;
                if let Ok(list) = &mut res {
                    if list.is_empty() {
                        if let Some(sym) = paneye_core::normalize_symbol(&q_clone) {
                            list.push(SearchResult {
                                market: paneye_core::infer_market(&sym),
                                symbol: sym.clone(),
                                name: paneye_core::display_code(&sym),
                                source: Source::Tencent,
                            });
                        }
                    }
                }
                let _ = tx.send(res);
            });

            let Ok(res) = rx.await else {
                return;
            };

            let _ = this.update(cx, |model, cx| {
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
            if self.core.settings.locked_symbol.as_deref() == Some(symbol) {
                self.core.settings.locked_symbol = None;
                let _ = save_settings(&self.paths, &self.core.settings);
            }
            if let Err(err) = save_watchlist(&self.paths, &self.core.watchlist) {
                tracing::error!(error = %err, "failed to save watchlist");
            }
            if matches!(&self.route, PanelRoute::Detail(s) if s == symbol) {
                self.route = PanelRoute::List;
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
        self.menubar_fit_tier = 0;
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
        self.refresh_now(cx);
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
        let next = !self.core.settings.autostart;
        let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("paneye-app"));
        match set_autostart(&self.paths, next, &exe) {
            Ok(()) => {
                self.core.settings.autostart = next;
                self.autostart_error = None;
                let _ = save_settings(&self.paths, &self.core.settings);
            }
            Err(err) => {
                self.autostart_error = Some(err.to_string());
            }
        }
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
        if let (Some((nx, ny)), Some((ox, oy))) = (pos, self.core.settings.floating_pill_pos) {
            if (nx - ox).abs() < 2 && (ny - oy).abs() < 2 {
                return;
            }
        }
        if self.core.settings.floating_pill_pos == pos {
            return;
        }
        self.core.settings.floating_pill_pos = pos;
        let _ = save_settings(&self.paths, &self.core.settings);
        cx.notify();
    }
}
