#![cfg(target_os = "windows")]

use gpui_kit::{App, Image, ImageFormat, MenuItem};
use gpui_tray::{Icon, Tray};
use windows::{
    Win32::{
        Foundation::{POINT, RECT},
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect},
            WindowsAndMessaging::{
                FindWindowExW, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId,
                SM_SWAPBUTTON,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{
    state::{AppModel, AppModelGlobal, PanelRoute},
    window_manager,
};

gpui_kit::actions!(
    paneye_win_tray,
    [
        TogglePanel,
        OpenMainWindow,
        RefreshQuotes,
        ToggleTaskbar,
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
    .on_action(|_: &ToggleTaskbar, cx| {
        let model_entity = cx.global::<AppModelGlobal>().model.clone();
        model_entity.update(cx, |m, cx| {
            let next = !m.core.settings.taskbar_enabled;
            m.set_taskbar_enabled(next, cx);
        });
        AppModel::sync_taskbar(cx);
        AppModel::refresh_tray_menu(cx);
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
    let (taskbar_enabled, pill_enabled) = cx
        .try_global::<AppModelGlobal>()
        .map(|g| {
            let s = &g.model.read(cx).core.settings;
            (s.taskbar_enabled, s.floating_pill_enabled)
        })
        .unwrap_or((false, true));

    vec![
        MenuItem::action("打开 / 收起看板", TogglePanel),
        MenuItem::action("显示主窗口", OpenMainWindow),
        MenuItem::action("立即刷新行情", RefreshQuotes),
        MenuItem::separator(),
        MenuItem::action(
            if taskbar_enabled {
                "隐藏任务栏看盘"
            } else {
                "显示任务栏看盘"
            },
            ToggleTaskbar,
        ),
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

// gpui-tray 0.3's Windows backend uses this hidden callback window and icon ID.
// Scope the lookup to this process so another PanEye instance cannot match.
fn tray_icon_bounds() -> Option<RECT> {
    let mut after = None;
    loop {
        let hwnd = unsafe {
            FindWindowExW(
                None,
                after,
                w!("gpui-tray-hidden-window-class"),
                PCWSTR::null(),
            )
        }
        .ok()?;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == std::process::id() {
            let identifier = NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            return unsafe { Shell_NotifyIconGetRect(&identifier) }.ok();
        }
        after = Some(hwnd);
    }
}

pub(crate) fn cursor_is_in_tray_bounds(bounds: &RECT) -> bool {
    let mut pos = POINT::default();
    (unsafe { GetCursorPos(&mut pos) }).is_ok()
        && (bounds.left..bounds.right).contains(&pos.x)
        && (bounds.top..bounds.bottom).contains(&pos.y)
}

fn is_mouse_button_down(primary: bool) -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let button = match (primary, swapped) {
        (true, false) | (false, true) => VK_LBUTTON,
        (true, true) | (false, false) => VK_RBUTTON,
    };
    (unsafe { GetAsyncKeyState(i32::from(button.0)) }) < 0
}

pub(crate) fn is_primary_button_down() -> bool {
    is_mouse_button_down(true)
}

pub(crate) fn is_secondary_button_down() -> bool {
    is_mouse_button_down(false)
}

pub(crate) const TRAY_RELEASE_GRACE: std::time::Duration = std::time::Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlurStep {
    KeepWaiting,
    DismissNow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlurPhase {
    HoldingPrimary,
    AwaitingActivation {
        deadline: std::time::Instant,
        released_inside: bool,
    },
}

/// Tracks a Windows tray click across mouse-down blur and mouse-up activation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TrayBlurTracker {
    phase: BlurPhase,
}

impl TrayBlurTracker {
    pub(crate) fn new(primary_down: bool, now: std::time::Instant) -> Self {
        let phase = if primary_down {
            BlurPhase::HoldingPrimary
        } else {
            BlurPhase::AwaitingActivation {
                deadline: now + TRAY_RELEASE_GRACE,
                released_inside: false,
            }
        };
        Self { phase }
    }

    pub(crate) fn step(
        &mut self,
        in_bounds: bool,
        primary_down: bool,
        secondary_down: bool,
        now: std::time::Instant,
    ) -> BlurStep {
        if secondary_down {
            return BlurStep::DismissNow;
        }
        match self.phase {
            BlurPhase::HoldingPrimary => {
                if !in_bounds {
                    return BlurStep::DismissNow;
                }
                if primary_down {
                    BlurStep::KeepWaiting
                } else {
                    self.phase = BlurPhase::AwaitingActivation {
                        deadline: now + TRAY_RELEASE_GRACE,
                        released_inside: true,
                    };
                    BlurStep::KeepWaiting
                }
            }
            BlurPhase::AwaitingActivation {
                deadline,
                released_inside,
            } => {
                if primary_down || (!released_inside && !in_bounds) || now >= deadline {
                    BlurStep::DismissNow
                } else {
                    BlurStep::KeepWaiting
                }
            }
        }
    }
}

pub(crate) fn toggle_anchor_bounds_under_cursor() -> Option<RECT> {
    tray_icon_bounds()
        .filter(cursor_is_in_tray_bounds)
        .or_else(|| {
            crate::windows::taskbar::taskbar_widget_screen_rect().filter(cursor_is_in_tray_bounds)
        })
}

fn build_windows_app_icon(cx: &App) -> gpui_tray::Result<Icon> {
    let png = include_bytes!("../../../../assets/icon/paneye-icon-32.png");
    let image = Image::from_bytes(ImageFormat::Png, png.to_vec());
    Icon::from_gpui(&image, cx).build()
}

pub fn build_windows_tray(cx: &mut App) -> gpui_tray::Result<Tray> {
    Tray::builder()
        .icon(build_windows_app_icon(cx)?)
        .tooltip("盘眼 PanEye · A股/港股实时看板")
        .on_activate_with(|_token, cx| {
            window_manager::toggle_panel_from_tray(cx);
        })
        .menu(build_tray_menu)
        .build(cx)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{BlurStep, TRAY_RELEASE_GRACE, TrayBlurTracker};

    #[test]
    fn hold_and_release_inside_waits_for_grace_even_if_cursor_leaves_after_release() {
        let t0 = Instant::now();
        let mut tracker = TrayBlurTracker::new(true, t0);

        assert_eq!(
            tracker.step(true, true, false, t0 + Duration::from_millis(20)),
            BlurStep::KeepWaiting
        );
        let release_t = t0 + Duration::from_millis(40);
        assert_eq!(
            tracker.step(true, false, false, release_t),
            BlurStep::KeepWaiting
        );
        assert_eq!(
            tracker.step(false, false, false, release_t + Duration::from_millis(50)),
            BlurStep::KeepWaiting
        );
        assert_eq!(
            tracker.step(false, false, false, release_t + TRAY_RELEASE_GRACE),
            BlurStep::DismissNow
        );
    }

    #[test]
    fn hold_and_drag_outside_bounds_dismisses_immediately() {
        let t0 = Instant::now();
        let mut tracker = TrayBlurTracker::new(true, t0);

        assert_eq!(
            tracker.step(false, true, false, t0 + Duration::from_millis(12)),
            BlurStep::DismissNow
        );
    }

    #[test]
    fn post_release_blur_waits_within_bounds_and_aborts_on_leave_or_new_press() {
        let t0 = Instant::now();
        let mut tracker_leave = TrayBlurTracker::new(false, t0);
        assert_eq!(
            tracker_leave.step(true, false, false, t0 + Duration::from_millis(20)),
            BlurStep::KeepWaiting
        );
        assert_eq!(
            tracker_leave.step(false, false, false, t0 + Duration::from_millis(30)),
            BlurStep::DismissNow
        );

        let mut tracker_repress = TrayBlurTracker::new(false, t0);
        assert_eq!(
            tracker_repress.step(true, true, false, t0 + Duration::from_millis(20)),
            BlurStep::DismissNow
        );

        let mut tracker_timeout = TrayBlurTracker::new(false, t0);
        assert_eq!(
            tracker_timeout.step(true, false, false, t0 + TRAY_RELEASE_GRACE),
            BlurStep::DismissNow
        );
    }

    #[test]
    fn secondary_button_down_dismisses_immediately_in_both_phases() {
        let t0 = Instant::now();
        let mut holding = TrayBlurTracker::new(true, t0);
        assert_eq!(holding.step(true, false, true, t0), BlurStep::DismissNow);

        let mut awaiting = TrayBlurTracker::new(false, t0);
        assert_eq!(awaiting.step(true, false, true, t0), BlurStep::DismissNow);
    }
}
