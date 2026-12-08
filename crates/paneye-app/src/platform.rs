use gpui_kit::{App, Bounds, DisplayId, Pixels, Size, Window, WindowBounds, point, px};

#[allow(dead_code)]
pub fn configure_floating_hud_window(window: &Window) {
    #[cfg(target_os = "macos")]
    {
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
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
    }
}

#[allow(dead_code)]
pub fn floating_pill_bounds(
    pill_size: Size<Pixels>,
    saved_pos: Option<(i32, i32)>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let fallback = primary.as_ref().or_else(|| displays.first());
    let pw: f32 = pill_size.width.into();
    let ph: f32 = pill_size.height.into();

    if let Some((sx, sy)) = saved_pos {
        let pt = point(px(sx as f32), px(sy as f32));
        if let Some(disp) = displays.iter().find(|d| d.bounds().contains(&pt)) {
            let vis = disp.visible_bounds();
            let left: f32 = vis.left().into();
            let right: f32 = vis.right().into();
            let top: f32 = vis.top().into();
            let bottom: f32 = vis.bottom().into();

            let min_x = left + 8.0;
            let max_x = (right - pw - 8.0).max(min_x);
            let min_y = top + 4.0;
            let max_y = (bottom - ph - 8.0).max(min_y);

            let x = (sx as f32).clamp(min_x, max_x);
            let y = (sy as f32).clamp(min_y, max_y);
            return (
                WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), pill_size)),
                Some(disp.id()),
            );
        }
    }

    if let Some(disp) = fallback {
        let vis = disp.visible_bounds();
        let right: f32 = vis.right().into();
        let top: f32 = vis.top().into();
        let x = (right - pw - 16.0).max(8.0);
        let y = top + 10.0;
        return (
            WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), pill_size)),
            Some(disp.id()),
        );
    }

    (
        WindowBounds::Windowed(Bounds::new(point(px(100.0), px(40.0)), pill_size)),
        None,
    )
}

pub fn popup_bounds_below_status_item(
    panel_size: Size<Pixels>,
    anchor_cocoa: Option<(f64, f64, f64, f64)>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    if let Some((ax, ay, aw, ah)) = anchor_cocoa {
        let displays = cx.displays();
        let primary = cx.primary_display();
        if let Some(primary_disp) = primary.as_ref().or_else(|| displays.first()) {
            let primary_h: f32 = primary_disp.bounds().size.height.into();
            let center_x = (ax + aw * 0.5) as f32;
            let top_y = primary_h - (ay + ah) as f32 + 4.0;
            let anchor_pt = point(px(center_x), px(top_y.max(4.0)));

            let target = displays
                .iter()
                .find(|d| d.bounds().contains(&anchor_pt))
                .or(Some(primary_disp));

            if let Some(disp) = target {
                let vis = disp.visible_bounds();
                let left: f32 = vis.left().into();
                let right: f32 = vis.right().into();
                let top: f32 = vis.top().into();
                let pw: f32 = panel_size.width.into();

                let min_x = left + 8.0;
                let max_x = (right - pw - 8.0).max(min_x);
                let x = (center_x - pw * 0.5).clamp(min_x, max_x);
                let y = top + 4.0;

                return (
                    WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
                    Some(disp.id()),
                );
            }
        }
    }
    popup_bounds_near_cursor(panel_size, cx)
}

pub fn popup_bounds_near_cursor(
    panel_size: Size<Pixels>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let fallback_display = primary.as_ref().or_else(|| displays.first());

    #[cfg(target_os = "macos")]
    {
        if let Some(primary_disp) = primary.as_ref().or(fallback_display) {
            let primary_h: f32 = primary_disp.bounds().size.height.into();
            let cursor = objc2_app_kit::NSEvent::mouseLocation();
            let gx = cursor.x as f32;
            let gy = primary_h - cursor.y as f32;
            let gp = point(px(gx), px(gy));

            let target = displays
                .iter()
                .find(|d| d.bounds().contains(&gp))
                .or(fallback_display);

            if let Some(disp) = target {
                let vis = disp.visible_bounds();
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

                return (
                    WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
                    Some(disp.id()),
                );
            }
        }
    }

    if let Some(disp) = fallback_display {
        let vis = disp.visible_bounds();
        let right: f32 = vis.right().into();
        let top: f32 = vis.top().into();
        let pw: f32 = panel_size.width.into();
        let x = (right - pw - 16.0).max(8.0);
        let y = top + 4.0;
        return (
            WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
            Some(disp.id()),
        );
    }

    (
        WindowBounds::Windowed(Bounds::new(point(px(100.0), px(32.0)), panel_size)),
        None,
    )
}

pub fn popup_bounds_top_right(
    panel_size: Size<Pixels>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let target = primary.as_ref().or_else(|| displays.first());
    if let Some(disp) = target {
        let vis = disp.visible_bounds();
        let right: f32 = vis.right().into();
        let top: f32 = vis.top().into();
        let pw: f32 = panel_size.width.into();
        let x = (right - pw - 16.0).max(8.0);
        let y = top + 6.0;
        return (
            WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
            Some(disp.id()),
        );
    }
    (
        WindowBounds::Windowed(Bounds::new(point(px(100.0), px(32.0)), panel_size)),
        None,
    )
}
