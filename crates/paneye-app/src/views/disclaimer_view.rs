use gpui_kit::{AnyElement, App, Entity, FontWeight, div, prelude::*, px};

use crate::{state::AppModel, theme::Palette};

pub fn render_disclaimer_view(
    model_entity: &Entity<AppModel>,
    palette: Palette,
    _cx: &mut App,
) -> AnyElement {
    let model_accept = model_entity.clone();

    div()
        .size_full()
        .p(px(14.0))
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .size(px(8.0))
                        .rounded(px(4.0))
                        .bg(palette.up),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text)
                        .child("盘眼 PanEye · 数据合规与免责声明"),
                ),
        )
        .child(
            div()
                .p(px(10.0))
                .rounded(px(8.0))
                .bg(palette.chart_bg)
                .border_1()
                .border_color(palette.divider)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .text_size(px(11.0))
                .text_color(palette.dim)
                .child("1. 行情数据来自公开可访问的第三方网页接口（腾讯 / 东方财富 / 新浪），非交易所授权行情。")
                .child("2. 数据可能存在延迟、错误或中断，仅供参考，不构成任何投资建议。")
                .child("3. 本项目仅供个人学习与非商业使用；商业用途请自行向交易所或持牌机构购买授权。")
                .child("4. 本软件不提供、不存储或转售任何行情数据，支持通过可插拔接口替换数据源。"),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    div()
                        .id("accept-disclaimer")
                        .flex_1()
                        .py(px(7.0))
                        .rounded(px(7.0))
                        .bg(palette.up)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_kit::rgb(0xffffff))
                        .hover(|s| s.opacity(0.9))
                        .on_click(move |_, _window, cx| {
                            model_accept.update(cx, |m, cx| m.accept_disclaimer(cx));
                        })
                        .child("我已了解并继续"),
                )
                .child(
                    div()
                        .id("quit-disclaimer")
                        .px(px(12.0))
                        .py(px(7.0))
                        .rounded(px(7.0))
                        .bg(palette.badge_bg)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.0))
                        .text_color(palette.dim)
                        .hover(|s| s.bg(palette.hover).text_color(palette.text))
                        .on_click(|_, _, cx| AppModel::quit_app(cx))
                        .child("退出"),
                ),
        )
        .into_any_element()
}
