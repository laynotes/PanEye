#![cfg(target_os = "windows")]

use gpui_kit::{App, MenuItem};
use gpui_tray::Tray;
use paneye_core::PriceDirection;

use crate::{
    state::{AppModel, AppModelGlobal, PanelRoute},
    tray_controller::build_status_dot_icon,
    window_manager,
};

gpui_kit::actions!(
    paneye_win_tray,
    [
        TogglePanel,
        OpenMainWindow,
        RefreshQuotes,
        ToggleFloatingBar,
        ResetFloatingBarPos,
        OpenSettings,
        QuitApp,
    ]
);

pub fn register_actions(cx: &mut App) {
    cx.on_action(|_: &TogglePanel, cx| {
        window_manager::toggle_panel_from_tray(cx);
    })
    .on_action(|_: &OpenMainWindow, cx| {
        window_manager::open_main_window(cx);
    })
    .on_action(|_: &RefreshQuotes, cx| {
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
    })
    .on_action(|_: &ToggleFloatingBar, cx| {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        model_entity.update(cx, |m, cx| {
            let next = !m.core.settings.floating_pill_enabled;
            m.set_floating_pill_enabled(next, cx);
        });
        window_manager::sync_floating_pill(cx);
        AppModel::refresh_tray_menu(cx);
    })
    .on_action(|_: &ResetFloatingBarPos, cx| {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        model_entity.update(cx, |m, cx| {
            m.set_floating_pill_enabled(true, cx);
        });
        window_manager::reset_floating_pill_position(cx);
        AppModel::refresh_tray_menu(cx);
    })
    .on_action(|_: &OpenSettings, cx| {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        model_entity.update(cx, |m, cx| {
            m.v2_notice = None;
            m.route = PanelRoute::Settings;
            cx.notify();
        });
        window_manager::open_panel_from_tray(cx);
    })
    .on_action(|_: &QuitApp, cx| {
        AppModel::quit_app(cx);
    });
}

pub fn build_tray_menu(cx: &mut App) -> Vec<MenuItem> {
    let pill_enabled = cx
        .try_global::<AppModelGlobal>()
        .map(|g| g.model.read(cx).core.settings.floating_pill_enabled)
        .unwrap_or(true);

    vec![
        MenuItem::action("打开 / 收起看板", TogglePanel),
        MenuItem::action("显示主窗口", OpenMainWindow),
        MenuItem::action("立即刷新行情", RefreshQuotes),
        MenuItem::separator(),
        MenuItem::action(
            if pill_enabled {
                "隐藏桌面悬浮条"
            } else {
                "显示桌面悬浮条"
            },
            ToggleFloatingBar,
        ),
        MenuItem::action("重置悬浮条位置（右下角）", ResetFloatingBarPos),
        MenuItem::action("设置...", OpenSettings),
        MenuItem::separator(),
        MenuItem::action("退出盘眼 PanEye", QuitApp),
    ]
}

pub fn build_windows_tray(cx: &mut App) -> gpui_tray::Result<Tray> {
    let icon = build_status_dot_icon(PriceDirection::Flat)?;
    Tray::builder()
        .icon(icon)
        .tooltip("盘眼 PanEye · A股/港股实时看板")
        .on_activate_with(|_token, cx| {
            window_manager::toggle_panel_from_tray(cx);
        })
        .menu(build_tray_menu)
        .build(cx)
}
