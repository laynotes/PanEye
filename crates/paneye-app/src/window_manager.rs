use std::time::Duration;

use gpui_kit::{
    App, AppContext, WindowBackgroundAppearance, WindowDecorations, WindowKind, WindowOptions,
    component::TitleBar, px, size,
};
use paneye_core::format_floating_pill;

use crate::{
    platform,
    state::{AppModelGlobal, TrayGlobal},
    views::{
        FloatingPillView, MainWindowView, PanelView,
        floating_pill::{PILL_HEIGHT, target_pill_width},
        panel::{PANEL_WIDTH, target_panel_height},
    },
};

#[allow(dead_code)]
pub fn toggle_panel(cx: &mut App) {
    toggle_panel_with_source(false, cx);
}

#[allow(dead_code)]
pub fn toggle_panel_from_anchor(
    anchor: gpui_kit::Bounds<gpui_kit::Pixels>,
    cx: &mut App,
) {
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
        platform::popup_bounds_near_anchor(size(px(PANEL_WIDTH), px(desired_h)), anchor, cx);
    open_panel_at(model_entity, window_bounds, display_id, cx);
}

#[allow(dead_code)]
pub fn open_panel_from_tray(cx: &mut App) {
    let (model_entity, existing_win) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let existing_win = model_entity.read(cx).panel_window;
        (model_entity, existing_win)
    };

    if let Some(handle) = existing_win {
        if cx.windows().contains(&handle) {
            let _ = handle.update(cx, |_, window, _| {
                platform::configure_popup_panel_window(window);
            });
            cx.activate(true);
            return;
        }
        model_entity.update(cx, |m, _| {
            m.panel_window = None;
        });
    }

    toggle_panel_from_tray(cx);
}

pub fn toggle_panel_from_tray(cx: &mut App) {
    toggle_panel_with_source(true, cx);
}

fn toggle_panel_with_source(from_tray: bool, cx: &mut App) {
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

    let anchor_cocoa = if from_tray && cx.has_global::<TrayGlobal>() {
        cx.global::<TrayGlobal>()
            .controller
            .borrow()
            .anchor_rect_cocoa()
    } else {
        None
    };

    let (window_bounds, display_id) = if from_tray {
        platform::popup_bounds_below_status_item(
            size(px(PANEL_WIDTH), px(desired_h)),
            anchor_cocoa,
            cx,
        )
    } else {
        platform::popup_bounds_near_cursor(size(px(PANEL_WIDTH), px(desired_h)), cx)
    };
    open_panel_at(model_entity, window_bounds, display_id, cx);
}

pub fn open_panel_top_right(cx: &mut App) {
    let (model_entity, existing_win, desired_h) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let m = model_entity.read(cx);
        (model_entity.clone(), m.panel_window, target_panel_height(m))
    };

    if let Some(handle) = existing_win {
        if cx.windows().contains(&handle) {
            cx.activate(true);
            return;
        }
        model_entity.update(cx, |m, _| {
            m.panel_window = None;
        });
    }

    let (window_bounds, display_id) =
        platform::popup_bounds_top_right(size(px(PANEL_WIDTH), px(desired_h)), cx);
    open_panel_at(model_entity, window_bounds, display_id, cx);
}

fn open_panel_at(
    model_entity: gpui_kit::Entity<crate::state::AppModel>,
    window_bounds: gpui_kit::WindowBounds,
    display_id: Option<gpui_kit::DisplayId>,
    cx: &mut App,
) {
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
    model_entity.update(cx, |m, cx| {
        if m.is_auto_poll_allowed(chrono::Utc::now()) {
            m.refresh_now(cx);
        }
    });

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

pub fn open_main_window(cx: &mut App) {
    let (model_entity, existing_win, opening, panel_win) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let m = model_entity.read(cx);
        (
            model_entity.clone(),
            m.main_window,
            m.main_window_opening,
            m.panel_window,
        )
    };

    if let Some(handle) = panel_win
        && cx.windows().contains(&handle)
    {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
        model_entity.update(cx, |m, _| {
            m.panel_window = None;
        });
    }

    if let Some(handle) = existing_win {
        if cx.windows().contains(&handle) {
            let _ = handle.update(cx, |_, window, _| {
                window.activate_window();
            });
            cx.activate(true);
            return;
        }
        model_entity.update(cx, |m, _| {
            m.main_window = None;
        });
    }

    if opening {
        return;
    }

    model_entity.update(cx, |m, cx| {
        m.main_window_opening = true;
        if m.main_active_symbol.is_none() {
            m.main_active_symbol = m.core.watchlist.first().map(|w| w.symbol.clone());
        }
        if let Some(sym) = m.main_active_symbol.clone() {
            if !m.open_tabs.contains(&sym) {
                m.open_tabs.push(sym.clone());
            }
            let period = m.main_chart_period;
            m.load_chart_for(sym.clone(), period, false, cx);
            m.load_trades_for(sym, false, cx);
        }
        if m.is_auto_poll_allowed(chrono::Utc::now()) {
            m.refresh_now(cx);
        }
    });

    let (window_bounds, display_id) = platform::main_window_bounds(cx);
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        window_min_size: Some(size(px(960.0), px(620.0))),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: true,
        is_minimizable: true,
        window_background: WindowBackgroundAppearance::Opaque,
        ..TitleBar::window_options()
    };

    let model_for_win = model_entity.clone();
    let task = gpui_kit::open_window(options, cx, move |window, wcx| {
        wcx.new(|vcx| MainWindowView::new(model_for_win, window, vcx))
    });

    cx.activate(true);

    cx.spawn(async move |cx| {
        let res = task.await;
        cx.update(|cx| {
            let entity = cx.global::<AppModelGlobal>().model.clone();
            match res {
                Ok((win_handle, _view)) => {
                    entity.update(cx, |m, _| {
                        m.main_window_opening = false;
                        m.main_window = Some(win_handle);
                    });
                }
                Err(err) => {
                    tracing::error!(error = %err, "failed to open main desktop window");
                    entity.update(cx, |m, _| {
                        m.main_window_opening = false;
                    });
                }
            }
        });
    })
    .detach();
}

#[allow(dead_code)]
pub fn sync_floating_pill(cx: &mut App) {
    let (model_entity, enabled, existing_win, opening, saved_pos, init_width) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let m = model_entity.read(cx);
        let summary = format_floating_pill(&m.core, m.rotate_index);
        (
            model_entity.clone(),
            m.core.settings.floating_pill_enabled,
            m.floating_pill_window,
            m.floating_pill_opening,
            m.core.settings.floating_pill_pos,
            target_pill_width(&summary.title),
        )
    };

    if !enabled {
        if let Some(handle) = existing_win {
            if cx.windows().contains(&handle) {
                let _ = handle.update(cx, |_, window, _| {
                    window.remove_window();
                });
            }
            model_entity.update(cx, |m, _| {
                m.floating_pill_window = None;
            });
        }
        return;
    }

    if let Some(handle) = existing_win {
        if cx.windows().contains(&handle) {
            return;
        }
        model_entity.update(cx, |m, _| {
            m.floating_pill_window = None;
        });
    }

    if opening {
        return;
    }

    model_entity.update(cx, |m, _| {
        m.floating_pill_opening = true;
    });

    let (window_bounds, display_id) = platform::floating_pill_bounds(
        size(px(init_width), px(PILL_HEIGHT)),
        saved_pos,
        cx,
    );

    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        inactive_frame_interval: Some(Duration::from_secs(1)),
        ..Default::default()
    };

    let model_for_win = model_entity.clone();
    let task = gpui_kit::open_window(options, cx, move |window, wcx| {
        wcx.new(|vcx| FloatingPillView::new(model_for_win, window, vcx))
    });

    cx.spawn(async move |cx| {
        let res = task.await;
        cx.update(|cx| {
            let entity = cx.global::<AppModelGlobal>().model.clone();
            match res {
                Ok((win_handle, _view)) => {
                    let still_enabled = entity.update(cx, |m, _| {
                        m.floating_pill_opening = false;
                        if m.core.settings.floating_pill_enabled {
                            m.floating_pill_window = Some(win_handle);
                            true
                        } else {
                            m.floating_pill_window = None;
                            false
                        }
                    });
                    if !still_enabled {
                        let _ = win_handle.update(cx, |_, window, _| {
                            window.remove_window();
                        });
                    }
                }
                Err(err) => {
                    tracing::error!(error = %err, "failed to open floating pill window");
                    entity.update(cx, |m, _| {
                        m.floating_pill_opening = false;
                    });
                }
            }
        });
    })
    .detach();
}

#[allow(dead_code)]
pub fn reset_floating_pill_position(cx: &mut App) {
    let (model_entity, existing_win) = {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        let existing_win = model_entity.read(cx).floating_pill_window;
        (model_entity, existing_win)
    };

    if let Some(handle) = existing_win
        && cx.windows().contains(&handle)
    {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
    }

    model_entity.update(cx, |m, cx| {
        m.floating_pill_window = None;
        m.set_floating_pill_pos(None, cx);
    });

    sync_floating_pill(cx);
}
