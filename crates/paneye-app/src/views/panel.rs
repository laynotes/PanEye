use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    Bounds, Context, Entity, FocusHandle, KeyDownEvent, Pixels, Point, Render, Subscription,
    Window,
    component::input::{InputEvent, InputState},
    div, prelude::*, px, size,
};

use crate::{
    state::{AppModel, PanelRoute},
    theme::{Palette, sync_gpui_theme},
    views::{
        detail_view::render_detail_view, disclaimer_view::render_disclaimer_view,
        list_view::render_list_view, search_view::render_search_view,
        settings_view::render_settings_view,
    },
};

pub const PANEL_WIDTH: f32 = 304.0;

pub fn target_panel_height(model: &AppModel) -> f32 {
    match &model.route {
        PanelRoute::Disclaimer => 280.0,
        PanelRoute::List => {
            let rows = model.core.watchlist.len().clamp(1, 6) as f32;
            let extra = if model.v2_notice.is_some() { 26.0 } else { 0.0 };
            (rows * 48.0 + 138.0 + extra).clamp(264.0, 452.0)
        }
        PanelRoute::Detail(_) => 396.0,
        PanelRoute::Search => 368.0,
        PanelRoute::Settings => 436.0,
    }
}

pub struct PanelView {
    model: Entity<AppModel>,
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    hover_pos: Option<Point<Pixels>>,
    chart_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    has_been_active: bool,
    #[cfg(target_os = "windows")]
    tray_blur: Option<gpui_kit::Task<()>>,
    last_height: f32,
    _subscriptions: Vec<Subscription>,
}

impl PanelView {
    pub fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::platform::configure_popup_panel_window(window);

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("输入代码或名称，如 茅台 / 00700")
        });

        let (pref, init_h) = {
            let m = model.read(cx);
            (m.core.settings.theme, target_panel_height(m))
        };
        sync_gpui_theme(pref, Some(window), cx);

        let mut subs = Vec::new();
        subs.push(cx.observe(&model, |this, m, cx| {
            let _ = &this.search_input;
            let _ = m;
            cx.notify();
        }));

        subs.push(cx.observe_window_activation(window, |this, window, _cx| {
            if window.is_window_active() {
                this.has_been_active = true;
                #[cfg(target_os = "windows")]
                {
                    this.tray_blur = None;
                }
            } else if this.has_been_active {
                #[cfg(target_os = "windows")]
                if !crate::windows::tray::is_secondary_button_down()
                    && let Some(bounds) = crate::windows::tray::toggle_anchor_bounds_under_cursor()
                {
                    // Explorer takes focus on press and delivers activation on release. The
                    // GPUI blur observer can run after either, so a released button also qualifies.
                    let initial_primary_down = crate::windows::tray::is_primary_button_down();
                    let executor = _cx.background_executor().clone();
                    this.tray_blur = Some(_cx.spawn_in(window, async move |_, cx| {
                        use crate::windows::tray::{
                            BlurStep, TrayBlurTracker, cursor_is_in_tray_bounds,
                            is_primary_button_down, is_secondary_button_down,
                        };
                        use std::time::{Duration, Instant};

                        let poll = Duration::from_millis(12);
                        let mut tracker =
                            TrayBlurTracker::new(initial_primary_down, Instant::now());
                        while tracker.step(
                            cursor_is_in_tray_bounds(&bounds),
                            is_primary_button_down(),
                            is_secondary_button_down(),
                            Instant::now(),
                        ) == BlurStep::KeepWaiting
                        {
                            executor.timer(poll).await;
                        }
                        let _ = cx.update(|window, _| {
                            if !crate::windows::is_foreground_window(window) {
                                window.remove_window();
                            }
                        });
                    }));
                    return;
                }
                window.remove_window();
            }
        }));

        let model_for_search = model.clone();
        let search_state_for_sub = search_input.clone();
        subs.push(cx.subscribe(
            &search_input,
            move |_this, _input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = search_state_for_sub.read(cx).value().to_string();
                    model_for_search.update(cx, |m, cx| m.search_stocks(query, cx));
                }
                InputEvent::PressEnter { .. } => {
                    let query = search_state_for_sub.read(cx).value().to_string();
                    model_for_search.update(cx, |m, cx| {
                        if let Some(first) = m.search_results.first().cloned() {
                            m.add_stock(first.symbol, first.name, first.market, cx);
                            m.route = PanelRoute::List;
                        } else if let Some(sym) = paneye_core::normalize_symbol(&query) {
                            let market = paneye_core::infer_market(&sym);
                            let name = paneye_core::display_code(&sym);
                            m.add_stock(sym, name, market, cx);
                            m.route = PanelRoute::List;
                        }
                        cx.notify();
                    });
                }
                _ => {}
            },
        ));

        let model_for_release = model.clone();
        #[cfg(target_os = "windows")]
        let panel_handle = window.window_handle();
        subs.push(cx.on_release(move |_this, cx| {
            model_for_release.update(cx, |m, _cx| {
                #[cfg(target_os = "windows")]
                if m.panel_window != Some(panel_handle) {
                    return;
                }
                m.panel_window = None;
            });
        }));

        #[cfg(target_os = "windows")]
        let has_been_active =
            window.is_window_active() || crate::windows::is_foreground_window(window);
        #[cfg(not(target_os = "windows"))]
        let has_been_active = false;

        Self {
            model,
            focus_handle,
            search_input,
            hover_pos: None,
            chart_bounds: Rc::new(Cell::new(None)),
            has_been_active,
            #[cfg(target_os = "windows")]
            tray_blur: None,
            last_height: init_h,
            _subscriptions: subs,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            let route = self.model.read(cx).route.clone();
            match route {
                PanelRoute::Search | PanelRoute::Settings | PanelRoute::Detail(_) => {
                    self.model.update(cx, |m, cx| {
                        m.core.selected_symbol = None;
                        m.route = PanelRoute::List;
                        cx.notify();
                    });
                }
                PanelRoute::List | PanelRoute::Disclaimer => {
                    window.remove_window();
                }
            }
        }
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (pref, route, desired_h) = {
            let m = self.model.read(cx);
            (
                m.core.settings.theme,
                m.route.clone(),
                target_panel_height(m),
            )
        };

        if (desired_h - self.last_height).abs() > 1.0 {
            self.last_height = desired_h;
            window.defer(cx, move |window, _| {
                window.resize(size(px(PANEL_WIDTH), px(desired_h)));
            });
        }

        let palette = Palette::resolve(pref, window);

        let body = match route {
            PanelRoute::Disclaimer => render_disclaimer_view(&self.model, palette, cx),
            PanelRoute::List => render_list_view(&self.model, palette, cx),
            PanelRoute::Detail(symbol) => {
                let panel_entity = cx.entity().clone();
                let hover_cb = move |pos: Option<Point<Pixels>>, _window: &mut Window, cx: &mut gpui_kit::App| {
                    panel_entity.update(cx, |this, cx| {
                        if this.hover_pos != pos {
                            this.hover_pos = pos;
                            cx.notify();
                        }
                    });
                };
                render_detail_view(
                    &self.model,
                    &symbol,
                    palette,
                    self.hover_pos,
                    self.chart_bounds.clone(),
                    hover_cb,
                    cx,
                )
            }
            PanelRoute::Search => {
                render_search_view(&self.model, &self.search_input, palette, cx)
            }
            PanelRoute::Settings => render_settings_view(&self.model, palette, cx),
        };

        div()
            .id("paneye-panel-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .bg(palette.panel_bg)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .overflow_hidden()
            .text_color(palette.text)
            .child(body)
    }
}
