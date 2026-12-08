use gpui_kit::{AnyElement, App, Entity, FontWeight, SharedString, div, prelude::*, px};
use paneye_core::{DisplayMode, SortMode, Source, ThemePreference, short_name};

use crate::{
    state::{AppModel, PanelRoute},
    theme::{Palette, sync_gpui_theme},
};

pub fn render_settings_view(
    model_entity: &Entity<AppModel>,
    palette: Palette,
    cx: &mut App,
) -> AnyElement {
    let model = model_entity.read(cx);
    let settings = model.core.settings.clone();
    let watchlist = model.core.watchlist.clone();
    let autostart_err = model.autostart_error.clone();

    let model_back = model_entity.clone();
    let model_autostart = model_entity.clone();

    let mut content = div()
        .id("settings-scroll")
        .w_full()
        .max_h(px(360.0))
        .overflow_y_scroll()
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(10.0));

    // Display Mode
    let mode_pills: Vec<AnyElement> = DisplayMode::ALL
        .iter()
        .map(|&mode| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("mode-{}", mode.label_zh()),
                mode.label_zh(),
                settings.display_mode == mode,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_display_mode(mode, cx));
                    AppModel::sync_tray(cx);
                },
            )
        })
        .collect();
    content = content.child(section("菜单栏显示模式", mode_pills, palette));

    // Locked stock selector when Single mode
    if settings.display_mode == DisplayMode::Single && !watchlist.is_empty() {
        let locked = settings
            .locked_symbol
            .as_deref()
            .unwrap_or(&watchlist[0].symbol);
        let lock_pills: Vec<AnyElement> = watchlist
            .iter()
            .map(|item| {
                let sym = item.symbol.clone();
                let active = sym == locked;
                let m_clone = model_entity.clone();
                let label = short_name(&item.name);
                pill_btn(
                    format!("lock-{sym}"),
                    label,
                    active,
                    palette,
                    move |_, _, cx| {
                        m_clone.update(cx, |m, cx| m.set_locked_symbol(sym.clone(), cx));
                        AppModel::sync_tray(cx);
                    },
                )
            })
            .collect();
        content = content.child(section("锁定个股", lock_pills, palette));
    }

    // Rotate interval
    let rot_pills: Vec<AnyElement> = [3_u64, 5, 10]
        .iter()
        .map(|&secs| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("rot-{secs}"),
                format!("{secs}秒"),
                settings.rotate_interval_secs == secs,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_rotate_interval(secs, cx));
                },
            )
        })
        .collect();
    content = content.child(section("轮播间隔", rot_pills, palette));

    // Poll interval
    let poll_pills: Vec<AnyElement> = [2_u64, 3, 5, 10]
        .iter()
        .map(|&secs| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("poll-{secs}"),
                format!("{secs}秒"),
                settings.poll_interval_secs == secs,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_poll_interval(secs, cx));
                },
            )
        })
        .collect();
    content = content.child(section("交易时段刷新间隔", poll_pills, palette));

    // Sort mode
    let sort_pills: Vec<AnyElement> = [SortMode::Manual, SortMode::PctDesc]
        .iter()
        .map(|&sort| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("sort-{}", sort.label_zh()),
                sort.label_zh(),
                settings.sort_mode == sort,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_sort_mode(sort, cx));
                },
            )
        })
        .collect();
    content = content.child(section("列表排序", sort_pills, palette));

    // Primary source
    let prim_pills: Vec<AnyElement> = Source::ALL
        .iter()
        .map(|&src| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("prim-{}", src.label_zh()),
                src.label_zh(),
                settings.primary_source == src,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_primary_source(src, cx));
                },
            )
        })
        .collect();
    content = content.child(section("主数据源", prim_pills, palette));

    // Backup source
    let backup_pills: Vec<AnyElement> = Source::ALL
        .iter()
        .map(|&src| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("bak-{}", src.label_zh()),
                src.label_zh(),
                settings.backup_source == src,
                palette,
                move |_, _, cx| {
                    m_clone.update(cx, |m, cx| m.set_backup_source(src, cx));
                },
            )
        })
        .collect();
    content = content.child(section("备用数据源", backup_pills, palette));

    // Theme preference
    let theme_pills: Vec<AnyElement> = ThemePreference::ALL
        .iter()
        .map(|&pref| {
            let m_clone = model_entity.clone();
            pill_btn(
                format!("theme-{}", pref.label_zh()),
                pref.label_zh(),
                settings.theme == pref,
                palette,
                move |_, window, cx| {
                    m_clone.update(cx, |m, cx| m.set_theme(pref, cx));
                    sync_gpui_theme(pref, Some(window), cx);
                },
            )
        })
        .collect();
    content = content.child(section("外观配色", theme_pills, palette));

    // Launch at login
    content = content.child(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.dim)
                            .child("开机自启 (LaunchAgent)"),
                    )
                    .child(pill_btn(
                        "toggle-autostart",
                        if settings.autostart { "已开启" } else { "未开启" },
                        settings.autostart,
                        palette,
                        move |_, _, cx| {
                            model_autostart.update(cx, |m, cx| m.toggle_autostart(cx));
                        },
                    )),
            )
            .when_some(autostart_err, |el, err| {
                el.child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.up)
                        .child(SharedString::from(err)),
                )
            }),
    );

    // About data & disclaimer
    content = content.child(
        div()
            .mt(px(4.0))
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(palette.chart_bg)
            .border_1()
            .border_color(palette.divider)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text)
                    .child("关于数据与免责声明"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(palette.dim)
                    .child("1. 行情来自公开可访问的第三方网页接口（腾讯/东方财富/新浪），非交易所授权行情。"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(palette.dim)
                    .child("2. 行情可能延迟、出错或中断，不构成任何投资建议。"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(palette.dim)
                    .child("3. 仅供个人学习与非商业使用，商业用途请自行获取持牌行情授权。"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(palette.dim)
                    .child("4. 本软件不提供、不存储或转售行情数据。"),
            ),
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(palette.divider)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("settings-back")
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .text_size(px(15.0))
                        .text_color(palette.dim)
                        .hover(|s| s.text_color(palette.text).bg(palette.hover))
                        .on_click(move |_, _window, cx| {
                            model_back.update(cx, |m, cx| {
                                m.route = if let Some(sym) = &m.core.selected_symbol {
                                    PanelRoute::Detail(sym.clone())
                                } else {
                                    PanelRoute::List
                                };
                                cx.notify();
                            });
                        })
                        .child("‹"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text)
                        .child("设置"),
                ),
        )
        .child(content)
        .into_any_element()
}

fn section(title: &'static str, pills: Vec<AnyElement>, palette: Palette) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(palette.dim)
                .child(title),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(4.0))
                .children(pills),
        )
        .into_any_element()
}

fn pill_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    palette: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id.into())
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .text_size(px(11.0))
        .bg(if active {
            palette.pill_active
        } else {
            palette.badge_bg
        })
        .text_color(if active { palette.text } else { palette.dim })
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .hover(|s| s.bg(palette.hover).text_color(palette.text))
        .on_click(on_click)
        .child(label.into())
        .into_any_element()
}
