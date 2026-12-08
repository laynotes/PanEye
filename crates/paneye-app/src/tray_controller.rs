use gpui_kit::App;
use gpui_tray::{Icon, Tray};
use paneye_core::{CoreState, PriceDirection, format_menubar};

pub struct TrayRenderCache {
    last_title: Option<String>,
    last_tooltip: Option<String>,
    last_direction: Option<PriceDirection>,
}

impl Default for TrayRenderCache {
    fn default() -> Self {
        Self {
            last_title: None,
            last_tooltip: None,
            last_direction: None,
        }
    }
}

pub fn build_status_dot_icon(direction: PriceDirection) -> gpui_tray::Result<Icon> {
    const SIZE: u32 = 20;
    let [r, g, b] = match direction {
        PriceDirection::Up => [240_u8, 69, 75],
        PriceDirection::Down => [34, 176, 125],
        PriceDirection::Flat | PriceDirection::Offline => [142, 142, 147],
    };

    let mut rgba = vec![0_u8; (SIZE * SIZE * 4) as usize];
    let center = (SIZE as f32 - 1.0) * 0.5;
    let radius = 6.2_f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let alpha = if dist <= radius - 0.8 {
                255
            } else if dist <= radius + 0.8 {
                let t = 1.0 - (dist - (radius - 0.8)) / 1.6;
                (t.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                0
            };

            if alpha > 0 {
                let idx = ((y * SIZE + x) * 4) as usize;
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = alpha;
            }
        }
    }

    Icon::from_rgba(rgba, SIZE, SIZE)
        .scale_factor(2.0)
        .template(false)
        .build()
}

pub fn update_tray(
    tray: &Tray,
    cache: &mut TrayRenderCache,
    state: &CoreState,
    rotate_idx: usize,
    cx: &mut App,
) {
    let summary = format_menubar(state, rotate_idx);

    if cache.last_title.as_deref() != Some(&summary.title) {
        if let Err(err) = tray.set_title(Some(summary.title.as_str()), cx) {
            tracing::warn!(error = %err, "failed to update tray title");
        } else {
            cache.last_title = Some(summary.title);
        }
    }

    if cache.last_tooltip.as_deref() != Some(&summary.tooltip) {
        if let Err(err) = tray.set_tooltip(Some(summary.tooltip.as_str()), cx) {
            tracing::warn!(error = %err, "failed to update tray tooltip");
        } else {
            cache.last_tooltip = Some(summary.tooltip);
        }
    }

    if cache.last_direction != Some(summary.direction) {
        if let Ok(icon) = build_status_dot_icon(summary.direction) {
            if let Err(err) = tray.set_icon(icon, cx) {
                tracing::warn!(error = %err, "failed to update tray icon");
            } else {
                cache.last_direction = Some(summary.direction);
            }
        }
    }
}
