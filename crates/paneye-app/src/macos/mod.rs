#![cfg(target_os = "macos")]

pub mod status_bar;

use gpui_kit::{App, Bounds, DisplayId, Pixels, Size, Window, WindowBounds, point, px};

#[allow(dead_code)]
pub fn configure_floating_hud_window(window: &Window) {
    use objc2::runtime::{AnyObject, Bool};
    use objc2_app_kit::{NSColor, NSView, NSWindowStyleMask};

    if let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) {
        if let raw_window_handle::RawWindowHandle::AppKit(appkit) = handle.as_raw() {
            unsafe {
                let ns_view = appkit.ns_view.as_ptr().cast::<NSView>();
                if let Some(ns_window) = (*ns_view).window() {
                    let clear = NSColor::clearColor();
                    ns_window.setStyleMask(
                        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                    );
                    ns_window.setOpaque(false);
                    ns_window.setBackgroundColor(Some(&clear));
                    ns_window.setHasShadow(true);

                    let raw_win: *const AnyObject =
                        objc2::rc::Retained::as_ptr(&ns_window).cast();
                    let _: () = objc2::msg_send![raw_win, setHidesOnDeactivate: Bool::NO];
                    let _: () = objc2::msg_send![raw_win, setFloatingPanel: Bool::YES];
                }
            }
        }
    }
}

pub fn popup_bounds_near_cursor(
    panel_size: Size<Pixels>,
    cx: &App,
) -> Option<(WindowBounds, Option<DisplayId>)> {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let fallback_display = primary.as_ref().or_else(|| displays.first());
    let primary_disp = primary.as_ref().or(fallback_display)?;

    let primary_h: f32 = primary_disp.bounds().size.height.into();
    let cursor = objc2_app_kit::NSEvent::mouseLocation();
    let gx = cursor.x as f32;
    let gy = primary_h - cursor.y as f32;
    let gp = point(px(gx), px(gy));

    let target = displays
        .iter()
        .find(|d| d.bounds().contains(&gp))
        .or(fallback_display)?;

    let vis = target.visible_bounds();
    let left: f32 = vis.left().into();
    let right: f32 = vis.right().into();
    let top: f32 = vis.top().into();
    let bottom: f32 = vis.bottom().into();
    let pw: f32 = panel_size.width.into();
    let ph: f32 = panel_size.height.into();

    let min_x = left + 8.0;
    let max_x = (right - pw - 8.0).max(min_x);
    let x = (gx - pw * 0.5).clamp(min_x, max_x);

    let min_y = top + 4.0;
    let max_y = (bottom - ph - 8.0).max(min_y);
    let y = if gy <= top + 44.0 {
        min_y
    } else if gy + 18.0 + ph <= bottom - 8.0 {
        (gy + 18.0).clamp(min_y, max_y)
    } else {
        (gy - ph - 18.0).clamp(min_y, max_y)
    };

    Some((
        WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
        Some(target.id()),
    ))
}
