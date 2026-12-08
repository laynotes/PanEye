use gpui_kit::App;
use gpui_tray::Icon;
use paneye_core::{CoreState, PriceDirection, format_menubar};

#[cfg(target_os = "macos")]
use crate::macos_status_bar::MacStatusBar;
#[cfg(not(target_os = "macos"))]
use gpui_tray::Tray;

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

pub struct TrayController {
    #[cfg(target_os = "macos")]
    inner: MacStatusBar,
    #[cfg(not(target_os = "macos"))]
    inner: Tray,
    #[cfg(not(target_os = "macos"))]
    last_title: Option<String>,
    #[cfg(not(target_os = "macos"))]
    last_tooltip: Option<String>,
    #[cfg(not(target_os = "macos"))]
    last_direction: Option<PriceDirection>,
}

impl TrayController {
    #[cfg(target_os = "macos")]
    pub fn new_macos(click_tx: tokio::sync::mpsc::UnboundedSender<()>) -> anyhow::Result<Self> {
        Ok(Self {
            inner: MacStatusBar::new(click_tx)?,
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn new_fallback(tray: Tray) -> Self {
        Self {
            inner: tray,
            last_title: None,
            last_tooltip: None,
            last_direction: None,
        }
    }

    pub fn sync_from_state(
        &mut self,
        state: &CoreState,
        rotate_idx: usize,
        _fit_tier: u8,
        _cx: &mut App,
    ) {
        let summary = format_menubar(state, rotate_idx);

        #[cfg(target_os = "macos")]
        {
            self.inner.apply_summary(&summary);
        }

        #[cfg(not(target_os = "macos"))]
        {
            if self.last_title.as_deref() != Some(&summary.title) {
                let arg = if summary.title.is_empty() {
                    None
                } else {
                    Some(summary.title.as_str())
                };
                if self.inner.set_title(arg, _cx).is_ok() {
                    self.last_title = Some(summary.title);
                }
            }
            if self.last_tooltip.as_deref() != Some(&summary.tooltip) {
                if self.inner.set_tooltip(Some(summary.tooltip.as_str()), _cx).is_ok() {
                    self.last_tooltip = Some(summary.tooltip);
                }
            }
            if self.last_direction != Some(summary.direction) {
                if let Ok(icon) = build_status_dot_icon(summary.direction) {
                    if self.inner.set_icon(icon, _cx).is_ok() {
                        self.last_direction = Some(summary.direction);
                    }
                }
            }
        }
    }

    pub fn anchor_rect_cocoa(&self) -> Option<(f64, f64, f64, f64)> {
        #[cfg(target_os = "macos")]
        {
            self.inner.anchor_rect_cocoa()
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    pub fn reset_position_right(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.inner.reset_position_right();
        }
    }

    pub fn close(&mut self, _cx: &mut App) {
        #[cfg(target_os = "macos")]
        {
            self.inner.close();
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = self.inner.close(_cx);
        }
    }
}
