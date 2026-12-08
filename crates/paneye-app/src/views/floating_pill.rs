#![allow(dead_code)]

use gpui_kit::{
    AnyElement, Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Render, SharedString, Subscription, Window,
    component::{Icon, IconName},
    div, prelude::*, px, size,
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
    (text_w + 62.0).clamp(104.0, 280.0)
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
            (m.core.settings.theme, target_pill_width(&summary.title))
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

        let desired_w = target_pill_width(&summary.title);
        if (desired_w - self.last_width).abs() > 6.0 {
            self.last_width = desired_w;
            window.defer(cx, move |window, _| {
                window.resize(size(px(desired_w), px(PILL_HEIGHT)));
            });
        }

        let palette = Palette::resolve(pref, window);
        let alpha = (opacity.clamp(70, 100) as f32) / 100.0;
        let bg = with_alpha(palette.panel_bg, alpha);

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
                div()
                    .text_color(col)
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
            .px(px(10.0))
            .rounded(px(PILL_HEIGHT * 0.5))
            .bg(bg)
            .border_1()
            .border_color(palette.border)
            .cursor_pointer()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, _cx| {
                    this.drag_start = Some(ev.position);
                    this.dragged = false;
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    if let Some(start) = this.drag_start {
                        let dx: f32 = (ev.position.x - start.x).into();
                        let dy: f32 = (ev.position.y - start.y).into();
                        if dx * dx + dy * dy > 9.0 {
                            this.dragged = true;
                            this.drag_start = None;
                            platform::start_window_drag(window);
                        }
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
                    .p(px(3.0))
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
                        model_close.update(cx, |m, cx| m.set_floating_pill_enabled(false, cx));
                        cx.defer(|cx| {
                            crate::window_manager::sync_floating_pill(cx);
                            crate::state::AppModel::refresh_tray_menu(cx);
                        });
                    })
                    .child(Icon::new(IconName::Close).size(px(10.0))),
            )
    }
}
