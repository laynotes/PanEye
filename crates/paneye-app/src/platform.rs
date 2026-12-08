use gpui_kit::{App, Bounds, DisplayId, Pixels, Size, WindowBounds, point, px};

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
                let pw: f32 = panel_size.width.into();

                let min_x = left + 8.0;
                let max_x = (right - pw - 8.0).max(min_x);
                let x = (gx - pw * 0.5).clamp(min_x, max_x);
                let y = top + 4.0;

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
