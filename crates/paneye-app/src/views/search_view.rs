use gpui_kit::{
    AnyElement, App, Entity, FontWeight, SharedString,
    component::{
        Icon, IconName,
        input::{Input, InputState},
    },
    div, prelude::*, px,
};
use paneye_core::display_code;

use crate::{
    state::{AppModel, PanelRoute},
    theme::Palette,
};

pub fn render_search_view(
    model_entity: &Entity<AppModel>,
    search_input: &Entity<InputState>,
    palette: Palette,
    cx: &mut App,
) -> AnyElement {
    let model = model_entity.read(cx);
    let results = model.search_results.clone();
    let is_searching = model.is_searching;
    let search_error = model.search_error.clone();
    let query_empty = search_input.read(cx).value().trim().is_empty();

    let model_back = model_entity.clone();

    let mut rows: Vec<AnyElement> = Vec::with_capacity(results.len());
    for res in results {
        let already = model.core.contains_symbol(&res.symbol);
        let sym = res.symbol.clone();
        let name = res.name.clone();
        let market = res.market;
        let model_add = model_entity.clone();

        rows.push(
            div()
                .id(SharedString::from(format!("sr-{}", res.symbol)))
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .hover(|s| s.bg(palette.hover))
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
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.0))
                                .text_color(palette.dim2)
                                .child(SharedString::from(display_code(&res.symbol)))
                                .child(
                                    div()
                                        .px(px(3.0))
                                        .rounded(px(3.0))
                                        .bg(palette.badge_bg)
                                        .text_color(palette.dim)
                                        .child(res.market.tag_zh()),
                                ),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("sr-add-{}", res.symbol)))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(5.0))
                        .bg(if already {
                            palette.badge_bg
                        } else {
                            palette.up_bg
                        })
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(if already { palette.dim } else { palette.up })
                        .on_click(move |_, _window, cx| {
                            if !already {
                                model_add.update(cx, |m, cx| {
                                    m.add_stock(sym.clone(), name.clone(), market, cx);
                                });
                            }
                        })
                        .child(if already { "✓ 已添加" } else { "＋ 添加" }),
                )
                .into_any_element(),
        );
    }

    div()
        .size_full()
        .flex()
        .flex_col()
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
                        .id("search-back")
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
                                m.route = PanelRoute::List;
                                cx.notify();
                            });
                        })
                        .child(Icon::new(IconName::ChevronLeft).size(px(14.0))),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text)
                        .child("添加自选"),
                ),
        )
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(10.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(Input::new(search_input).cleanable(true))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.dim2)
                        .child("支持代码或名称（如 600519 / 00700 / 茅台），回车快速加入"),
                ),
        )
        .child(
            div()
                .id("search-results-scroll")
                .w_full()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .p(px(4.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .when(is_searching, |el| {
                    el.child(
                        div()
                            .py(px(24.0))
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
                    } else if query_empty {
                        "输入股票名称、拼音或代码开始搜索".to_string()
                    } else {
                        "未找到匹配的 A股 / 港股标的".to_string()
                    };
                    el.child(
                        div()
                            .py(px(24.0))
                            .px(px(12.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.5))
                            .text_color(palette.dim)
                            .child(SharedString::from(msg)),
                    )
                })
                .when(!is_searching, |el| el.children(rows)),
        )
        .into_any_element()
}
