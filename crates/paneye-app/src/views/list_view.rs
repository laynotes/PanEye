use chrono::{FixedOffset, TimeZone, Utc};
use gpui_kit::{
    AnyElement, App, Entity, FontWeight, MouseButton, SharedString, Window,
    assets::IconName as AssetIconName,
    component::{Icon, IconName},
    div, prelude::*, px,
};
use paneye_core::{
    FlashDirection, SortMode, TradingCalendar, TradingState, display_code, fmt_pct, fmt_price,
};

use crate::{
    state::{AppModel, PanelRoute},
    theme::Palette,
    views::{
        chart_canvas::render_sparkline,
        drag::{DraggedStock, DraggedStockPreview, sort_indicator},
    },
};

const COL_GAP: f32 = 6.0;
const COL_SPARK_W: f32 = 46.0;
const COL_PRICE_W: f32 = 66.0;
const COL_PCT_W: f32 = 64.0;
const COL_DEL_W: f32 = 20.0;

pub fn render_list_view(
    model_entity: &Entity<AppModel>,
    palette: Palette,
    cx: &mut App,
) -> AnyElement {
    let model = model_entity.read(cx);
    let ordered = model.core.ordered_watchlist();
    let calendar = TradingCalendar::shared();
    let now = Utc::now();
    let markets: Vec<_> = ordered.iter().map(|w| w.market).collect();
    let overall_state = calendar.overall_state(&markets, now);
    let auto_poll_allowed = model.is_auto_poll_allowed(now);

    let any_suspect = model.core.quotes.values().any(|q| q.suspect);
    let status_dot_col = if model.core.offline {
        palette.suspect
    } else if overall_state.is_live() {
        palette.down
    } else {
        palette.dim2
    };

    let status_label = if model.core.offline {
        "离线"
    } else {
        overall_state.label_zh()
    };

    let clock_text = model
        .core
        .last_updated_ts
        .and_then(|ts| {
            let tz = FixedOffset::east_opt(8 * 3600)?;
            tz.timestamp_opt(ts, 0)
                .single()
                .map(|dt| dt.format("%H:%M:%S").to_string())
        })
        .unwrap_or_else(|| "--:--:--".to_string());

    let source_label = model.core.active_source.label_zh();
    let is_refreshing = model.is_refreshing;
    let v2_notice = model.v2_notice.clone();
    let sort_mode = model.core.settings.sort_mode;

    let mut rows: Vec<AnyElement> = Vec::with_capacity(ordered.len());
    for (row_idx, item) in ordered.into_iter().enumerate() {
        let sym = item.symbol.clone();
        let sym_drag = sym.clone();
        let sym_over = sym.clone();
        let sym_drop = sym.clone();
        let sym_del = sym.clone();
        let quote = model.core.quotes.get(&sym);
        let name = quote
            .map(|q| q.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| item.name.clone());
        let name_drag = name.clone();
        let code = display_code(&sym);

        let (price_str, pct_str, pct_val, price_col, pct_bg) = if let Some(q) = quote {
            let pct = q.pct_change();
            (
                fmt_price(q.price, q.market),
                fmt_pct(pct),
                pct,
                palette.price_color(pct),
                palette.pct_bg(pct),
            )
        } else {
            ("--".to_string(), "--".to_string(), 0.0, palette.dim, palette.badge_bg)
        };

        let flash_bg = model
            .flash_map
            .get(&sym)
            .map(|(dir, _)| match dir {
                FlashDirection::Up => palette.up_flash,
                FlashDirection::Down => palette.down_flash,
            });

        let spark_el = model.core.sparklines.get(&sym).and_then(|pts| {
            if pts.len() >= 2 {
                let prev = quote.map(|q| q.prev_close).unwrap_or(pts[0]);
                Some(render_sparkline(pts, prev, pct_val >= 0.0, palette))
            } else {
                None
            }
        });

        let badge = item.market.short_badge_zh();
        let model_for_open = model_entity.clone();
        let model_for_drop = model_entity.clone();
        let model_for_del = model_entity.clone();

        let row = div()
            .id(SharedString::from(format!("row-{sym}")))
            .w_full()
            .flex()
            .items_center()
            .gap(px(COL_GAP))
            .px(px(6.0))
            .py(px(6.0))
            .rounded(px(7.0))
            .cursor_pointer()
            .when_some(flash_bg, |el, bg| el.bg(bg))
            .hover(|s| s.bg(palette.hover))
            .on_click(move |_, _window, cx| {
                model_for_open.update(cx, |m, cx| {
                    m.open_detail(sym.clone(), cx);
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
                    cx.new(|_| DraggedStockPreview::new(dragged, palette, false))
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
                    model_for_drop.update(cx, |m, cx| {
                        m.reorder_stock(&dragged.symbol, &sym_drop, cx);
                    });
                    AppModel::sync_tray(cx);
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w(px(10.0))
                            .flex_shrink_0()
                            .opacity(0.45)
                            .flex()
                            .items_center()
                            .justify_center()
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
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text)
                                            .truncate()
                                            .child(SharedString::from(name)),
                                    )
                                    .when_some(badge, |el, b| {
                                        el.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(3.0))
                                                .rounded(px(3.0))
                                                .bg(palette.badge_bg)
                                                .text_size(px(9.0))
                                                .text_color(palette.dim)
                                                .child(SharedString::from(b)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(palette.dim2)
                                    .child(SharedString::from(code)),
                            ),
                    ),
            )
            .child(
                div()
                    .w(px(COL_SPARK_W))
                    .h(px(18.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(spark_el, |el, spark| el.child(spark)),
            )
            .child(
                div()
                    .w(px(COL_PRICE_W))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(price_col)
                    .child(SharedString::from(price_str)),
            )
            .child(
                div()
                    .w(px(COL_PCT_W))
                    .flex_shrink_0()
                    .px(px(5.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(pct_bg)
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(price_col)
                    .child(SharedString::from(pct_str)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("del-{sym_del}")))
                    .size(px(COL_DEL_W))
                    .flex_shrink_0()
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette.dim2)
                    .hover(|s| s.text_color(palette.up).bg(palette.badge_bg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _window, cx| {
                        model_for_del.update(cx, |m, cx| {
                            m.remove_stock(&sym_del, cx);
                        });
                        AppModel::sync_tray(cx);
                    })
                    .child(Icon::new(IconName::Close).size(px(11.0))),
            );

        rows.push(row.into_any_element());
    }

    let model_sort_manual = model_entity.clone();
    let model_sort_price = model_entity.clone();
    let model_sort_pct = model_entity.clone();
    let manual_active = sort_mode == SortMode::Manual;
    let price_active = matches!(sort_mode, SortMode::PriceAsc | SortMode::PriceDesc);
    let pct_active = matches!(sort_mode, SortMode::PctAsc | SortMode::PctDesc);

    let model_refresh = model_entity.clone();
    let model_add = model_entity.clone();
    let model_settings = model_entity.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        // Status head
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(12.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(11.0))
                .text_color(palette.dim)
                .child(
                    div()
                        .size(px(6.0))
                        .rounded(px(3.0))
                        .bg(status_dot_col),
                )
                .child(SharedString::from(status_label))
                .child(
                    div()
                        .text_color(palette.dim2)
                        .child(SharedString::from(source_label)),
                )
                .when(any_suspect, |el| {
                    el.child(
                        div()
                            .size(px(6.0))
                            .rounded(px(3.0))
                            .bg(palette.suspect),
                    )
                })
                .child(div().flex_1())
                .child(
                    div()
                        .text_color(palette.dim)
                        .child(SharedString::from(clock_text)),
                )
                .child(
                    div()
                        .id("refresh-btn")
                        .p(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(if is_refreshing {
                            palette.text
                        } else {
                            palette.dim
                        })
                        .when(is_refreshing, |el| el.opacity(0.6))
                        .hover(|s| s.text_color(palette.text).bg(palette.hover))
                        .on_click(move |_, _window, cx| {
                            model_refresh.update(cx, |m, cx| m.refresh_now(cx));
                        })
                        .child(Icon::new(IconName::RefreshCw).size(px(12.0))),
                ),
        )
        // Compliance micro bar (REQUIREMENTS §3.7)
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(12.0))
                .py(px(3.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(9.5))
                .text_color(palette.dim2)
                .child("非官方公开数据源 · 仅供参考")
                .when(!auto_poll_allowed, |el| {
                    el.child("非轮询时段 · 已暂停自动请求")
                })
                .when(
                    auto_poll_allowed
                        && (overall_state == TradingState::Closed
                            || overall_state == TradingState::Holiday),
                    |el| el.child("休市时段低频同步"),
                ),
        )
        // Sortable column header bar
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .h(px(24.0))
                .px(px(12.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .items_center()
                .gap(px(COL_GAP))
                .text_size(px(10.0))
                .child(
                    div()
                        .id("pop-sort-manual")
                        .flex_1()
                        .min_w(px(0.0))
                        .cursor_pointer()
                        .text_color(if manual_active {
                            palette.accent
                        } else {
                            palette.dim2
                        })
                        .hover(|s| s.text_color(palette.text))
                        .on_click(move |_, _, cx| {
                            model_sort_manual.update(cx, |m, cx| {
                                m.set_sort_mode(SortMode::Manual, cx);
                            });
                        })
                        .child("自选排序"),
                )
                .child(
                    div()
                        .w(px(COL_SPARK_W))
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .text_color(palette.dim2)
                        .child("走势"),
                )
                .child(
                    div()
                        .id("pop-sort-price")
                        .w(px(COL_PRICE_W))
                        .flex_shrink_0()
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
                            model_sort_price.update(cx, |m, cx| {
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
                        .id("pop-sort-pct")
                        .w(px(COL_PCT_W))
                        .flex_shrink_0()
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
                            model_sort_pct.update(cx, |m, cx| {
                                m.set_sort_mode(sort_mode.toggle_pct(), cx);
                            });
                        })
                        .child("涨跌幅")
                        .child(sort_indicator(
                            sort_mode == SortMode::PctAsc,
                            sort_mode == SortMode::PctDesc,
                            palette,
                        )),
                )
                .child(div().w(px(COL_DEL_W)).flex_shrink_0()),
        )
        // Watchlist rows
        .child(
            div()
                .id("watchlist-scroll")
                .w_full()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(6.0))
                .py(px(4.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .when(rows.is_empty(), |el| {
                    el.child(
                        div()
                            .py(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .text_color(palette.dim)
                            .child("暂无自选，点击下方「添加」"),
                    )
                })
                .children(rows),
        )
        .when_some(v2_notice, |el, msg| {
            el.child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(4.0))
                    .border_t_1()
                    .border_color(palette.divider)
                    .text_size(px(10.5))
                    .text_color(palette.dim)
                    .child(SharedString::from(msg)),
            )
        })
        // Bottom toolbar
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .h(px(42.0))
                .px(px(8.0))
                .py(px(6.0))
                .border_t_1()
                .border_color(palette.divider)
                .bg(palette.toolbar_bg)
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(toolbar_btn("tb-add", IconName::Plus, "添加", palette, false, move |_, _, cx| {
                    model_add.update(cx, |m, cx| {
                        m.v2_notice = None;
                        m.route = PanelRoute::Search;
                        cx.notify();
                    });
                }))
                .child(toolbar_btn("tb-set", IconName::Settings, "设置", palette, false, move |_, _, cx| {
                    model_settings.update(cx, |m, cx| {
                        m.v2_notice = None;
                        m.route = PanelRoute::Settings;
                        cx.notify();
                    });
                }))
                .child(toolbar_btn("tb-v2", IconName::LayoutDashboard, "主窗口", palette, false, move |_, _, cx| {
                    cx.defer(crate::window_manager::open_main_window);
                }))
                .child(toolbar_btn("tb-quit", IconName::CircleX, "退出", palette, true, |_, _, cx| {
                    AppModel::quit_app(cx);
                })),
        )
        .into_any_element()
}

pub fn toolbar_btn(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    palette: Palette,
    danger: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .h(px(28.0))
        .px(px(6.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .whitespace_nowrap()
        .text_size(px(11.5))
        .line_height(px(14.0))
        .text_color(palette.dim)
        .hover(move |s| {
            s.bg(palette.hover).text_color(if danger {
                palette.up
            } else {
                palette.text
            })
        })
        .on_click(on_click)
        .child(Icon::new(icon).size(px(12.5)))
        .child(label)
        .into_any_element()
}
