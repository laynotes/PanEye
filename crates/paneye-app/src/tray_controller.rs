use gpui_kit::App;
use paneye_core::MenubarSummary;
#[cfg(not(target_os = "windows"))]
use {gpui_tray::Icon, paneye_core::PriceDirection};

#[cfg(target_os = "macos")]
use crate::macos::status_bar::{MacStatusBar, MacStatusEvent};
#[cfg(not(target_os = "macos"))]
use gpui_tray::Tray;

#[cfg(not(target_os = "windows"))]
pub fn build_status_dot_icon(direction: PriceDirection) -> gpui_tray::Result<Icon> {
    {
        const SIZE: u32 = 20;
        let [r, g, b] = match direction {
            PriceDirection::Up => [240_u8, 69, 75],
            PriceDirection::Down => [34, 176, 125],
            PriceDirection::Offline => [245, 166, 35],
            PriceDirection::Flat => [142, 142, 147],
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
}

pub struct TrayController {
    #[cfg(target_os = "macos")]
    inner: MacStatusBar,
    #[cfg(not(target_os = "macos"))]
    inner: Tray,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    last_title: Option<String>,
    #[cfg(not(target_os = "macos"))]
    last_tooltip: Option<String>,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    last_direction: Option<PriceDirection>,
}

impl TrayController {
    #[cfg(target_os = "macos")]
    pub fn new_macos(event_tx: tokio::sync::mpsc::UnboundedSender<MacStatusEvent>) -> anyhow::Result<Self> {
        Ok(Self {
            inner: MacStatusBar::new(event_tx)?,
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn new_fallback(tray: Tray) -> Self {
        Self {
            inner: tray,
            #[cfg(not(target_os = "windows"))]
            last_title: None,
            last_tooltip: None,
            #[cfg(not(target_os = "windows"))]
            last_direction: None,
        }
    }

    pub fn sync_summary(&mut self, summary: &MenubarSummary, _cx: &mut App) {
        #[cfg(target_os = "macos")]
        {
            self.inner.apply_summary(summary);
        }

        #[cfg(not(target_os = "macos"))]
        {
            #[cfg(not(target_os = "windows"))]
            if self.last_title.as_deref() != Some(&summary.title) {
                let arg = if summary.title.is_empty() {
                    None
                } else {
                    Some(summary.title.as_str())
                };
                if self.inner.set_title(arg, _cx).is_ok() {
                    self.last_title = Some(summary.title.clone());
                }
            }
            let tip = if summary.tooltip.starts_with("盘眼") {
                summary.tooltip.clone()
            } else {
                format!("盘眼 PanEye · {}", summary.tooltip)
            };
            if self.last_tooltip.as_deref() != Some(&tip) {
                if self.inner.set_tooltip(Some(tip.as_str()), _cx).is_ok() {
                    self.last_tooltip = Some(tip);
                }
            }
            #[cfg(not(target_os = "windows"))]
            if self.last_direction != Some(summary.direction) {
                if let Ok(icon) = build_status_dot_icon(summary.direction) {
                    if self.inner.set_icon(icon, _cx).is_ok() {
                        self.last_direction = Some(summary.direction);
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn sync_display_mode(&mut self, _mode: paneye_core::DisplayMode) {
        #[cfg(target_os = "macos")]
        {
            self.inner.sync_display_mode(_mode);
        }
    }

    #[allow(dead_code)]
    pub fn refresh_menu(&mut self, _cx: &mut App) {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = self.inner.refresh_menu(_cx);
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

    /// macOS 菜单栏专用；Windows 托盘没有"位置"概念，由任务栏看盘偏移接管。
    #[cfg(target_os = "macos")]
    pub fn reset_position_right(&mut self) {
        self.inner.reset_position_right();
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
