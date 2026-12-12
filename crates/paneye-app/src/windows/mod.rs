#![cfg(target_os = "windows")]

pub mod taskbar;
pub mod tray;

use gpui_kit::{App, Bounds, DisplayId, Pixels, Window, point, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::ReleaseCapture,
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, PostMessageW, SC_MOVE,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
            SetWindowLongPtrW, SetWindowPos, WM_SYSCOMMAND, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        },
    },
};

fn hwnd_from_window(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(HWND(win32.hwnd.get() as *mut std::ffi::c_void)),
        _ => None,
    }
}

pub(crate) fn is_foreground_window(window: &Window) -> bool {
    hwnd_from_window(window).is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd)
}

pub fn configure_floating_bar_window(window: &Window) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = (ex_style
            | WS_EX_TOOLWINDOW.0 as isize
            | WS_EX_TOPMOST.0 as isize
            | WS_EX_NOACTIVATE.0 as isize)
            & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);

        // 注意：不要在这里设 DWMNCRENDERING_POLICY=DISABLED。
        // 它虽然能去掉 DWM 的系统投影，但会让 DWM 用不透明白底填满整个窗口矩形，
        // 胶囊（15px 圆角）四角就会露出白色楔形，看起来像"胶囊外面套了一块方形底板"。
        // 悬浮胶囊要的就是纯透明窗口，四角必须是 alpha=0。

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

pub fn configure_popup_panel_window(window: &Window) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = (ex_style | WS_EX_TOOLWINDOW.0 as isize | WS_EX_TOPMOST.0 as isize)
            & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
        );
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn start_window_drag(window: &Window) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(hwnd),
            WM_SYSCOMMAND,
            WPARAM((SC_MOVE | 0x0002) as usize),
            LPARAM(0),
        );
    }
}

fn screen_point_to_logical(pt: POINT, cx: &App) -> Option<(f32, f32, f32, Option<DisplayId>)> {
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
        return None;
    }

    let mut dpi_x = 96_u32;
    let mut dpi_y = 96_u32;
    let scale =
        if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok()
            && dpi_x >= 96
        {
            dpi_x as f32 / 96.0
        } else {
            1.0
        };

    let rel_x = (pt.x - info.rcMonitor.left) as f32 / scale;
    let rel_y = (pt.y - info.rcMonitor.top) as f32 / scale;
    let mon_w = (info.rcMonitor.right - info.rcMonitor.left) as f32 / scale;
    let mon_h = (info.rcMonitor.bottom - info.rcMonitor.top) as f32 / scale;

    let displays = cx.displays();
    let hmon_id = hmon.0 as u64;
    let matched = displays
        .iter()
        .find(|d| u64::from(d.id()) == hmon_id)
        .or_else(|| {
            displays.iter().find(|d| {
                let b = d.bounds();
                let dw: f32 = b.size.width.into();
                let dh: f32 = b.size.height.into();
                (dw - mon_w).abs() < 4.0 && (dh - mon_h).abs() < 4.0
            })
        })
        .cloned()
        .or_else(|| cx.primary_display())
        .or_else(|| displays.first().cloned())?;

    let gx = f32::from(matched.bounds().left()) + rel_x;
    let gy = f32::from(matched.bounds().top()) + rel_y;
    Some((gx, gy, scale, Some(matched.id())))
}

pub fn cursor_position_logical(cx: &App) -> Option<(f32, f32, Option<DisplayId>)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    let (gx, gy, _, id) = screen_point_to_logical(pt, cx)?;
    Some((gx, gy, id))
}

pub fn screen_rect_to_logical_bounds(rect: RECT, cx: &App) -> Option<Bounds<Pixels>> {
    let pt = POINT {
        x: rect.left,
        y: rect.top,
    };
    let (gx, gy, scale, _) = screen_point_to_logical(pt, cx)?;
    let w = ((rect.right - rect.left).max(1) as f32) / scale;
    let h = ((rect.bottom - rect.top).max(1) as f32) / scale;
    Some(Bounds::new(point(px(gx), px(gy)), size(px(w), px(h))))
}
