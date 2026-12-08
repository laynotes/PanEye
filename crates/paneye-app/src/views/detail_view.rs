use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyElement, App, Bounds, Entity, FontWeight, Pixels, Point, SharedString, Window,
    component::{Icon, IconName},
    div, prelude::*, px,
};
use paneye_core::{
    KlinePeriod, display_code, fmt_amount, fmt_chg, fmt_pct, fmt_price, fmt_volume, infer_market,
};

use crate::{
    state::{AppModel, PanelRoute},
    theme::Palette,
    views::{
        chart_canvas::{CHART_HEIGHT, render_chart_with_overlays},
        list_view::toolbar_btn,
    },
};

pub fn render_detail_view(
    model_entity: &Entity<AppModel>,
    symbol: &str,
    palette: Palette,
    hover_pos: Option<Point<Pixels>>,
    bounds_sink: Rc<Cell<Option<Bounds<Pixels>>>>,
    on_chart_hover: impl Fn(Option<Point<Pixels>>, &mut Window, &mut App) + Clone + 'static,
    cx: &mut App,
) -> AnyElement {
    let model = model_entity.read(cx);
    let quote = model.core.quotes.get(symbol);
    let item = model.core.watchlist.iter().find(|w| w.symbol == symbol);
    let market = quote
        .map(|q| q.market)
        .or_else(|| item.map(|i| i.market))
        .unwrap_or_else(|| infer_market(symbol));
    let name = quote
        .map(|q| q.name.clone())
        .or_else(|| item.map(|i| i.name.clone()))
        .unwrap_or_else(|| display_code(symbol));
    let code = display_code(symbol);

    let (price_str, chg_str, price_col, open_s, high_s, low_s, prev_s, vol_s, amt_s, cur_price) =
        if let Some(q) = quote {
            let pct = q.pct_change();
            let chg = q.change();
            (
                fmt_price(q.price, q.market),
                format!("{}  {}", fmt_chg(chg), fmt_pct(pct)),
                palette.price_color(pct),
                fmt_price(q.open, q.market),
                fmt_price(q.high, q.market),
                fmt_price(q.low, q.market),
                fmt_price(q.prev_close, q.market),
                fmt_volume(q.volume, q.market),
                fmt_amount(q.amount),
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
                0.0,
            )
        };

    let period = model.core.chart_period;
    let chart_data = model
        .core
        .chart_cache
        .get(&(symbol.to_string(), period))
        .cloned();
    let is_loading = model.is_loading_chart;
    let chart_err = model.chart_error.clone();
    let in_watchlist = model.core.contains_symbol(symbol);

    let sym_owned = symbol.to_string();
    let model_back = model_entity.clone();
    let model_toggle = model_entity.clone();
    let model_settings = model_entity.clone();
    let model_retry = model_entity.clone();
    let sym_toggle = sym_owned.clone();
    let name_toggle = name.clone();
    let sym_retry = sym_owned.clone();

    let mut period_buttons = Vec::with_capacity(KlinePeriod::ALL.len());
    for p in KlinePeriod::ALL {
        let active = p == period;
        let model_p = model_entity.clone();
        period_buttons.push(
            div()
                .id(SharedString::from(format!("period-{}", p.label_zh())))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .text_size(px(11.0))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { palette.text } else { palette.dim2 })
                .when(active, |el| el.bg(palette.pill_active))
                .hover(|s| s.text_color(palette.text).bg(palette.hover))
                .on_click(move |_, _window, cx| {
                    model_p.update(cx, |m, cx| m.set_chart_period(p, cx));
                })
                .child(p.label_zh())
                .into_any_element(),
        );
    }

    let chart_area = if let Some(data) = chart_data {
        let move_cb = on_chart_hover.clone();
        let hover_cb = on_chart_hover;
        div()
            .id("chart-hover-box")
            .w_full()
            .on_mouse_move(move |ev, window, cx| {
                move_cb(Some(ev.position), window, cx);
            })
            .on_hover(move |hovered, window, cx| {
                if !hovered {
                    hover_cb(None, window, cx);
                }
            })
            .child(render_chart_with_overlays(
                data,
                market,
                cur_price,
                palette,
                hover_pos,
                bounds_sink,
            ))
            .into_any_element()
    } else if is_loading {
        div()
            .w_full()
            .h(px(CHART_HEIGHT))
            .rounded(px(6.0))
            .bg(palette.chart_bg)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.5))
            .text_color(palette.dim)
            .child("正在加载走势数据…")
            .into_any_element()
    } else {
        let msg = chart_err.unwrap_or_else(|| "暂无图表数据".to_string());
        div()
            .w_full()
            .h(px(CHART_HEIGHT))
            .rounded(px(6.0))
            .bg(palette.chart_bg)
            .px(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(palette.dim)
                    .child(SharedString::from(msg)),
            )
            .child(
                div()
                    .id("chart-retry")
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(5.0))
                    .bg(palette.badge_bg)
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(palette.text)
                    .on_click(move |_, _window, cx| {
                        model_retry.update(cx, |m, cx| {
                            m.load_chart_for(sym_retry.clone(), period, true, cx);
                        });
                    })
                    .child("重试"),
            )
            .into_any_element()
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        // Detail head
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(10.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("detail-back")
                        .p(px(4.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(palette.dim)
                        .hover(|s| s.text_color(palette.text).bg(palette.hover))
                        .on_click(move |_, _window, cx| {
                            model_back.update(cx, |m, cx| {
                                m.core.selected_symbol = None;
                                m.route = PanelRoute::List;
                                cx.notify();
                            });
                        })
                        .child(Icon::new(IconName::ChevronLeft).size(px(14.0))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text)
                                .child(SharedString::from(name)),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(palette.dim2)
                                .child(SharedString::from(code)),
                        ),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(1.5))
                        .rounded(px(3.0))
                        .bg(palette.badge_bg)
                        .text_size(px(9.5))
                        .text_color(palette.dim)
                        .child(market.tag_zh()),
                ),
        )
        // Scrollable/flex middle body
        .child(
            div()
                .w_full()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                // Price + metrics
                .child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(6.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(25.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(price_col)
                                        .child(SharedString::from(price_str)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(price_col)
                                        .child(SharedString::from(chg_str)),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .child(metric_cell("今开", open_s, palette))
                                        .child(metric_cell("最高", high_s, palette))
                                        .child(metric_cell("最低", low_s, palette)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .child(metric_cell("昨收", prev_s, palette))
                                        .child(metric_cell("成交量", vol_s, palette))
                                        .child(metric_cell("成交额", amt_s, palette)),
                                ),
                        ),
                )
                // Period switcher
                .child(
                    div()
                        .w_full()
                        .px(px(10.0))
                        .pt(px(2.0))
                        .pb(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .children(period_buttons),
                )
                // Chart wrapper
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .pb(px(8.0))
                        .child(chart_area),
                ),
        )
        // Toolbar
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
                .child(toolbar_btn(
                    "detail-watch-toggle",
                    if in_watchlist { IconName::Check } else { IconName::Plus },
                    if in_watchlist { "已自选" } else { "加自选" },
                    palette,
                    false,
                    move |_, _, cx| {
                        model_toggle.update(cx, |m, cx| {
                            if m.core.contains_symbol(&sym_toggle) {
                                m.remove_stock(&sym_toggle, cx);
                            } else {
                                m.add_stock(sym_toggle.clone(), name_toggle.clone(), market, cx);
                            }
                        });
                        AppModel::sync_tray(cx);
                    },
                ))
                .child(toolbar_btn("detail-set", IconName::Settings, "设置", palette, false, move |_, _, cx| {
                    model_settings.update(cx, |m, cx| {
                        m.route = PanelRoute::Settings;
                        cx.notify();
                    });
                }))
                .child(toolbar_btn("detail-quit", IconName::CircleX, "退出", palette, true, |_, _, cx| {
                    AppModel::quit_app(cx);
                })),
        )
        .into_any_element()
}

fn metric_cell(label: &'static str, value: String, palette: Palette) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(10.5))
        .child(div().text_color(palette.dim2).child(label))
        .child(div().text_color(palette.text).child(SharedString::from(value)))
        .into_any_element()
}
