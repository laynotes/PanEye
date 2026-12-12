use gpui_kit::{App, Bounds, DisplayId, Pixels, Point, Size, Window, WindowBounds, point, px};

#[allow(dead_code)]
pub fn configure_floating_hud_window(window: &Window) {
    #[cfg(target_os = "macos")]
    {
        crate::macos::configure_floating_hud_window(window);
    }
    #[cfg(target_os = "windows")]
    {
        crate::windows::configure_floating_bar_window(window);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window;
    }
}

pub fn configure_popup_panel_window(window: &Window) {
    #[cfg(target_os = "macos")]
    {
        crate::macos::configure_popup_panel_window(window);
    }
    #[cfg(target_os = "windows")]
    {
        crate::windows::configure_popup_panel_window(window);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window;
    }
}

#[allow(dead_code)]
pub fn start_window_drag(window: &mut Window) {
    #[cfg(target_os = "windows")]
    {
        crate::windows::start_window_drag(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.start_window_move();
    }
}

#[allow(dead_code)]
fn compute_floating_bar_default_origin(
    vis: Bounds<Pixels>,
    pill_size: Size<Pixels>,
    bottom_right: bool,
) -> Point<Pixels> {
    let left: f32 = vis.left().into();
    let right: f32 = vis.right().into();
    let top: f32 = vis.top().into();
    let bottom: f32 = vis.bottom().into();
    let pw: f32 = pill_size.width.into();
    let ph: f32 = pill_size.height.into();

    let x = (right - pw - 16.0).max(left + 8.0);
    let y = if bottom_right {
        (bottom - ph - 14.0).max(top + 8.0)
    } else {
        top + 10.0
    };
    point(px(x), px(y))
}

#[allow(dead_code)]
fn compute_popup_origin_near_anchor(
    vis: Bounds<Pixels>,
    anchor: Bounds<Pixels>,
    panel_size: Size<Pixels>,
) -> Point<Pixels> {
    let left: f32 = vis.left().into();
    let right: f32 = vis.right().into();
    let top: f32 = vis.top().into();
    let bottom: f32 = vis.bottom().into();
    let pw: f32 = panel_size.width.into();
    let ph: f32 = panel_size.height.into();

    let anchor_center_x: f32 = anchor.center().x.into();
    let anchor_top: f32 = anchor.top().into();
    let anchor_bottom: f32 = anchor.bottom().into();

    let min_x = left + 8.0;
    let max_x = (right - pw - 8.0).max(min_x);
    let x = (anchor_center_x - pw * 0.5).clamp(min_x, max_x);

    let min_y = top + 8.0;
    let max_y = (bottom - ph - 8.0).max(min_y);
    let y = if anchor_bottom + 8.0 + ph <= bottom - 8.0 {
        (anchor_bottom + 8.0).clamp(min_y, max_y)
    } else if anchor_top - 8.0 - ph >= top + 8.0 {
        (anchor_top - 8.0 - ph).clamp(min_y, max_y)
    } else {
        (anchor_top - ph * 0.5).clamp(min_y, max_y)
    };

    point(px(x), px(y))
}

#[allow(dead_code)]
fn compute_popup_origin_near_cursor_windows(
    vis: Bounds<Pixels>,
    cursor_x: f32,
    cursor_y: f32,
    panel_size: Size<Pixels>,
) -> Point<Pixels> {
    let left: f32 = vis.left().into();
    let right: f32 = vis.right().into();
    let top: f32 = vis.top().into();
    let bottom: f32 = vis.bottom().into();
    let pw: f32 = panel_size.width.into();
    let ph: f32 = panel_size.height.into();

    let min_x = left + 8.0;
    let max_x = (right - pw - 8.0).max(min_x);
    let x = (cursor_x - pw * 0.5).clamp(min_x, max_x);

    let min_y = top + 8.0;
    let max_y = (bottom - ph - 8.0).max(min_y);
    let y = if cursor_y >= bottom - 24.0 {
        max_y
    } else if cursor_y <= top + 24.0 {
        min_y
    } else if cursor_y + 16.0 + ph <= bottom - 8.0 {
        (cursor_y + 16.0).clamp(min_y, max_y)
    } else {
        (cursor_y - ph - 16.0).clamp(min_y, max_y)
    };

    point(px(x), px(y))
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
            // 夹取范围用整块屏幕，而不是 visible_bounds（工作区）。
            // 工作区是扣掉任务栏之后的区域，而悬浮条经常就停在任务栏上；
            // 用工作区夹取会把它顶上任务栏上方几十像素，表现就是"重启后没记住位置"。
            let full = disp.bounds();
            let left: f32 = full.left().into();
            let right: f32 = full.right().into();
            let top: f32 = full.top().into();
            let bottom: f32 = full.bottom().into();

            let min_x = left + 4.0;
            let max_x = (right - pw - 4.0).max(min_x);
            let min_y = top + 4.0;
            let max_y = (bottom - ph - 4.0).max(min_y);

            let x = (sx as f32).clamp(min_x, max_x);
            let y = (sy as f32).clamp(min_y, max_y);
            return (
                WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), pill_size)),
                Some(disp.id()),
            );
        }
    }

    if let Some(disp) = fallback {
        let origin = compute_floating_bar_default_origin(
            disp.visible_bounds(),
            pill_size,
            cfg!(target_os = "windows"),
        );
        return (
            WindowBounds::Windowed(Bounds::new(origin, pill_size)),
            Some(disp.id()),
        );
    }

    (
        WindowBounds::Windowed(Bounds::new(point(px(100.0), px(40.0)), pill_size)),
        None,
    )
}

#[allow(dead_code)]
pub fn popup_bounds_near_anchor(
    panel_size: Size<Pixels>,
    anchor: Bounds<Pixels>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let center = anchor.center();
    let target = displays
        .iter()
        .find(|d| d.bounds().contains(&center))
        .or(primary.as_ref())
        .or_else(|| displays.first());

    if let Some(disp) = target {
        let origin = compute_popup_origin_near_anchor(disp.visible_bounds(), anchor, panel_size);
        return (
            WindowBounds::Windowed(Bounds::new(origin, panel_size)),
            Some(disp.id()),
        );
    }

    popup_bounds_near_cursor(panel_size, cx)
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
        if let Some(res) = crate::macos::popup_bounds_near_cursor(panel_size, cx) {
            return res;
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some((gx, gy, maybe_id)) = crate::windows::cursor_position_logical(cx) {
            let target = maybe_id
                .and_then(|id| displays.iter().find(|d| d.id() == id))
                .or(fallback_display);
            if let Some(disp) = target {
                let origin = compute_popup_origin_near_cursor_windows(
                    disp.visible_bounds(),
                    gx,
                    gy,
                    panel_size,
                );
                return (
                    WindowBounds::Windowed(Bounds::new(origin, panel_size)),
                    Some(disp.id()),
                );
            }
        }

        if let Some(disp) = fallback_display {
            let vis = disp.visible_bounds();
            let left: f32 = vis.left().into();
            let right: f32 = vis.right().into();
            let top: f32 = vis.top().into();
            let bottom: f32 = vis.bottom().into();
            let pw: f32 = panel_size.width.into();
            let ph: f32 = panel_size.height.into();
            let x = (right - pw - 12.0).max(left + 8.0);
            let y = (bottom - ph - 12.0).max(top + 8.0);
            return (
                WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), panel_size)),
                Some(disp.id()),
            );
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

pub fn main_window_bounds(cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let primary = cx.primary_display();
    let target = primary.as_ref().or_else(|| displays.first());
    if let Some(disp) = target {
        let vis = disp.visible_bounds();
        let left: f32 = vis.left().into();
        let top: f32 = vis.top().into();
        let vis_w: f32 = vis.size.width.into();
        let vis_h: f32 = vis.size.height.into();
        let w = 1280.0_f32.min((vis_w - 40.0).max(960.0));
        let h = 800.0_f32.min((vis_h - 40.0).max(620.0));
        let x = left + ((vis_w - w) * 0.5).max(8.0);
        let y = top + ((vis_h - h) * 0.5).max(8.0);
        return (
            WindowBounds::Windowed(Bounds::new(
                point(px(x), px(y)),
                gpui_kit::size(px(w), px(h)),
            )),
            Some(disp.id()),
        );
    }
    (
        WindowBounds::Windowed(Bounds::new(
            point(px(80.0), px(60.0)),
            gpui_kit::size(px(1280.0), px(800.0)),
        )),
        None,
    )
}

#[cfg(test)]
mod tests {
    use gpui_kit::size;

    use super::*;

    #[test]
    fn windows_default_floating_bar_is_bottom_right_and_clamped() {
        let vis = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1032.0)));
        let pill = size(px(160.0), px(30.0));
        let origin = compute_floating_bar_default_origin(vis, pill, true);
        assert_eq!(f32::from(origin.x), 1920.0 - 160.0 - 16.0);
        assert_eq!(f32::from(origin.y), 1032.0 - 30.0 - 14.0);

        let tiny_vis = Bounds::new(point(px(10.0), px(10.0)), size(px(120.0), px(36.0)));
        let clamped = compute_floating_bar_default_origin(tiny_vis, pill, true);
        assert_eq!(f32::from(clamped.x), 18.0);
        assert_eq!(f32::from(clamped.y), 18.0);
    }

    #[test]
    fn popup_near_anchor_opens_above_bottom_bar_and_below_top_bar() {
        let vis = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1032.0)));
        let panel = size(px(304.0), px(360.0));

        // Floating bar near bottom-right -> popup must open ABOVE it.
        let bottom_anchor = Bounds::new(point(px(1744.0), px(988.0)), size(px(160.0), px(30.0)));
        let above = compute_popup_origin_near_anchor(vis, bottom_anchor, panel);
        assert_eq!(f32::from(above.x), 1920.0 - 304.0 - 8.0);
        assert_eq!(f32::from(above.y), 988.0 - 8.0 - 360.0);

        // Floating bar near top-right -> popup must open BELOW it.
        let top_anchor = Bounds::new(point(px(1744.0), px(12.0)), size(px(160.0), px(30.0)));
        let below = compute_popup_origin_near_anchor(vis, top_anchor, panel);
        assert_eq!(f32::from(below.x), 1920.0 - 304.0 - 8.0);
        assert_eq!(f32::from(below.y), 12.0 + 30.0 + 8.0);
    }

    #[test]
    fn windows_tray_cursor_opens_above_bottom_taskbar_and_below_top_taskbar() {
        let vis = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1032.0)));
        let panel = size(px(304.0), px(360.0));

        // Cursor on bottom taskbar (y = 1055 > vis.bottom = 1032)
        let above = compute_popup_origin_near_cursor_windows(vis, 1850.0, 1055.0, panel);
        assert_eq!(f32::from(above.x), 1920.0 - 304.0 - 8.0);
        assert_eq!(f32::from(above.y), 1032.0 - 360.0 - 8.0);

        // Cursor on top taskbar (y = 16 <= vis.top + 24)
        let below = compute_popup_origin_near_cursor_windows(vis, 1850.0, 16.0, panel);
        assert_eq!(f32::from(below.x), 1920.0 - 304.0 - 8.0);
        assert_eq!(f32::from(below.y), 8.0);
    }
}
