use std::{cell::Cell, rc::Rc};

use chrono::{FixedOffset, TimeZone, Utc};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    MouseButton, Pixels, Point, Render, SharedString, Subscription, Window,
    assets::IconName as AssetIconName,
    component::{
        Icon, IconName, TitleBar,
        input::{Input, InputEvent, InputState},
    },
    div, prelude::*, px,
};
use paneye_core::{
    FlashDirection, KlinePeriod, Market, SortMode, ThemePreference, TradeSide, TradingCalendar,
    board_label_zh, compute_order_book_ratio, display_code, fmt_amount, fmt_chg, fmt_pct,
    fmt_price_commas, fmt_volume,
};

use crate::{
    state::{AppModel, MarketFilter},
    theme::{Palette, sync_gpui_theme, with_alpha},
    views::{
        chart_canvas::{DesktopChartOptions, render_desktop_chart_with_overlays},
        drag::{DraggedStock, DraggedStockPreview, sort_indicator},
        settings_view::render_settings_view,
    },
};

pub struct MainWindowView {
    model: Entity<AppModel>,
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    search_dropdown_open: bool,
    show_settings_drawer: bool,
    chart_expanded: bool,
    hover_pos: Option<Point<Pixels>>,
    chart_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    last_theme: ThemePreference,
    _subscriptions: Vec<Subscription>,
}

impl MainWindowView {
    pub fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let search_input = cx.new(|wcx| {
            InputState::new(window, wcx).placeholder("搜索代码 / 名称，添加到自选…")
        });

        let pref = model.read(cx).core.settings.theme;
        sync_gpui_theme(pref, Some(window), cx);

        let mut subs = Vec::new();
        subs.push(cx.observe(&model, |_, _, cx| {
            cx.notify();
        }));
        subs.push(cx.observe_window_bounds(window, |_, _, cx| {
            cx.notify();
        }));

        let model_for_search = model.clone();
        let search_state_for_sub = search_input.clone();
        subs.push(cx.subscribe(
            &search_input,
            move |this, _input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = search_state_for_sub.read(cx).value().to_string();
                    this.search_dropdown_open = !query.trim().is_empty();
                    model_for_search.update(cx, |m, cx| m.search_stocks(query, cx));
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let query = search_state_for_sub.read(cx).value().to_string();
                    let added_sym = model_for_search.update(cx, |m, cx| {
                        if let Some(first) = m.search_results.first().cloned() {
                            m.add_stock(first.symbol.clone(), first.name, first.market, cx);
                            m.select_main_stock(first.symbol.clone(), cx);
                            Some(first.symbol)
                        } else if let Some(sym) = paneye_core::normalize_symbol(&query) {
                            let market = paneye_core::infer_market(&sym);
                            let name = paneye_core::display_code(&sym);
                            m.add_stock(sym.clone(), name, market, cx);
                            m.select_main_stock(sym.clone(), cx);
                            Some(sym)
                        } else {
                            None
                        }
                    });
                    if added_sym.is_some() {
                        this.search_dropdown_open = false;
                        AppModel::sync_tray(cx);
                        cx.notify();
                    }
                }
                _ => {}
            },
        ));

        let model_for_release = model.clone();
        subs.push(cx.on_release(move |_, cx| {
            model_for_release.update(cx, |m, _| {
                m.main_window = None;
                m.main_window_opening = false;
            });
        }));

        Self {
            model,
            focus_handle,
            search_input,
            search_dropdown_open: false,
            show_settings_drawer: false,
            chart_expanded: false,
            hover_pos: None,
            chart_bounds: Rc::new(Cell::new(None)),
            last_theme: pref,
            _subscriptions: subs,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            if self.search_dropdown_open {
                self.search_dropdown_open = false;
                cx.notify();
            } else if self.show_settings_drawer {
                self.show_settings_drawer = false;
                cx.notify();
            } else if self.chart_expanded {
                self.chart_expanded = false;
                cx.notify();
            }
        }
    }

    fn render_titlebar(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model_refresh = self.model.clone();
        let search_active = self.search_dropdown_open;
        let settings_active = self.show_settings_drawer;

        TitleBar::new()
            .h(px(44.0))
            .bg(palette.desktop_panel)
            .border_b_1()
            .border_color(palette.desktop_border)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .pr(px(14.0))
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                gpui_kit::img("brand/paneye-icon.png")
                                    .size(px(26.0))
                                    .object_fit(gpui_kit::ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(palette.text)
                                    .child("盘眼"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(palette.dim2)
                                    .child("自选股看盘"),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("main-search-box")
                            .w(px(260.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                let has_query =
                                    !this.search_input.read(cx).value().trim().is_empty();
                                if has_query && !this.search_dropdown_open {
                                    this.search_dropdown_open = true;
                                    cx.notify();
                                }
                            }))
                            .rounded(px(7.0))
                            .border_1()
                            .border_color(if search_active {
                                palette.accent
                            } else {
                                palette.desktop_border
                            })
                            .bg(palette.desktop_bg)
                            .child(
                                Input::new(&self.search_input)
                                    .cleanable(true)
                                    .prefix(
                                        Icon::new(IconName::Search)
                                            .size(px(12.5))
                                            .text_color(palette.dim2),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("main-refresh-btn")
                            .size(px(30.0))
                            .rounded(px(7.0))
                            .bg(palette.desktop_panel2)
                            .border_1()
                            .border_color(palette.desktop_border)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(palette.dim)
                            .hover(|s| s.text_color(palette.text).border_color(palette.accent))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, _window, cx| {
                                model_refresh.update(cx, |m, cx| {
                                    m.refresh_now(cx);
                                    if let Some(sym) = m.main_active_symbol.clone() {
                                        let period = m.main_chart_period;
                                        m.load_chart_for(sym.clone(), period, true, cx);
                                        m.load_trades_for(sym, true, cx);
                                    }
                                });
                            })
                            .child(Icon::new(IconName::RefreshCw).size(px(13.5))),
                    )
                    .child(
                        div()
                            .id("main-settings-btn")
                            .size(px(30.0))
                            .rounded(px(7.0))
                            .bg(if settings_active {
                                palette.accent_bg
                            } else {
                                palette.desktop_panel2
                            })
                            .border_1()
                            .border_color(if settings_active {
                                palette.accent
                            } else {
                                palette.desktop_border
                            })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(if settings_active {
                                palette.accent
                            } else {
                                palette.dim
                            })
                            .hover(|s| s.text_color(palette.text).border_color(palette.accent))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings_drawer = !this.show_settings_drawer;
                                if this.show_settings_drawer {
                                    this.search_dropdown_open = false;
                                }
                                cx.notify();
                            }))
                            .child(Icon::new(IconName::Settings).size(px(13.5))),
                    ),
            )
            .into_any_element()
    }

    fn render_watchlist_sidebar(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let ordered = model.core.ordered_watchlist();
        let active_sym = model.main_active_symbol.clone();
        let filter = model.main_filter;
        let sort_mode = model.core.settings.sort_mode;
        let calendar = TradingCalendar::shared();
        let now = Utc::now();
        let markets: Vec<_> = ordered.iter().map(|w| w.market).collect();
        let overall = calendar.overall_state(&markets, now);
        let auto_allowed = model.is_auto_poll_allowed(now);
        let offline = model.core.offline;

        let filtered: Vec<_> = ordered
            .iter()
            .copied()
            .filter(|item| filter.matches(item.market))
            .collect();

        let total_count = ordered.len();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(filtered.len());
        for (row_idx, item) in filtered.into_iter().enumerate() {
            let sym = item.symbol.clone();
            let sym_drag = sym.clone();
            let sym_over = sym.clone();
            let sym_drop = sym.clone();
            let quote = model.core.quotes.get(&sym);
            let name = quote
                .map(|q| q.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| item.name.clone());
            let name_drag = name.clone();
            let code_lower = sym.to_ascii_lowercase();
            let is_active = active_sym.as_deref() == Some(&sym);

            let (price_str, pct_str, price_col, pct_bg) = if let Some(q) = quote {
                let pct = q.pct_change();
                (
                    fmt_price_commas(q.price, q.market),
                    fmt_pct(pct),
                    palette.price_color(pct),
                    palette.pct_bg(pct),
                )
            } else {
                ("--".to_string(), "--".to_string(), palette.dim, palette.badge_bg)
            };

            let flash_bg = model
                .flash_map
                .get(&sym)
                .map(|(dir, _)| match dir {
                    FlashDirection::Up => palette.up_flash,
                    FlashDirection::Down => palette.down_flash,
                });

            let row_bg = if is_active {
                Some(palette.accent_bg)
            } else {
                flash_bg
            };

            let badge = match item.market {
                Market::Hk => Some("HK"),
                Market::Index => Some("指"),
                Market::A => None,
            };

            let model_click = self.model.clone();
            let model_drop = self.model.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("main-wl-{sym}")))
                    .w_full()
                    .pl(px(8.0))
                    .pr(px(14.0))
                    .py(px(8.0))
                    .border_l_2()
                    .border_color(if is_active {
                        palette.accent
                    } else {
                        gpui_kit::rgba(0x00000000)
                    })
                    .when_some(row_bg, |el, bg| el.bg(bg))
                    .hover(|s| {
                        if is_active {
                            s
                        } else {
                            s.bg(palette.hover)
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .on_click(move |_, _window, cx| {
                        model_click.update(cx, |m, cx| {
                            m.select_main_stock(sym.clone(), cx);
                        });
                    })
                    .on_drag(
                        DraggedStock {
                            symbol: sym_drag,
                            name: name_drag,
                            from_idx: row_idx,
                        },
                        move |dragged, _, _, cx| {
                            cx.stop_propagation();
                            cx.new(|_| DraggedStockPreview::new(dragged, palette, true))
                        },
                    )
                    .drag_over::<DraggedStock>(move |style, dragged, _, _| {
                        if dragged.symbol == sym_over {
                            style
                        } else if dragged.from_idx < row_idx {
                            style
                                .bg(palette.accent_bg)
                                .border_b_2()
                                .border_color(palette.accent)
                        } else {
                            style
                                .bg(palette.accent_bg)
                                .border_t_2()
                                .border_color(palette.accent)
                        }
                    })
                    .on_drop(move |dragged: &DraggedStock, _, cx| {
                        if dragged.symbol != sym_drop {
                            model_drop.update(cx, |m, cx| {
                                m.reorder_stock(&dragged.symbol, &sym_drop, cx);
                            });
                            AppModel::sync_tray(cx);
                        }
                    })
                    .child(
                        div()
                            .opacity(0.45)
                            .flex()
                            .items_center()
                            .child(
                                Icon::new(AssetIconName::GripVertical)
                                    .size(px(10.0))
                                    .text_color(palette.dim2),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text)
                                            .truncate()
                                            .child(SharedString::from(name)),
                                    )
                                    .when_some(badge, |el, b| {
                                        el.child(
                                            div()
                                                .px(px(3.0))
                                                .rounded(px(3.0))
                                                .border_1()
                                                .border_color(palette.gold_border)
                                                .text_size(px(9.0))
                                                .text_color(palette.gold)
                                                .child(b),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(palette.dim2)
                                    .child(SharedString::from(code_lower)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(68.0))
                            .flex()
                            .justify_end()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(price_col)
                            .child(SharedString::from(price_str)),
                    )
                    .child(
                        div()
                            .w(px(58.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(pct_bg)
                            .flex()
                            .justify_end()
                            .px(px(4.0))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(price_col)
                            .child(SharedString::from(pct_str)),
                    )
                    .into_any_element(),
            );
        }

        let filter_tabs: Vec<AnyElement> = MarketFilter::ALL
            .iter()
            .map(|&f| {
                let m_filter = self.model.clone();
                let active = filter == f;
                div()
                    .id(SharedString::from(format!("main-filter-{}", f.label_zh())))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .border_1()
                    .border_color(if active {
                        with_alpha(palette.accent, 0.35).into()
                    } else {
                        gpui_kit::rgba(0x00000000)
                    })
                    .bg(if active {
                        palette.accent_bg
                    } else {
                        gpui_kit::rgba(0x00000000)
                    })
                    .text_color(if active { palette.accent } else { palette.dim })
                    .hover(|s| s.text_color(palette.text))
                    .on_click(move |_, _, cx| {
                        m_filter.update(cx, |m, cx| m.set_main_filter(f, cx));
                    })
                    .child(f.label_zh())
                    .into_any_element()
            })
            .collect();

        let foot_dot_col = if offline {
            palette.suspect
        } else if auto_allowed && overall.is_live() {
            palette.down
        } else {
            palette.dim2
        };

        let age_suffix = model
            .core
            .last_updated_ts
            .map(|ts| {
                let diff = (now.timestamp() - ts).max(0);
                if diff < 60 {
                    format!("{diff}s 前更新")
                } else {
                    format!("{}m 前更新", diff / 60)
                }
            })
            .unwrap_or_else(|| "待刷新".to_string());

        let foot_text = if offline {
            format!("网络离线 · {age_suffix}")
        } else if !auto_allowed {
            format!("非轮询时段暂停 · {age_suffix}")
        } else if overall.is_live() {
            format!("正在接收行情 · {age_suffix}")
        } else {
            format!("{} · {age_suffix}", overall.label_zh())
        };

        let search_focus = self.search_input.clone();
        let m_sort_manual = self.model.clone();
        let m_sort_price = self.model.clone();
        let m_sort_pct = self.model.clone();
        let manual_active = sort_mode == SortMode::Manual;
        let price_active = matches!(sort_mode, SortMode::PriceAsc | SortMode::PriceDesc);
        let pct_active = matches!(sort_mode, SortMode::PctAsc | SortMode::PctDesc);

        div()
            .w(px(292.0))
            .flex_shrink_0()
            .h_full()
            .bg(palette.desktop_panel)
            .border_r_1()
            .border_color(palette.desktop_border)
            .flex()
            .flex_col()
            .min_h(px(0.0))
            .child(
                div()
                    .h(px(40.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text)
                            .child("我的自选"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(palette.desktop_panel2)
                            .border_1()
                            .border_color(palette.desktop_border)
                            .text_size(px(11.0))
                            .text_color(palette.dim)
                            .child(SharedString::from(total_count.to_string())),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(10.0))
                    .pt(px(8.0))
                    .pb(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .children(filter_tabs)
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("main-focus-add")
                            .px(px(7.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_size(px(11.0))
                            .text_color(palette.accent)
                            .hover(|s| s.bg(palette.accent_bg))
                            .on_click(move |_, window, cx| {
                                search_focus.focus_handle(cx).focus(window, cx);
                            })
                            .child("+ 添加"),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(14.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(10.0))
                    .text_color(palette.dim2)
                    .child(
                        div()
                            .id("main-sort-manual")
                            .flex_1()
                            .cursor_pointer()
                            .text_color(if manual_active {
                                palette.text
                            } else {
                                palette.dim2
                            })
                            .hover(|s| s.text_color(palette.text))
                            .on_click(move |_, _, cx| {
                                m_sort_manual.update(cx, |m, cx| {
                                    m.set_sort_mode(SortMode::Manual, cx);
                                });
                            })
                            .child("名称 / 代码"),
                    )
                    .child(
                        div()
                            .id("main-sort-price")
                            .w(px(68.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(2.0))
                            .text_color(if price_active {
                                palette.accent
                            } else {
                                palette.dim2
                            })
                            .hover(|s| s.text_color(palette.text))
                            .on_click(move |_, _, cx| {
                                m_sort_price.update(cx, |m, cx| {
                                    m.set_sort_mode(sort_mode.toggle_price(), cx);
                                });
                            })
                            .child("最新价")
                            .child(sort_indicator(
                                sort_mode == SortMode::PriceAsc,
                                sort_mode == SortMode::PriceDesc,
                                palette,
                            )),
                    )
                    .child(
                        div()
                            .id("main-sort-pct")
                            .w(px(58.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(2.0))
                            .text_color(if pct_active {
                                palette.accent
                            } else {
                                palette.dim2
                            })
                            .hover(|s| s.text_color(palette.text))
                            .on_click(move |_, _, cx| {
                                m_sort_pct.update(cx, |m, cx| {
                                    m.set_sort_mode(sort_mode.toggle_pct(), cx);
                                });
                            })
                            .child("涨跌幅")
                            .child(sort_indicator(
                                sort_mode == SortMode::PctAsc,
                                sort_mode == SortMode::PctDesc,
                                palette,
                            )),
                    ),
            )
            .child(
                div()
                    .id("main-wl-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |el| {
                        el.child(
                            div()
                                .py(px(36.0))
                                .flex()
                                .justify_center()
                                .text_size(px(12.0))
                                .text_color(palette.dim2)
                                .child("当前筛选暂无自选股"),
                        )
                    })
                    .children(rows),
            )
            .child(
                div()
                    .h(px(34.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .border_t_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(foot_dot_col))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.dim2)
                            .child(SharedString::from(foot_text)),
                    ),
            )
            .into_any_element()
    }

    fn render_center_workspace(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let active_sym = model
            .main_active_symbol
            .clone()
            .or_else(|| model.core.watchlist.first().map(|w| w.symbol.clone()));
        let open_tabs = model.open_tabs.clone();
        let can_close_tab = open_tabs.len() > 1;
        let period = model.main_chart_period;
        let show_ma = model.main_show_ma;
        let show_vol = model.main_show_vol;
        let show_crosshair = model.main_show_crosshair;
        let is_loading_chart = model.is_loading_chart;
        let chart_err = model.chart_error.clone();

        let tab_els: Vec<AnyElement> = open_tabs
            .into_iter()
            .map(|sym| {
                let is_active = active_sym.as_deref() == Some(&sym);
                let quote = model.core.quotes.get(&sym);
                let name = quote
                    .map(|q| q.name.clone())
                    .filter(|n| !n.is_empty())
                    .or_else(|| {
                        model
                            .core
                            .watchlist
                            .iter()
                            .find(|w| w.symbol == sym)
                            .map(|w| w.name.clone())
                    })
                    .unwrap_or_else(|| display_code(&sym));
                let dot_col = quote
                    .map(|q| palette.price_color(q.pct_change()))
                    .unwrap_or(palette.dim2);

                let m_select = self.model.clone();
                let m_close = self.model.clone();
                let sym_sel = sym.clone();
                let sym_cls = sym.clone();

                div()
                    .id(SharedString::from(format!("main-tab-{sym}")))
                    .h_full()
                    .px(px(14.0))
                    .border_r_1()
                    .border_color(palette.desktop_border)
                    .bg(if is_active {
                        palette.desktop_bg
                    } else {
                        palette.desktop_panel
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .on_click(move |_, _, cx| {
                        m_select.update(cx, |m, cx| m.select_main_stock(sym_sel.clone(), cx));
                    })
                    .child(div().size(px(6.0)).rounded_full().bg(dot_col))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(if is_active { palette.text } else { palette.dim })
                            .child(SharedString::from(name)),
                    )
                    .when(can_close_tab, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("main-tab-close-{sym}")))
                                .ml(px(2.0))
                                .p(px(2.0))
                                .rounded(px(3.0))
                                .text_color(palette.dim2)
                                .hover(|s| s.text_color(palette.text).bg(palette.hover))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(move |_, _, cx| {
                                    m_close.update(cx, |m, cx| m.close_main_tab(&sym_cls, cx));
                                })
                                .child(Icon::new(IconName::Close).size(px(10.0))),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let Some(sym) = active_sym else {
            return div()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .bg(palette.desktop_bg)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(palette.dim)
                .child("请先从右上角搜索添加自选股")
                .into_any_element();
        };

        let quote = model.core.quotes.get(&sym);
        let item = model.core.watchlist.iter().find(|w| w.symbol == sym);
        let market = quote
            .map(|q| q.market)
            .or_else(|| item.map(|i| i.market))
            .unwrap_or_else(|| paneye_core::infer_market(&sym));
        let name = quote
            .map(|q| q.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| item.map(|i| i.name.clone()))
            .unwrap_or_else(|| display_code(&sym));
        let board = board_label_zh(&sym, market);
        let subtitle = format!("{} · {}", display_code(&sym), board);

        let (price_s, chg_pct_s, price_col, open_s, high_s, low_s, prev_s, vol_s, amt_s, turn_s, pe_s, cur_price) =
            if let Some(q) = quote {
                let pct = q.pct_change();
                let chg = q.change();
                (
                    fmt_price_commas(q.price, q.market),
                    format!("{}  {}", fmt_chg(chg), fmt_pct(pct)),
                    palette.price_color(pct),
                    fmt_price_commas(q.open, q.market),
                    fmt_price_commas(q.high, q.market),
                    fmt_price_commas(q.low, q.market),
                    fmt_price_commas(q.prev_close, q.market),
                    fmt_volume(q.volume, q.market),
                    fmt_amount(q.amount),
                    q.turnover_pct
                        .map(|v| format!("{v:.2}%"))
                        .unwrap_or_else(|| "--".to_string()),
                    q.pe_ratio
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "--".to_string()),
                    q.price,
                )
            } else {
                (
                    "--".into(),
                    "--  --".into(),
                    palette.dim,
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    "--".into(),
                    0.0,
                )
            };

        let period_order = [
            KlinePeriod::Minute,
            KlinePeriod::Day,
            KlinePeriod::Week,
            KlinePeriod::Month,
            KlinePeriod::Min5,
        ];
        let period_tabs: Vec<AnyElement> = period_order
            .into_iter()
            .map(|p| {
                let active = p == period;
                let m_p = self.model.clone();
                div()
                    .id(SharedString::from(format!("main-period-{}", p.label_zh())))
                    .px(px(11.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .border_1()
                    .border_color(if active {
                        palette.desktop_border
                    } else {
                        gpui_kit::rgba(0x00000000)
                    })
                    .when(active, |el| el.bg(palette.desktop_panel2))
                    .text_color(if active { palette.text } else { palette.dim })
                    .hover(|s| s.text_color(palette.text))
                    .on_click(move |_, _, cx| {
                        m_p.update(cx, |m, cx| m.set_main_chart_period(p, cx));
                    })
                    .child(p.label_zh())
                    .into_any_element()
            })
            .collect();

        let m_ma = self.model.clone();
        let m_vol = self.model.clone();
        let m_cross = self.model.clone();

        let chart_data = model.core.chart_cache.get(&(sym.clone(), period)).cloned();
        let sym_retry = sym.clone();
        let m_retry = self.model.clone();
        let view_for_hover = cx.entity().clone();
        let view_for_leave = cx.entity().clone();
        let view_for_resize = cx.entity().clone();

        let chart_body = if let Some(data) = chart_data {
            div()
                .id("main-chart-hover-box")
                .size_full()
                .on_mouse_move(move |ev, _window, cx| {
                    let pos = ev.position;
                    view_for_hover.update(cx, |this, cx| {
                        if this.hover_pos != Some(pos) {
                            this.hover_pos = Some(pos);
                            cx.notify();
                        }
                    });
                })
                .on_hover(move |hovered, _window, cx| {
                    if !hovered {
                        view_for_leave.update(cx, |this, cx| {
                            if this.hover_pos.is_some() {
                                this.hover_pos = None;
                                cx.notify();
                            }
                        });
                    }
                })
                .child(render_desktop_chart_with_overlays(
                    data,
                    market,
                    period,
                    cur_price,
                    palette,
                    DesktopChartOptions {
                        show_ma,
                        show_vol,
                        show_crosshair,
                        hover_pos: self.hover_pos,
                        bounds_sink: self.chart_bounds.clone(),
                    },
                    move |window, cx| {
                        let view = view_for_resize.clone();
                        window.defer(cx, move |_, cx| {
                            view.update(cx, |_, cx| cx.notify());
                        });
                    },
                ))
                .into_any_element()
        } else if is_loading_chart {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .text_color(palette.dim)
                .child("正在加载行情图表…")
                .into_any_element()
        } else {
            let msg = chart_err.unwrap_or_else(|| "暂无图表数据".to_string());
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(palette.dim)
                        .child(SharedString::from(msg)),
                )
                .child(
                    div()
                        .id("main-chart-retry")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .bg(palette.desktop_panel2)
                        .border_1()
                        .border_color(palette.desktop_border)
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(palette.text)
                        .on_click(move |_, _, cx| {
                            m_retry.update(cx, |m, cx| {
                                m.load_chart_for(sym_retry.clone(), period, true, cx);
                            });
                        })
                        .child("重新加载"),
                )
                .into_any_element()
        };

        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .bg(palette.desktop_bg)
            .flex()
            .flex_col()
            .min_h(px(0.0))
            .child(
                div()
                    .h(px(38.0))
                    .flex_shrink_0()
                    .bg(palette.desktop_panel)
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .children(tab_els),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(20.0))
                    .pt(px(14.0))
                    .pb(px(12.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(20.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(palette.text)
                                            .child(SharedString::from(name)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(palette.dim)
                                            .child(SharedString::from(subtitle)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .child(
                                        div()
                                            .text_size(px(32.0))
                                            .line_height(px(34.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(price_col)
                                            .child(SharedString::from(price_s)),
                                    )
                                    .child(
                                        div()
                                            .mt(px(4.0))
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(price_col)
                                            .child(SharedString::from(chg_pct_s)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(px(10.0))
                            .child(stat_cell("今开", open_s, palette.text, palette))
                            .child(stat_cell("最高", high_s, palette.up, palette))
                            .child(stat_cell("最低", low_s, palette.down, palette))
                            .child(stat_cell("昨收", prev_s, palette.text, palette))
                            .child(stat_cell("成交量", vol_s, palette.text, palette))
                            .child(stat_cell("成交额", amt_s, palette.text, palette))
                            .child(stat_cell("换手率", turn_s, palette.text, palette))
                            .child(stat_cell("市盈率", pe_s, palette.text, palette)),
                    ),
            )
            .child(
                div()
                    .h(px(40.0))
                    .flex_shrink_0()
                    .px(px(16.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .children(period_tabs)
                    .child(div().flex_1())
                    .child(chart_tool_text_btn(
                        "main-tool-ma",
                        "MA",
                        show_ma,
                        palette,
                        move |_, _, cx| m_ma.update(cx, |m, cx| m.toggle_main_ma(cx)),
                    ))
                    .child(chart_tool_text_btn(
                        "main-tool-vol",
                        "VOL",
                        show_vol,
                        palette,
                        move |_, _, cx| m_vol.update(cx, |m, cx| m.toggle_main_vol(cx)),
                    ))
                    .child(chart_tool_icon_btn(
                        "main-tool-crosshair",
                        AssetIconName::Crosshair,
                        show_crosshair,
                        palette,
                        move |_, _, cx| m_cross.update(cx, |m, cx| m.toggle_main_crosshair(cx)),
                    ))
                    .child(chart_tool_icon_btn(
                        "main-tool-expand",
                        if self.chart_expanded {
                            IconName::Minimize
                        } else {
                            IconName::Maximize
                        },
                        self.chart_expanded,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.chart_expanded = !this.chart_expanded;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(chart_body),
            )
            .into_any_element()
    }

    fn render_right_sidebar(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let active_sym = model
            .main_active_symbol
            .clone()
            .or_else(|| model.core.watchlist.first().map(|w| w.symbol.clone()));
        let quote = active_sym.as_deref().and_then(|s| model.core.quotes.get(s));
        let trades = active_sym
            .as_deref()
            .and_then(|s| model.core.trade_cache.get(s))
            .cloned()
            .unwrap_or_default();
        let is_loading_trades = model.is_loading_trades;
        let auto_allowed = model.is_auto_poll_allowed(Utc::now());

        let max_vol = quote
            .map(|q| {
                q.ask
                    .iter()
                    .chain(q.bid.iter())
                    .flatten()
                    .map(|(_, v)| *v)
                    .fold(0.0_f64, f64::max)
                    .max(1.0)
            })
            .unwrap_or(1.0);

        let mut ask_rows = Vec::with_capacity(5);
        for k in (0..5).rev() {
            let label = format!("卖{}", k + 1);
            let entry = quote.and_then(|q| q.ask[k]);
            let market = quote.map(|q| q.market).unwrap_or(Market::A);
            ask_rows.push(book_row(label, entry, market, true, max_vol, palette));
        }

        let mut bid_rows = Vec::with_capacity(5);
        for k in 0..5 {
            let label = format!("买{}", k + 1);
            let entry = quote.and_then(|q| q.bid[k]);
            let market = quote.map(|q| q.market).unwrap_or(Market::A);
            bid_rows.push(book_row(label, entry, market, false, max_vol, palette));
        }

        let (ratio_str, ratio_col, cur_str, cur_col) = if let Some(q) = quote {
            let ratio = compute_order_book_ratio(q);
            let r_str = ratio
                .map(|r| {
                    if r > 0.0001 {
                        format!("+{r:.2}%")
                    } else {
                        format!("{r:.2}%")
                    }
                })
                .unwrap_or_else(|| "--".to_string());
            let r_col = ratio.map(|r| palette.price_color(r)).unwrap_or(palette.dim);
            (
                r_str,
                r_col,
                fmt_price_commas(q.price, q.market),
                palette.price_color(q.pct_change()),
            )
        } else {
            ("--".into(), palette.dim, "--".into(), palette.dim)
        };

        let market = quote.map(|q| q.market).unwrap_or(Market::A);
        let trade_rows: Vec<AnyElement> = trades
            .iter()
            .enumerate()
            .map(|(idx, t)| {
                let (side_str, side_col) = match t.side {
                    TradeSide::Buy => ("买", palette.up),
                    TradeSide::Sell => ("卖", palette.down),
                    TradeSide::Neutral => ("—", palette.dim),
                };
                div()
                    .id(SharedString::from(format!("main-trade-{idx}")))
                    .w_full()
                    .px(px(14.0))
                    .py(px(3.5))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(10.5))
                    .child(
                        div()
                            .w(px(58.0))
                            .text_color(palette.dim)
                            .child(SharedString::from(t.time.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .justify_end()
                            .text_color(side_col)
                            .child(SharedString::from(fmt_price_commas(t.price, market))),
                    )
                    .child(
                        div()
                            .w(px(54.0))
                            .flex()
                            .justify_end()
                            .text_color(palette.dim)
                            .child(SharedString::from(format!("{:.0}", t.volume))),
                    )
                    .child(
                        div()
                            .w(px(24.0))
                            .flex()
                            .justify_end()
                            .text_color(side_col)
                            .child(side_str),
                    )
                    .into_any_element()
            })
            .collect();

        let trades_tag = if is_loading_trades {
            "加载中".to_string()
        } else if !trades.is_empty() {
            format!("{} 笔", trades.len())
        } else if auto_allowed {
            "实时".to_string()
        } else {
            "休市".to_string()
        };

        div()
            .w(px(288.0))
            .flex_shrink_0()
            .h_full()
            .bg(palette.desktop_panel)
            .border_l_1()
            .border_color(palette.desktop_border)
            .flex()
            .flex_col()
            .min_h(px(0.0))
            .child(
                div()
                    .h(px(40.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text)
                            .child("五档盘口"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(palette.desktop_panel2)
                            .border_1()
                            .border_color(palette.desktop_border)
                            .text_size(px(11.0))
                            .text_color(palette.dim)
                            .child("L1"),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .children(ask_rows)
                    .child(
                        div()
                            .my(px(5.0))
                            .px(px(14.0))
                            .py(px(6.0))
                            .border_t_1()
                            .border_b_1()
                            .border_color(palette.desktop_border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(5.0))
                                    .child(div().text_size(px(10.5)).text_color(palette.dim2).child("委比"))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ratio_col)
                                            .child(SharedString::from(ratio_str)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(5.0))
                                    .child(div().text_size(px(10.5)).text_color(palette.dim2).child("现价"))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(cur_col)
                                            .child(SharedString::from(cur_str)),
                                    ),
                            ),
                    )
                    .children(bid_rows),
            )
            .child(
                div()
                    .h(px(32.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .border_t_1()
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.dim)
                            .child("逐笔成交"),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.dim2)
                            .child(SharedString::from(trades_tag)),
                    ),
            )
            .child(
                div()
                    .id("main-trades-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .py(px(4.0))
                    .when(trade_rows.is_empty(), |el| {
                        el.child(
                            div()
                                .py(px(28.0))
                                .px(px(12.0))
                                .flex()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(palette.dim2)
                                .child(if is_loading_trades {
                                    "正在加载逐笔明细…"
                                } else {
                                    "非交易时段或暂无逐笔明细"
                                }),
                        )
                    })
                    .children(trade_rows),
            )
            .into_any_element()
    }

    fn render_statusbar(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let active_src = model.core.active_source;
        let backup_src = model.core.settings.backup_source;
        let offline = model.core.offline;
        let poll_secs = model.core.settings.poll_interval_secs;
        let auto_allowed = model.is_auto_poll_allowed(Utc::now());

        let clock = model
            .core
            .last_updated_ts
            .and_then(|ts| {
                let tz = FixedOffset::east_opt(8 * 3600)?;
                tz.timestamp_opt(ts, 0)
                    .single()
                    .map(|dt| dt.format("%H:%M:%S").to_string())
            })
            .unwrap_or_else(|| "--:--:--".to_string());

        let right_text = if auto_allowed {
            format!("更新于 {clock} · 轮询 {poll_secs}s")
        } else {
            format!("更新于 {clock} · 非轮询时段已暂停自动请求")
        };

        let primary_status = if offline { "连接异常" } else { "已连接" };

        div()
            .h(px(28.0))
            .flex_shrink_0()
            .px(px(14.0))
            .bg(palette.desktop_panel)
            .border_t_1()
            .border_color(palette.desktop_border)
            .flex()
            .items_center()
            .gap(px(16.0))
            .text_size(px(10.5))
            .text_color(palette.dim2)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(if offline {
                        palette.suspect
                    } else {
                        palette.down
                    }))
                    .child(SharedString::from(format!(
                        "主源 {} · {}",
                        active_src.label_zh(),
                        primary_status
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(palette.gold))
                    .child(SharedString::from(format!("备源 {} · 待命", backup_src.label_zh()))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_color(palette.gold)
                    .child(Icon::new(IconName::TriangleAlert).size(px(11.0)))
                    .child("非官方数据源，仅供学习研究"),
            )
            .child(div().flex_1())
            .child(SharedString::from(right_text))
            .into_any_element()
    }

    fn render_search_dropdown(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let query = self.search_input.read(cx).value().trim().to_string();
        if !self.search_dropdown_open || query.is_empty() {
            return None;
        }
        let model = self.model.read(cx);
        let is_searching = model.is_searching;
        let search_error = model.search_error.clone();
        let results = model.search_results.clone();

        let mut rows: Vec<AnyElement> = Vec::with_capacity(results.len());
        for res in results {
            let already = model.core.contains_symbol(&res.symbol);
            let sym = res.symbol.clone();
            let sym_open = sym.clone();
            let name = res.name.clone();
            let market = res.market;
            let view_close = cx.entity().clone();
            let m_add = self.model.clone();

            rows.push(
                div()
                    .id(SharedString::from(format!("main-sr-{}", res.symbol)))
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .hover(|s| s.bg(palette.hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .on_click(move |_, _, cx| {
                        m_add.update(cx, |m, cx| {
                            if !already {
                                m.add_stock(sym.clone(), name.clone(), market, cx);
                            }
                            m.select_main_stock(sym_open.clone(), cx);
                        });
                        view_close.update(cx, |this, cx| {
                            this.search_dropdown_open = false;
                            cx.notify();
                        });
                        AppModel::sync_tray(cx);
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text)
                                    .truncate()
                                    .child(SharedString::from(res.name)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(palette.dim2)
                                    .child(SharedString::from(format!(
                                        "{} · {}",
                                        display_code(&res.symbol),
                                        res.market.tag_zh()
                                    ))),
                            ),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.5))
                            .rounded(px(5.0))
                            .bg(if already {
                                palette.desktop_panel2
                            } else {
                                palette.accent_bg
                            })
                            .text_size(px(11.0))
                            .text_color(if already {
                                palette.dim
                            } else {
                                palette.accent
                            })
                            .child(if already { "查看" } else { "+ 自选" }),
                    )
                    .into_any_element(),
            );
        }

        Some(
            div()
                .id("main-search-dropdown")
                .absolute()
                .top(px(6.0))
                .right(px(86.0))
                .w(px(320.0))
                .max_h(px(340.0))
                .overflow_y_scroll()
                .p(px(6.0))
                .rounded(px(9.0))
                .bg(palette.desktop_panel)
                .border_1()
                .border_color(palette.desktop_border)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(is_searching, |el| {
                    el.child(
                        div()
                            .py(px(18.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.5))
                            .text_color(palette.dim)
                            .child("搜索中…"),
                    )
                })
                .when(!is_searching && rows.is_empty(), |el| {
                    let msg = if let Some(err) = search_error {
                        format!("搜索失败: {err}")
                    } else {
                        "未找到匹配的 A股 / 港股标的".to_string()
                    };
                    el.child(
                        div()
                            .py(px(18.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.5))
                            .text_color(palette.dim2)
                            .child(SharedString::from(msg)),
                    )
                })
                .when(!is_searching, |el| el.children(rows))
                .into_any_element(),
        )
    }

    fn render_settings_drawer(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let model_entity = self.model.clone();
        let view_close = cx.entity().clone();
        let settings_body = render_settings_view(&model_entity, palette, cx);

        div()
            .id("main-settings-drawer")
            .absolute()
            .top(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .w(px(332.0))
            .bg(palette.desktop_panel)
            .border_l_1()
            .border_color(palette.desktop_border)
            .shadow_lg()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(7.0))
                    .border_b_1()
                    .border_color(palette.desktop_border)
                    .bg(palette.desktop_panel2)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.dim)
                            .child("主窗口偏好设置"),
                    )
                    .child(
                        div()
                            .id("main-drawer-close")
                            .p(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .text_color(palette.dim)
                            .hover(|s| s.text_color(palette.text).bg(palette.hover))
                            .on_click(move |_, _, cx| {
                                view_close.update(cx, |this, cx| {
                                    this.show_settings_drawer = false;
                                    cx.notify();
                                });
                            })
                            .child(Icon::new(IconName::Close).size(px(12.0))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(settings_body),
            )
            .into_any_element()
    }
}

impl Render for MainWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pref = self.model.read(cx).core.settings.theme;
        if pref != self.last_theme {
            self.last_theme = pref;
            sync_gpui_theme(pref, Some(window), cx);
        }
        let palette = Palette::resolve(pref, window);

        let titlebar = self.render_titlebar(palette, cx);
        let center = self.render_center_workspace(palette, cx);
        let statusbar = self.render_statusbar(palette, cx);
        let search_dropdown = self.render_search_dropdown(palette, cx);
        let settings_drawer = if self.show_settings_drawer {
            Some(self.render_settings_drawer(palette, cx))
        } else {
            None
        };

        let mut workspace = div()
            .size_full()
            .flex()
            .flex_row()
            .min_h(px(0.0));

        if !self.chart_expanded {
            workspace = workspace.child(self.render_watchlist_sidebar(palette, cx));
        }
        workspace = workspace.child(center);
        if !self.chart_expanded {
            workspace = workspace.child(self.render_right_sidebar(palette, cx));
        }

        div()
            .id("paneye-main-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.search_dropdown_open || this.show_settings_drawer {
                        this.search_dropdown_open = false;
                        this.show_settings_drawer = false;
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(palette.desktop_bg)
            .text_color(palette.text)
            .flex()
            .flex_col()
            .child(titlebar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(workspace)
                    .when_some(search_dropdown, |el, dd| el.child(dd))
                    .when_some(settings_drawer, |el, dr| el.child(dr)),
            )
            .child(statusbar)
    }
}

fn stat_cell(
    label: &'static str,
    value: String,
    value_color: gpui_kit::Rgba,
    palette: Palette,
) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(div().text_size(px(10.5)).text_color(palette.dim2).child(label))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .truncate()
                .child(SharedString::from(value)),
        )
        .into_any_element()
}

fn chart_tool_text_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    palette: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(7.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { palette.accent } else { palette.dim2 })
        .hover(|s| s.bg(palette.desktop_panel2).text_color(palette.text))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn chart_tool_icon_btn(
    id: &'static str,
    icon: impl Into<Icon>,
    active: bool,
    palette: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .p(px(5.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_color(if active { palette.accent } else { palette.dim2 })
        .hover(|s| s.bg(palette.desktop_panel2).text_color(palette.text))
        .on_click(on_click)
        .child(icon.into().size(px(13.0)))
        .into_any_element()
}

fn book_row(
    label: String,
    entry: Option<(f64, f64)>,
    market: Market,
    is_ask: bool,
    max_vol: f64,
    palette: Palette,
) -> AnyElement {
    let (price_s, vol_s, ratio) = if let Some((p, v)) = entry {
        (
            fmt_price_commas(p, market),
            format!("{v:.0}"),
            (v / max_vol).clamp(0.06, 1.0) as f32,
        )
    } else {
        ("--".to_string(), "--".to_string(), 0.0_f32)
    };

    let price_col = if entry.is_none() {
        palette.dim2
    } else if is_ask {
        palette.up
    } else {
        palette.down
    };
    let bar_col = if is_ask {
        with_alpha(palette.up, 0.12)
    } else {
        with_alpha(palette.down, 0.12)
    };

    let bar_w = (ratio * 190.0).round();

    div()
        .relative()
        .w_full()
        .px(px(14.0))
        .py(px(4.5))
        .flex()
        .items_center()
        .text_size(px(11.5))
        .when(bar_w > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .bottom(px(2.0))
                    .right(px(14.0))
                    .w(px(bar_w))
                    .rounded(px(2.0))
                    .bg(bar_col),
            )
        })
        .child(
            div()
                .w(px(44.0))
                .text_color(palette.dim)
                .child(SharedString::from(label)),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .justify_end()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(price_col)
                .child(SharedString::from(price_s)),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .justify_end()
                .text_color(palette.dim)
                .child(SharedString::from(vol_s)),
        )
        .into_any_element()
}
