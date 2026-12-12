#![allow(dead_code)]

use gpui_kit::{
    AnyElement, BoxShadow, Context, Entity, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, SharedString, Subscription, Window,
    component::{Icon, IconName},
    div, hsla, prelude::*, px, size,
};
use paneye_core::{PriceDirection, ThemePreference, format_floating_pill};

use crate::{
    platform,
    state::AppModel,
    theme::{Palette, sync_gpui_theme, with_alpha},
};

pub const PILL_HEIGHT: f32 = 30.0;

pub fn target_pill_width(title: &str) -> f32 {
    let text_w: f32 = title
        .chars()
        .map(|c| if c.is_ascii() { 7.2 } else { 12.6 })
        .sum();
    // 固定占位：左右内边距 9*2 + 圆点 7 + 两个 4px 间距 + 关闭按钮 15 = 48，
    // 余 4px 作为文字宽度估算的容差。收窄只压这些固定占位，保证文字区不被切。
    (text_w + 52.0).clamp(104.0, 280.0)
}

/// 窗口尺寸与胶囊严格一致：外面不留透明边距，也没有外投影。
/// 之前为了让外阴影有地方画，窗口比胶囊大了一圈，结果深色任务栏上
/// 那圈阴影被看成"一块放大的背景板"。轮廓改由内阴影画，窗口就不需要留白了。
pub fn window_width(title: &str) -> f32 {
    target_pill_width(title)
}

pub fn window_height() -> f32 {
    PILL_HEIGHT
}

pub struct FloatingPillView {
    model: Entity<AppModel>,
    drag_start: Option<Point<Pixels>>,
    dragged: bool,
    last_width: f32,
    last_theme: ThemePreference,
    _subscriptions: Vec<Subscription>,
}

impl FloatingPillView {
    pub fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        platform::configure_floating_hud_window(window);

        let (pref, init_width) = {
            let m = model.read(cx);
            let summary = format_floating_pill(&m.core, m.rotate_index);
            (m.core.settings.theme, window_width(&summary.title))
        };
        sync_gpui_theme(pref, Some(window), cx);

        let mut subs = Vec::new();
        subs.push(cx.observe(&model, |_, _, cx| {
            cx.notify();
        }));

        subs.push(cx.observe_window_bounds(window, |this, window, cx| {
            let origin = window.bounds().origin;
            let x = f32::from(origin.x).round() as i32;
            let y = f32::from(origin.y).round() as i32;
            this.model.update(cx, |m, cx| {
                m.set_floating_pill_pos(Some((x, y)), cx);
            });
        }));

        let model_for_release = model.clone();
        subs.push(cx.on_release(move |_, cx| {
            model_for_release.update(cx, |m, _| {
                m.floating_pill_window = None;
            });
        }));

        Self {
            model,
            drag_start: None,
            dragged: false,
            last_width: init_width,
            last_theme: pref,
            _subscriptions: subs,
        }
    }
}

impl Render for FloatingPillView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (pref, opacity, summary) = {
            let m = self.model.read(cx);
            (
                m.core.settings.theme,
                m.core.settings.floating_pill_opacity,
                format_floating_pill(&m.core, m.rotate_index),
            )
        };

        if pref != self.last_theme {
            self.last_theme = pref;
            sync_gpui_theme(pref, Some(window), cx);
        }

        let desired_w = window_width(&summary.title);
        if (desired_w - self.last_width).abs() > 6.0 {
            self.last_width = desired_w;
            window.defer(cx, move |window, _| {
                window.resize(size(px(desired_w), px(window_height())));
            });
        }

        let palette = Palette::resolve(pref, window);
        let alpha = (opacity.clamp(70, 100) as f32) / 100.0;
        let bg = with_alpha(palette.panel_bg, alpha);

        // 胶囊轮廓改由"模糊内阴影"承担。
        // 原来用的 border_1() 是一条 1px 实边，落在 15px 圆头上会被逐像素采样成一圈台阶，
        // 放大看就是锯齿/双线；内阴影是 2~3px 的连续过渡，圆头才顺滑，
        // 同时仍能在浅色任务栏上留出一圈轮廓，不至于和背景糊在一起。
        let rim = BoxShadow::new(
            px(0.0),
            px(0.0),
            if palette.dark {
                hsla(0.0, 0.0, 1.0, 0.12)
            } else {
                hsla(0.0, 0.0, 0.0, 0.09)
            },
        )
        .blur_radius(px(2.5))
        .inset();

        let dot_col = match summary.direction {
            PriceDirection::Up => palette.up,
            PriceDirection::Down => palette.down,
            PriceDirection::Flat => palette.dim2,
            PriceDirection::Offline => palette.suspect,
        };

        let span_els: Vec<AnyElement> = summary
            .spans
            .iter()
            .map(|span| {
                let col = match span.direction {
                    PriceDirection::Up => palette.up,
                    PriceDirection::Down => palette.down,
                    PriceDirection::Offline => palette.suspect,
                    PriceDirection::Flat => palette.text,
                };
                // 第一个 span 是名称，后面是价格/涨跌幅；名称常规、数字加粗，层次更清楚。
                let is_label = span.text.chars().any(|c| !c.is_ascii());
                div()
                    .text_color(col)
                    .font_weight(if is_label {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .whitespace_nowrap()
                    .child(SharedString::from(span.text.clone()))
                    .into_any_element()
            })
            .collect();

        let model_close = self.model.clone();

        div()
            .id("paneye-floating-pill")
            .w_full()
            .h_full()
            .px(px(9.0))
            .rounded(px(PILL_HEIGHT * 0.5))
            .bg(bg)
            .shadow(vec![rim])
            .cursor_pointer()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, _cx| {
                    this.drag_start = Some(ev.position);
                    this.dragged = false;
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _cx| {
                if ev.pressed_button == Some(MouseButton::Left)
                    && let Some(start) = this.drag_start
                {
                    let dx: f32 = (ev.position.x - start.x).into();
                    let dy: f32 = (ev.position.y - start.y).into();
                    if dx * dx + dy * dy > 9.0 {
                        this.dragged = true;
                        this.drag_start = None;
                        platform::start_window_drag(window);
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, window, cx| {
                    let was_drag = this.dragged;
                    this.drag_start = None;
                    this.dragged = false;
                    if !was_drag {
                        let pill_bounds = window.bounds();
                        cx.defer(move |cx| {
                            crate::window_manager::toggle_panel_from_anchor(pill_bounds, cx)
                        });
                    }
                }),
            )
            .child(
                div()
                    .size(px(7.0))
                    .flex_shrink_0()
                    .rounded(px(3.5))
                    .bg(dot_col),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .items_center()
                    .text_size(px(12.0))
                    .line_height(px(14.0))
                    .children(span_els),
            )
            .child(
                div()
                    .id("pill-close")
                    .flex_shrink_0()
                    .p(px(2.5))
                    .rounded(px(9.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette.dim2)
                    .hover(|s| s.text_color(palette.up).bg(palette.hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(move |_, _window, cx| {
                        model_close
                            .update(cx, |m, cx| m.set_floating_pill_enabled(false, cx));
                        cx.defer(|cx| {
                            crate::window_manager::sync_floating_pill(cx);
                            crate::state::AppModel::refresh_tray_menu(cx);
                        });
                    })
                    .child(Icon::new(IconName::Close).size(px(10.0))),
            )
    }
}
