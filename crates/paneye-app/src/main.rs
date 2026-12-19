#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(target_os = "macos")]
mod macos;
mod platform;
mod state;
mod theme;
mod tray_controller;
mod views;
mod window_manager;
#[cfg(target_os = "windows")]
mod windows;

use std::{
    borrow::Cow,
    cell::RefCell,
    fs::{self, OpenOptions},
    io::Write,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use chrono::Utc;
#[cfg(target_os = "macos")]
use gpui_kit::ActivationPolicy;
use gpui_kit::{App, AppContext, AssetSource, QuitMode, Result as GpuiResult, SharedString};
#[cfg(target_os = "windows")]
use paneye_core::{TaskbarMultiPick, TaskbarSourceMode};
use paneye_core::{
    AppSettings, CoreState, DisplayMode, KlinePeriod, TradingCalendar, display_code, fmt_pct,
    fmt_price, format_menubar,
};
use paneye_providers::ProviderSuite;
use paneye_store::{
    AppPaths, default_watchlist, is_autostart_enabled, load_quote_cache, load_settings,
    load_watchlist, save_settings,
};
use tokio::sync::oneshot;

#[cfg(target_os = "macos")]
use crate::macos::status_bar::MacStatusEvent;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::state::PanelRoute;
#[cfg(target_os = "windows")]
use crate::{state::TaskbarGlobal, windows::taskbar::TaskbarEvent};
use crate::{
    state::{AppModel, AppModelGlobal, TrayGlobal},
    tray_controller::TrayController,
};

const PANEYE_ICON_ASSET_PATH: &str = "brand/paneye-icon.png";
static PANEYE_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/paneye-icon-1024.png");

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [Crosshair, GripVertical, ArrowUpDown, ArrowUp, ArrowDown]
);

struct PanEyeAssets;

impl AssetSource for PanEyeAssets {
    fn load(&self, path: &str) -> GpuiResult<Option<Cow<'static, [u8]>>> {
        if path == PANEYE_ICON_ASSET_PATH {
            return Ok(Some(Cow::Borrowed(PANEYE_ICON_PNG)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> GpuiResult<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        if PANEYE_ICON_ASSET_PATH.starts_with(path) {
            paths.push(PANEYE_ICON_ASSET_PATH.into());
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

fn install_panic_hook(paths: &AppPaths) {
    let logs_dir = paths.logs_dir.clone();
    std::panic::set_hook(Box::new(move |info| {
        let _ = fs::create_dir_all(&logs_dir);
        let log_path = logs_dir.join("panic.log");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
            let now = Utc::now().to_rfc3339();
            let _ = writeln!(f, "[{now}] PANIC: {info}");
        }
        eprintln!("PanEye panic: {info}");
    }));
}

fn run_check_quotes() -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    rt.block_on(async {
        let watchlist = default_watchlist();
        let settings = AppSettings::default();
        let providers = ProviderSuite::new();
        let mut engine = providers.build_quote_engine(&settings);
        let symbols: Vec<String> = watchlist.iter().map(|w| w.symbol.clone()).collect();

        println!("=== Batch Quotes ({:?}) ===", engine.active_source());
        let quotes = engine.fetch_batch(&symbols, Utc::now()).await?;
        let mut core = CoreState::new(watchlist, settings);
        core.apply_quotes(quotes.clone());

        for q in &quotes {
            println!(
                "{:<10} {:<10} price={:>9}  pct={:>8}  vol={:.0}  amt={:.0}  state={}  src={}",
                display_code(&q.symbol),
                q.name,
                fmt_price(q.price, q.market),
                fmt_pct(q.pct_change()),
                q.volume,
                q.amount,
                q.state.label_zh(),
                q.source.label_zh(),
            );
        }

        println!("\n=== Menubar Display Modes ===");
        for mode in DisplayMode::UI_MODES {
            core.settings.display_mode = mode;
            let summary = format_menubar(&core, 1);
            println!("{:<10} -> {}", mode.label_zh(), summary.title);
        }

        let chart_p = providers.chart_provider(engine.active_source());
        let (prev, min_pts) = chart_p.fetch_minute("sh600519").await?;
        let day_candles = chart_p.fetch_kline("sh600519", KlinePeriod::Day, 10).await?;
        let hk_m5 = chart_p.fetch_kline("hk00700", KlinePeriod::Min5, 10).await?;
        let search_res = providers.search("腾讯").await?;

        println!("\n=== Charts & Search Smoke ===");
        println!("sh600519 minute points: {} (prev_close={:.2})", min_pts.len(), prev);
        println!("sh600519 day candles:   {}", day_candles.len());
        println!("hk00700 5min candles:   {} (via 1m fallback/kline)", hk_m5.len());
        println!("search '腾讯' results:  {}", search_res.len());

        Ok(())
    })
}

fn spawn_quote_poller(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let (model_entity, allowed, symbols, poll_secs, runtime, engine) = cx.update(|cx| {
                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                let m = model_entity.read(cx);
                let allowed = m.is_auto_poll_allowed(Utc::now());
                (
                    model_entity.clone(),
                    allowed,
                    m.core.symbols(),
                    m.core.settings.poll_interval_secs,
                    m.runtime.clone(),
                    m.engine.clone(),
                )
            });

            if !allowed {
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;
                continue;
            }

            let mut sleep_secs = poll_secs.max(2);
            if !symbols.is_empty() {
                let (tx, rx) = oneshot::channel();
                runtime.spawn(async move {
                    let mut guard = engine.lock().await;
                    let res = guard.fetch_batch(&symbols, Utc::now()).await;
                    let active = guard.active_source();
                    let backoff = guard.current_backoff_secs();
                    let _ = tx.send((res, active, backoff));
                });

                if let Ok((res, active_source, backoff)) = rx.await {
                    let (had_flashes, active_main_sym, recommended_secs) = cx.update(|cx| {
                        let res = model_entity.update(cx, |m, cx| {
                            let had_flashes =
                                m.apply_quote_fetch_result(res, active_source, false);
                            let main_sym = if m.main_window.is_some() {
                                m.main_active_symbol.clone()
                            } else {
                                None
                            };
                            let markets: Vec<_> =
                                m.core.watchlist.iter().map(|w| w.market).collect();
                            let cal = TradingCalendar::shared();
                            let overall = cal.overall_state(&markets, Utc::now());
                            let rec = cal.recommended_poll_secs(
                                m.core.settings.poll_interval_secs,
                                overall,
                            );
                            cx.notify();
                            (had_flashes, main_sym, if backoff > 0 { backoff } else { rec })
                        });
                        AppModel::sync_tray(cx);
                        res
                    });

                    if let Some(sym) = active_main_sym {
                        cx.update(|cx| {
                            model_entity.update(cx, |m, cx| {
                                m.load_trades_for(sym, false, cx);
                            });
                        });
                    }

                    sleep_secs = recommended_secs;

                    if had_flashes {
                        cx.background_executor()
                            .timer(Duration::from_millis(480))
                            .await;
                        cx.update(|cx| {
                            model_entity.update(cx, |m, cx| {
                                if m.prune_flashes() {
                                    cx.notify();
                                }
                            });
                        });
                        sleep_secs = sleep_secs.saturating_sub(1).max(1);
                    }
                }
            }

            cx.background_executor()
                .timer(Duration::from_secs(sleep_secs))
                .await;
        }
    })
    .detach();
}

fn spawn_menubar_monitor(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut ticks = 0_u64;
        loop {
            cx.background_executor()
                .timer(Duration::from_secs(1))
                .await;
            ticks = ticks.wrapping_add(1);

            cx.update(|cx| {
                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                let need_sync = model_entity.update(cx, |m, cx| {
                    let should_rotate = m.core.settings.display_mode.normalize_for_menubar()
                        == DisplayMode::Rotate
                        || {
                            #[cfg(target_os = "windows")]
                            {
                                let s = &m.core.settings;
                                s.taskbar_enabled
                                    && s.taskbar_source_mode == TaskbarSourceMode::MultiStock
                                    && s.taskbar_multi_pick == TaskbarMultiPick::WatchlistOrder
                                    && s.taskbar_multi_rotate
                            }
                            #[cfg(not(target_os = "windows"))]
                            {
                                false
                            }
                        };
                    if should_rotate {
                        let interval = m.core.settings.rotate_interval_secs.max(2);
                        if ticks.is_multiple_of(interval) {
                            m.rotate_index = m.rotate_index.wrapping_add(1);
                            cx.notify();
                            return true;
                        }
                    }
                    false
                });

                if need_sync {
                    AppModel::sync_tray(cx);
                }
            });
        }
    })
    .detach();
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "paneye=info".into()),
        )
        .init();

    if std::env::args().any(|arg| arg == "--check-quotes") {
        if let Err(err) = run_check_quotes() {
            eprintln!("check-quotes failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let paths = AppPaths::default_for_os();
    install_panic_hook(&paths);

    let settings_existed = paths.settings_path().exists();
    let watchlist = load_watchlist(&paths).unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load watchlist; using defaults");
        default_watchlist()
    });
    let mut settings = load_settings(&paths).unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load settings; using defaults");
        AppSettings::default()
    });
    settings.display_mode = settings.display_mode.normalize_for_menubar();
    // settings.json can be out of sync with the real OS autostart state
    // (installer default task, Windows Task Manager toggle, recovered settings).
    let actual_autostart = is_autostart_enabled(&paths);
    if settings.autostart != actual_autostart {
        settings.autostart = actual_autostart;
        let _ = save_settings(&paths, &settings);
    }
    let cached_quotes = load_quote_cache(&paths);
    #[cfg(target_os = "windows")]
    if !settings_existed {
        settings.floating_pill_enabled = true;
    }
    let _ = settings_existed;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime builds");
    let rt_handle = rt.handle().clone();
    let providers = Arc::new(ProviderSuite::new());

    let app = gpui_kit::application()
        .with_assets(PanEyeAssets)
        .with_quit_mode(QuitMode::Explicit);

    app.on_reopen(|cx| {
        if cx.has_global::<AppModelGlobal>() {
            let has_main = cx
                .global::<AppModelGlobal>()
                .model
                .read(cx)
                .main_window
                .is_some_and(|h| cx.windows().contains(&h));
            if has_main {
                window_manager::open_main_window(cx);
            } else {
                window_manager::open_panel_top_right(cx);
            }
        }
    });

    app.run(move |cx: &mut App| {
            gpui_kit::init(cx);
            #[cfg(target_os = "macos")]
            cx.set_activation_policy(ActivationPolicy::Accessory);

            let model = cx.new(|_| {
                AppModel::new(
                    watchlist,
                    settings,
                    cached_quotes,
                    paths,
                    rt_handle,
                    providers,
                )
            });
            cx.set_global(AppModelGlobal { model });

            #[cfg(target_os = "macos")]
            let controller = {
                let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
                cx.spawn(async move |cx| {
                    while let Some(event) = event_rx.recv().await {
                        cx.update(|cx| match event {
                            MacStatusEvent::TogglePanel => {
                                window_manager::toggle_panel_from_tray(cx);
                            }
                            MacStatusEvent::OpenMainWindow => {
                                window_manager::open_main_window(cx);
                            }
                            MacStatusEvent::RefreshQuotes => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.refresh_now(cx);
                                    if m.main_window.is_some()
                                        && let Some(sym) = m.main_active_symbol.clone()
                                    {
                                        let period = m.main_chart_period;
                                        m.load_chart_for(sym.clone(), period, true, cx);
                                        m.load_trades_for(sym, true, cx);
                                    }
                                });
                            }
                            MacStatusEvent::SetDisplayMode(mode) => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| m.set_display_mode(mode, cx));
                                AppModel::sync_tray(cx);
                            }
                            MacStatusEvent::OpenSettings => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.v2_notice = None;
                                    m.route = PanelRoute::Settings;
                                    cx.notify();
                                });
                                window_manager::open_panel_from_tray(cx);
                            }
                            MacStatusEvent::QuitApp => {
                                AppModel::quit_app(cx);
                            }
                        });
                    }
                })
                .detach();
                TrayController::new_macos(event_tx).expect("macOS native status item builds")
            };

            #[cfg(target_os = "windows")]
            let controller = {
                windows::tray::register_actions(cx);
                let tray = windows::tray::build_windows_tray(cx)
                    .expect("windows system tray builds");
                TrayController::new_fallback(tray)
            };

            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let controller = {
                use crate::tray_controller::build_status_dot_icon;
                use gpui_tray::Tray;
                use paneye_core::PriceDirection;
                let icon =
                    build_status_dot_icon(PriceDirection::Flat).expect("tray dot icon builds");
                let tray = Tray::builder()
                    .icon(icon)
                    .title("盘眼 --")
                    .tooltip("盘眼 PanEye · A股/港股实时看板")
                    .on_activate_with(|_token, cx| {
                        window_manager::toggle_panel_from_tray(cx);
                    })
                    .build(cx)
                    .expect("menubar tray builds");
                TrayController::new_fallback(tray)
            };

            cx.set_global(TrayGlobal {
                controller: Rc::new(RefCell::new(controller)),
            });

            #[cfg(target_os = "windows")]
            {
                let (tb_tx, mut tb_rx) = tokio::sync::mpsc::unbounded_channel();
                cx.spawn(async move |cx| {
                    while let Some(event) = tb_rx.recv().await {
                        cx.update(|cx| match event {
                            TaskbarEvent::TogglePanel(rect) => {
                                if let Some(anchor) =
                                    windows::screen_rect_to_logical_bounds(rect, cx)
                                {
                                    window_manager::toggle_panel_from_anchor(anchor, cx);
                                } else {
                                    window_manager::toggle_panel_from_tray(cx);
                                }
                            }
                            TaskbarEvent::OpenMainWindow => {
                                window_manager::open_main_window(cx);
                            }
                            TaskbarEvent::RefreshQuotes => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.refresh_now(cx);
                                    if m.main_window.is_some()
                                        && let Some(sym) = m.main_active_symbol.clone()
                                    {
                                        let period = m.main_chart_period;
                                        m.load_chart_for(sym.clone(), period, true, cx);
                                        m.load_trades_for(sym, true, cx);
                                    }
                                });
                            }
                            TaskbarEvent::ToggleTaskbar => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    let next = !m.core.settings.taskbar_enabled;
                                    m.set_taskbar_enabled(next, cx);
                                });
                                AppModel::sync_taskbar(cx);
                                AppModel::refresh_tray_menu(cx);
                            }
                            TaskbarEvent::SwitchAlign(align) => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.set_taskbar_align(align, cx);
                                });
                                AppModel::sync_taskbar(cx);
                            }
                            TaskbarEvent::SetTaskbarOffset(offset) => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.set_taskbar_offset_px(offset, cx);
                                });
                                AppModel::sync_taskbar(cx);
                            }
                            TaskbarEvent::ToggleFloatingBar => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    let next = !m.core.settings.floating_pill_enabled;
                                    m.set_floating_pill_enabled(next, cx);
                                });
                                window_manager::sync_floating_pill(cx);
                                AppModel::refresh_tray_menu(cx);
                            }
                            TaskbarEvent::ResetFloatingBarPos => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.set_floating_pill_enabled(true, cx);
                                });
                                window_manager::reset_floating_pill_position(cx);
                                AppModel::refresh_tray_menu(cx);
                            }
                            TaskbarEvent::OpenSettings => {
                                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                                model_entity.update(cx, |m, cx| {
                                    m.v2_notice = None;
                                    m.route = PanelRoute::Settings;
                                    cx.notify();
                                });
                                window_manager::open_panel_from_tray(cx);
                            }
                            TaskbarEvent::QuitApp => {
                                AppModel::quit_app(cx);
                            }
                        });
                    }
                })
                .detach();
                cx.set_global(TaskbarGlobal {
                    widget: Rc::new(RefCell::new(None)),
                    event_tx: tb_tx,
                });
            }

            AppModel::sync_tray(cx);
            #[cfg(target_os = "windows")]
            window_manager::sync_floating_pill(cx);
            spawn_quote_poller(cx);
            spawn_menubar_monitor(cx);
        });
}
