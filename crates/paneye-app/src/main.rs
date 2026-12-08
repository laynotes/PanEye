mod platform;
mod state;
mod theme;
mod tray_controller;
mod views;

use std::{
    cell::RefCell,
    fs::{self, OpenOptions},
    io::Write,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use chrono::Utc;
use gpui_kit::{
    ActivationPolicy, App, AppContext, QuitMode, WindowBackgroundAppearance, WindowDecorations,
    WindowKind, WindowOptions, px, size,
};
use gpui_tray::Tray;
use paneye_core::{
    AppSettings, CoreState, DisplayMode, KlinePeriod, PriceDirection, TradingCalendar,
    display_code, fmt_pct, fmt_price, format_menubar,
};
use paneye_providers::ProviderSuite;
use paneye_store::{AppPaths, default_watchlist, load_settings, load_watchlist};
use tokio::sync::oneshot;

use crate::{
    state::{AppModel, AppModelGlobal, TrayGlobal},
    tray_controller::{TrayRenderCache, build_status_dot_icon},
    views::{PanelView, panel::{PANEL_WIDTH, target_panel_height}},
};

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

        println!("\n=== 6 Menubar Display Modes ===");
        for mode in DisplayMode::ALL {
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

fn toggle_panel(cx: &mut App) {
    let (model_entity, existing_win, desired_h) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let m = model_entity.read(cx);
        (model_entity.clone(), m.panel_window, target_panel_height(m))
    };

    if let Some(handle) = existing_win {
        let still_alive = cx.windows().contains(&handle);
        if still_alive {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
            model_entity.update(cx, |m, _| {
                m.panel_window = None;
            });
            return;
        }
        model_entity.update(cx, |m, _| {
            m.panel_window = None;
        });
    }

    let (window_bounds, display_id) =
        platform::popup_bounds_near_cursor(size(px(PANEL_WIDTH), px(desired_h)), cx);

    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        inactive_frame_interval: Some(Duration::from_secs(60)),
        ..Default::default()
    };

    let model_for_win = model_entity.clone();
    let task = gpui_kit::open_window(options, cx, move |window, wcx| {
        wcx.new(|vcx| PanelView::new(model_for_win, window, vcx))
    });

    cx.activate(true);
    model_entity.update(cx, |m, cx| m.refresh_now(cx));

    cx.spawn(async move |cx| {
        if let Ok((win_handle, _view)) = task.await {
            cx.update(|cx| {
                let entity = cx.global::<AppModelGlobal>().model.clone();
                entity.update(cx, |m, _| {
                    m.panel_window = Some(win_handle);
                });
            });
        }
    })
    .detach();
}

fn spawn_quote_poller(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let (model_entity, symbols, poll_secs, runtime, engine) = cx.update(|cx| {
                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                let m = model_entity.read(cx);
                (
                    model_entity.clone(),
                    m.core.symbols(),
                    m.core.settings.poll_interval_secs,
                    m.runtime.clone(),
                    m.engine.clone(),
                )
            });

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
                    let (had_flashes, recommended_secs) = cx.update(|cx| {
                        let flashed = model_entity.update(cx, |m, cx| {
                            m.core.active_source = active_source;
                            let mut had_flashes = false;
                            match res {
                                Ok(quotes) => {
                                    let now_inst = std::time::Instant::now();
                                    let f = m.core.apply_quotes(quotes);
                                    for (sym, dir) in f {
                                        m.flash_map.insert(sym, (dir, now_inst));
                                        had_flashes = true;
                                    }
                                    m.core.last_updated_ts = Some(Utc::now().timestamp());
                                    m.core.last_error = None;
                                    m.core.offline = false;
                                }
                                Err(err) => {
                                    m.core.last_error = Some(err.to_string());
                                    m.core.offline = true;
                                }
                            }
                            let markets: Vec<_> =
                                m.core.watchlist.iter().map(|w| w.market).collect();
                            let cal = TradingCalendar::new();
                            let overall = cal.overall_state(&markets, Utc::now());
                            let rec = cal.recommended_poll_secs(
                                m.core.settings.poll_interval_secs,
                                overall,
                            );
                            cx.notify();
                            (had_flashes, if backoff > 0 { backoff } else { rec })
                        });
                        AppModel::sync_tray(cx);
                        flashed
                    });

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

fn spawn_rotate_ticker(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut elapsed_secs = 0_u64;
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            elapsed_secs = elapsed_secs.saturating_add(1);

            cx.update(|cx| {
                let model_entity = cx.global::<AppModelGlobal>().model.clone();
                let should_sync = model_entity.update(cx, |m, _| {
                    if m.core.settings.display_mode != DisplayMode::Rotate {
                        return false;
                    }
                    let interval = m.core.settings.rotate_interval_secs.max(2);
                    if elapsed_secs % interval == 0 {
                        m.rotate_index = m.rotate_index.wrapping_add(1);
                        true
                    } else {
                        false
                    }
                });
                if should_sync {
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

    let paths = AppPaths::default_macos();
    install_panic_hook(&paths);

    let watchlist = load_watchlist(&paths).unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load watchlist; using defaults");
        default_watchlist()
    });
    let settings = load_settings(&paths).unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to load settings; using defaults");
        AppSettings::default()
    });

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime builds");
    let rt_handle = rt.handle().clone();
    let providers = Arc::new(ProviderSuite::new());

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            cx.set_activation_policy(ActivationPolicy::Accessory);

            let model = cx.new(|_| {
                AppModel::new(
                    watchlist,
                    settings,
                    paths,
                    rt_handle,
                    providers,
                )
            });
            cx.set_global(AppModelGlobal { model });

            let icon = build_status_dot_icon(PriceDirection::Flat)
                .expect("tray dot icon builds");

            // IMPORTANT: Do not attach `.menu(...)` on macOS so left click triggers `on_activate_with`.
            let tray = Tray::builder()
                .icon(icon)
                .title("盘眼 --")
                .tooltip("盘眼 PanEye · A股/港股实时看板")
                .on_activate_with(|_token, cx| {
                    toggle_panel(cx);
                })
                .build(cx)
                .expect("menubar tray builds");

            cx.set_global(TrayGlobal {
                tray,
                cache: Rc::new(RefCell::new(TrayRenderCache::default())),
            });

            AppModel::sync_tray(cx);
            spawn_quote_poller(cx);
            spawn_rotate_ticker(cx);
        });
}
