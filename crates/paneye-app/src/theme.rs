use gpui_kit::{
    App, Hsla, Rgba, Window, WindowAppearance,
    component::{Theme, ThemeMode},
    rgb, rgba,
};
use paneye_core::ThemePreference;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// 主题本身是不是深色（有线框类组件要按明暗反过来取色）。
    pub dark: bool,
    pub panel_bg: Rgba,
    pub toolbar_bg: Rgba,
    pub border: Rgba,
    pub divider: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub dim2: Rgba,
    pub hover: Rgba,
    pub pill_active: Rgba,
    pub up: Rgba,
    pub up_bg: Rgba,
    pub up_flash: Rgba,
    pub down: Rgba,
    pub down_bg: Rgba,
    pub down_flash: Rgba,
    pub suspect: Rgba,
    pub badge_bg: Rgba,
    pub chart_bg: Rgba,
    pub crosshair: Rgba,
    pub prev_line: Rgba,
    pub ma5: Rgba,
    pub ma10: Rgba,
    pub ma20: Rgba,
    pub hint_bg: Rgba,
    pub hint_border: Rgba,
    pub hint_text: Rgba,
    pub hint_dim: Rgba,
    pub desktop_bg: Rgba,
    pub desktop_panel: Rgba,
    pub desktop_panel2: Rgba,
    pub desktop_border: Rgba,
    pub desktop_grid: Rgba,
    pub accent: Rgba,
    pub accent_bg: Rgba,
    pub gold: Rgba,
    pub gold_border: Rgba,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            dark: true,
            panel_bg: rgba(0x1c1c1ef2),
            toolbar_bg: rgba(0x00000038),
            border: rgba(0xffffff1a),
            divider: rgba(0xffffff12),
            text: rgb(0xe5e5e7),
            dim: rgb(0x8e8e93),
            dim2: rgb(0x636366),
            hover: rgba(0xffffff14),
            pill_active: rgba(0xffffff29),
            up: rgb(0xf0454b),
            up_bg: rgba(0xf0454b24),
            up_flash: rgba(0xf0454b38),
            down: rgb(0x22b07d),
            down_bg: rgba(0x22b07d24),
            down_flash: rgba(0x22b07d38),
            suspect: rgb(0xf5a623),
            badge_bg: rgba(0xffffff16),
            chart_bg: rgba(0x00000033),
            crosshair: rgba(0xffffff4d),
            prev_line: rgba(0x8e8e938c),
            ma5: rgba(0xffd666e6),
            ma10: rgba(0x5aaaffe6),
            ma20: rgba(0xbe8cffd9),
            hint_bg: rgba(0x1b1f29f2),
            hint_border: rgba(0xffffff26),
            hint_text: rgb(0xf2f2f7),
            hint_dim: rgb(0x9a9aa3),
            desktop_bg: rgb(0x0d0f14),
            desktop_panel: rgb(0x151820),
            desktop_panel2: rgb(0x1b1f29),
            desktop_border: rgb(0x262b36),
            desktop_grid: rgb(0x1e232d),
            accent: rgb(0x5b8cff),
            accent_bg: rgba(0x5b8cff24),
            gold: rgb(0xe0a94a),
            gold_border: rgba(0xe0a94a59),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            panel_bg: rgba(0xf8f8faf7),
            toolbar_bg: rgba(0x0000000a),
            border: rgba(0x0000001a),
            divider: rgba(0x00000012),
            text: rgb(0x1c1c1e),
            dim: rgb(0x6e6e73),
            dim2: rgb(0x8e8e93),
            hover: rgba(0x0000000d),
            pill_active: rgba(0x0000001c),
            up: rgb(0xd93036),
            up_bg: rgba(0xf0454b1c),
            up_flash: rgba(0xf0454b2e),
            down: rgb(0x169b6b),
            down_bg: rgba(0x22b07d1c),
            down_flash: rgba(0x22b07d2e),
            suspect: rgb(0xd98200),
            badge_bg: rgba(0x0000000e),
            chart_bg: rgba(0x00000008),
            crosshair: rgba(0x0000004d),
            prev_line: rgba(0x6e6e738c),
            ma5: rgba(0xd99b00e6),
            ma10: rgba(0x1e7be6e6),
            ma20: rgba(0x8e44dde6),
            hint_bg: rgba(0xfffffff5),
            hint_border: rgba(0x00000024),
            hint_text: rgb(0x1c1c1e),
            hint_dim: rgb(0x6e6e73),
            desktop_bg: rgb(0xf4f6fa),
            desktop_panel: rgb(0xffffff),
            desktop_panel2: rgb(0xeef1f6),
            desktop_border: rgb(0xdde2ec),
            desktop_grid: rgb(0xe8ecf3),
            accent: rgb(0x3b6ef5),
            accent_bg: rgba(0x3b6ef51a),
            gold: rgb(0xb87a00),
            gold_border: rgba(0xb87a004d),
        }
    }

    pub fn resolve(pref: ThemePreference, window: &Window) -> Self {
        let dark = match pref {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn price_color(&self, pct: f64) -> Rgba {
        if pct > 0.0001 {
            self.up
        } else if pct < -0.0001 {
            self.down
        } else {
            self.dim
        }
    }

    pub fn pct_bg(&self, pct: f64) -> Rgba {
        if pct > 0.0001 {
            self.up_bg
        } else if pct < -0.0001 {
            self.down_bg
        } else {
            self.badge_bg
        }
    }
}

pub fn with_alpha(color: Rgba, alpha: f32) -> Hsla {
    let mut hsla: Hsla = color.into();
    hsla.a = alpha;
    hsla
}

pub fn sync_gpui_theme(pref: ThemePreference, window: Option<&mut Window>, cx: &mut App) {
    match pref {
        ThemePreference::System => Theme::sync_system_appearance(window, cx),
        ThemePreference::Dark => Theme::change(ThemeMode::Dark, window, cx),
        ThemePreference::Light => Theme::change(ThemeMode::Light, window, cx),
    }
}
