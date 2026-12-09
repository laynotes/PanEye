use gpui_kit::{
    AnyElement, App, Entity, FontWeight, SharedString,
    component::{Icon, IconName},
    div, prelude::*, px,
};
#[cfg(target_os = "windows")]
use paneye_core::{
    TaskbarAlign, TaskbarColorStyle, TaskbarFontScale, TaskbarLayout, TaskbarMultiPick,
    TaskbarNameStyle, TaskbarSourceMode,
};
use paneye_core::{DisplayMode, SortMode, Source, ThemePreference, fmt_minute_of_day, short_name};

#[cfg(target_os = "windows")]
use crate::state::TaskbarField;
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
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(10.0));

    // Display Mode
    let mode_pills: Vec<AnyElement> = DisplayMode::UI_MODES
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
    let mode_title = if cfg!(target_os = "macos") {
        "菜单栏显示模式"
    } else if cfg!(target_os = "windows") {
        "看盘显示模式"
    } else {
        "状态栏显示模式"
    };
    content = content.child(section(mode_title, mode_pills, palette));

    // macOS-only menu bar position reset & drag hint
    #[cfg(target_os = "macos")]
    {
        let reset_menubar_btn = pill_btn(
            "menubar-reset-right",
            "靠右复位",
            false,
            palette,
            move |_, _, cx| {
                cx.defer(AppModel::reset_menubar_position);
            },
        );
        content = content.child(
            div()
                .w_full()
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
                                .child("菜单栏位置"),
                        )
                        .child(reset_menubar_btn),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.dim2)
                        .child("默认靠右并记住位置，支持按住 ⌘ 拖动调整"),
                ),
        );
    }

    // Windows taskbar stock display controls
    #[cfg(target_os = "windows")]
    {
        let m_tb_toggle = model_entity.clone();
        let mut taskbar_section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.dim)
                            .child("任务栏看盘（Win11 嵌入）"),
                    )
                    .child(pill_btn(
                        "toggle-taskbar-enabled",
                        if settings.taskbar_enabled {
                            "已开启"
                        } else {
                            "未开启"
                        },
                        settings.taskbar_enabled,
                        palette,
                        move |_, _, cx| {
                            let next = !settings.taskbar_enabled;
                            m_tb_toggle.update(cx, |m, cx| m.set_taskbar_enabled(next, cx));
                            cx.defer(|cx| {
                                AppModel::sync_taskbar(cx);
                                AppModel::refresh_tray_menu(cx);
                            });
                        },
                    )),
            );

        if settings.taskbar_enabled {
            let source_pills: Vec<AnyElement> = TaskbarSourceMode::ALL
                .iter()
                .map(|&mode| {
                    let m = model_entity.clone();
                    pill_btn(
                        format!("tb-src-{}", mode.label_zh()),
                        mode.label_zh(),
                        settings.taskbar_source_mode == mode,
                        palette,
                        move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_taskbar_source_mode(mode, cx));
                            cx.defer(AppModel::sync_taskbar);
                        },
                    )
                })
                .collect();

            let mut card = div()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(palette.chart_bg)
                .border_1()
                .border_color(palette.divider)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section("数据来源", source_pills, palette));

            if settings.taskbar_source_mode == TaskbarSourceMode::MultiStock {
                let slot_pills: Vec<AnyElement> = [2_u8, 3_u8, 4_u8]
                    .iter()
                    .map(|&cnt| {
                        let m = model_entity.clone();
                        pill_btn(
                            format!("tb-slots-{cnt}"),
                            format!("{cnt}只"),
                            settings.taskbar_slot_count == cnt,
                            palette,
                            move |_, _, cx| {
                                m.update(cx, |m, cx| m.set_taskbar_slot_count(cnt, cx));
                                cx.defer(AppModel::sync_taskbar);
                            },
                        )
                    })
                    .collect();
                card = card.child(section("同屏数量", slot_pills, palette));

                let pick_pills: Vec<AnyElement> = TaskbarMultiPick::ALL
                    .iter()
                    .map(|&pick| {
                        let m = model_entity.clone();
                        pill_btn(
                            format!("tb-pick-{}", pick.label_zh()),
                            pick.label_zh(),
                            settings.taskbar_multi_pick == pick,
                            palette,
                            move |_, _, cx| {
                                m.update(cx, |m, cx| m.set_taskbar_multi_pick(pick, cx));
                                cx.defer(AppModel::sync_taskbar);
                            },
                        )
                    })
                    .collect();
                card = card.child(section("选股方式", pick_pills, palette));

                if settings.taskbar_multi_pick == TaskbarMultiPick::WatchlistOrder {
                    let m_rot = model_entity.clone();
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(palette.dim)
                                    .child("分页轮播"),
                            )
                            .child(pill_btn(
                                "tb-multi-rotate",
                                if settings.taskbar_multi_rotate {
                                    "已开启"
                                } else {
                                    "未开启"
                                },
                                settings.taskbar_multi_rotate,
                                palette,
                                move |_, _, cx| {
                                    let next = !settings.taskbar_multi_rotate;
                                    m_rot.update(cx, |m, cx| m.set_taskbar_multi_rotate(next, cx));
                                    cx.defer(AppModel::sync_taskbar);
                                },
                            )),
                    );
                } else if !watchlist.is_empty() {
                    let pin_pills: Vec<AnyElement> = watchlist
                        .iter()
                        .map(|item| {
                            let sym = item.symbol.clone();
                            let active = settings.taskbar_pinned_symbols.contains(&sym);
                            let m = model_entity.clone();
                            pill_btn(
                                format!("tb-pin-{sym}"),
                                short_name(&item.name),
                                active,
                                palette,
                                move |_, _, cx| {
                                    m.update(cx, |m, cx| {
                                        m.toggle_taskbar_pinned_symbol(sym.clone(), cx);
                                    });
                                    cx.defer(AppModel::sync_taskbar);
                                },
                            )
                        })
                        .collect();
                    card = card.child(section("指定自选股", pin_pills, palette));
                }
            }

            let field_pills: Vec<AnyElement> = [
                (TaskbarField::Name, "名称/代码", settings.taskbar_show_name),
                (TaskbarField::Price, "最新价", settings.taskbar_show_price),
                (TaskbarField::Pct, "涨跌幅%", settings.taskbar_show_pct),
                (TaskbarField::Chg, "涨跌额", settings.taskbar_show_chg),
                (TaskbarField::Arrow, "箭头 ▲/▼", settings.taskbar_show_arrow),
            ]
            .into_iter()
            .map(|(field, label, active)| {
                let m = model_entity.clone();
                pill_btn(
                    format!("tb-field-{label}"),
                    label,
                    active,
                    palette,
                    move |_, _, cx| {
                        m.update(cx, |m, cx| m.toggle_taskbar_field(field, cx));
                        cx.defer(AppModel::sync_taskbar);
                    },
                )
            })
            .collect();
            card = card.child(section("展示内容", field_pills, palette));

            if settings.taskbar_show_name {
                let name_pills: Vec<AnyElement> = TaskbarNameStyle::ALL
                    .iter()
                    .map(|&ns| {
                        let m = model_entity.clone();
                        pill_btn(
                            format!("tb-name-{}", ns.label_zh()),
                            ns.label_zh(),
                            settings.taskbar_name_style == ns,
                            palette,
                            move |_, _, cx| {
                                m.update(cx, |m, cx| m.set_taskbar_name_style(ns, cx));
                                cx.defer(AppModel::sync_taskbar);
                            },
                        )
                    })
                    .collect();
                card = card.child(section("名称形式", name_pills, palette));
            }

            let layout_pills: Vec<AnyElement> = TaskbarLayout::ALL
                .iter()
                .map(|&layout| {
                    let m = model_entity.clone();
                    pill_btn(
                        format!("tb-layout-{}", layout.label_zh()),
                        layout.label_zh(),
                        settings.taskbar_layout == layout,
                        palette,
                        move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_taskbar_layout(layout, cx));
                            cx.defer(AppModel::sync_taskbar);
                        },
                    )
                })
                .collect();
            card = card.child(section("排版布局", layout_pills, palette));

            let font_pills: Vec<AnyElement> = TaskbarFontScale::ALL
                .iter()
                .map(|&scale| {
                    let m = model_entity.clone();
                    pill_btn(
                        format!("tb-font-{}", scale.label_zh()),
                        scale.label_zh(),
                        settings.taskbar_font_scale == scale,
                        palette,
                        move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_taskbar_font_scale(scale, cx));
                            cx.defer(AppModel::sync_taskbar);
                        },
                    )
                })
                .collect();
            card = card.child(section("字号", font_pills, palette));

            let color_pills: Vec<AnyElement> = TaskbarColorStyle::ALL
                .iter()
                .map(|&style| {
                    let m = model_entity.clone();
                    pill_btn(
                        format!("tb-color-{}", style.label_zh()),
                        style.label_zh(),
                        settings.taskbar_color_style == style,
                        palette,
                        move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_taskbar_color_style(style, cx));
                            cx.defer(AppModel::sync_taskbar);
                        },
                    )
                })
                .collect();
            card = card.child(section("配色", color_pills, palette));

            let align_pills: Vec<AnyElement> = TaskbarAlign::ALL
                .iter()
                .map(|&align| {
                    let m = model_entity.clone();
                    pill_btn(
                        format!("tb-align-{}", align.label_zh()),
                        align.label_zh(),
                        settings.taskbar_align == align,
                        palette,
                        move |_, _, cx| {
                            m.update(cx, |m, cx| m.set_taskbar_align(align, cx));
                            cx.defer(AppModel::sync_taskbar);
                        },
                    )
                })
                .collect();
            card = card.child(section("停靠位置", align_pills, palette));

            let make_offset_btn = |delta: i32| {
                let m = model_entity.clone();
                let label = if delta > 0 {
                    format!("+{delta}")
                } else {
                    delta.to_string()
                };
                pill_btn(
                    format!("tb-off-{delta}"),
                    label,
                    false,
                    palette,
                    move |_, _, cx| {
                        m.update(cx, |m, cx| m.nudge_taskbar_offset_px(delta, cx));
                        cx.defer(AppModel::sync_taskbar);
                    },
                )
            };
            let m_reset = model_entity.clone();
            let offset_row = vec![
                make_offset_btn(-24),
                make_offset_btn(-8),
                pill_btn(
                    "tb-off-reset",
                    format!("归零 ({}px)", settings.taskbar_offset_px),
                    settings.taskbar_offset_px == 0,
                    palette,
                    move |_, _, cx| {
                        m_reset.update(cx, |m, cx| m.reset_taskbar_offset_px(cx));
                        cx.defer(AppModel::sync_taskbar);
                    },
                ),
                make_offset_btn(8),
                make_offset_btn(24),
            ];

            card = card
                .child(section("水平偏移", offset_row, palette))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.dim2)
                        .child("自动：任务栏居中时靠左空位（自动避让小组件），左对齐时靠托盘左侧"),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.dim2)
                        .child("单击展开看板 · 双击开主窗口 · 右键菜单"),
                );

            taskbar_section = taskbar_section.child(card);
        }
        content = content.child(taskbar_section);
    }

    // Windows desktop floating mini bar controls
    #[cfg(target_os = "windows")]
    {
        let m_pill_toggle = model_entity.clone();
        let mut pill_section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.dim)
                            .child("桌面悬浮条（置顶看盘）"),
                    )
                    .child(pill_btn(
                        "toggle-floating-pill",
                        if settings.floating_pill_enabled {
                            "已开启"
                        } else {
                            "未开启"
                        },
                        settings.floating_pill_enabled,
                        palette,
                        move |_, _, cx| {
                            let next = !settings.floating_pill_enabled;
                            m_pill_toggle.update(cx, |m, cx| m.set_floating_pill_enabled(next, cx));
                            cx.defer(|cx| {
                                crate::window_manager::sync_floating_pill(cx);
                                AppModel::refresh_tray_menu(cx);
                            });
                        },
                    )),
            );

        if settings.floating_pill_enabled {
            let m_compact_std = model_entity.clone();
            let m_compact_min = model_entity.clone();
            let style_pills = vec![
                pill_btn(
                    "pill-style-std",
                    "跟随模式",
                    !settings.floating_pill_compact,
                    palette,
                    move |_, _, cx| {
                        m_compact_std.update(cx, |m, cx| m.set_floating_pill_compact(false, cx));
                    },
                ),
                pill_btn(
                    "pill-style-compact",
                    "极简省宽",
                    settings.floating_pill_compact,
                    palette,
                    move |_, _, cx| {
                        m_compact_min.update(cx, |m, cx| m.set_floating_pill_compact(true, cx));
                    },
                ),
            ];

            let opacity_pills: Vec<AnyElement> = [70_u8, 85, 95, 100]
                .iter()
                .map(|&op| {
                    let m_op = model_entity.clone();
                    pill_btn(
                        format!("pill-op-{op}"),
                        format!("{op}%"),
                        settings.floating_pill_opacity == op,
                        palette,
                        move |_, _, cx| {
                            m_op.update(cx, |m, cx| m.set_floating_pill_opacity(op, cx));
                        },
                    )
                })
                .collect();

            let reset_btn = pill_btn(
                "pill-reset-pos",
                "重置到右下角",
                false,
                palette,
                move |_, _, cx| {
                    cx.defer(|cx| crate::window_manager::reset_floating_pill_position(cx));
                },
            );

            pill_section = pill_section.child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(palette.chart_bg)
                    .border_1()
                    .border_color(palette.divider)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(section("悬浮条样式", style_pills, palette))
                    .child(section("悬浮条不透明度", opacity_pills, palette))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(palette.dim2)
                                    .child("可拖动至任意位置，单击展开主面板"),
                            )
                            .child(reset_btn),
                    ),
            );
        }
        content = content.child(pill_section);
    }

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

    // Configurable auto-polling window (defaults to workdays 09:00-16:00)
    let m_poll_win = model_entity.clone();
    let mut poll_window_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.dim)
                        .child("自动轮询时段"),
                )
                .child(pill_btn(
                    "toggle-poll-window",
                    if settings.poll_window_enabled {
                        "已开启"
                    } else {
                        "不限制"
                    },
                    settings.poll_window_enabled,
                    palette,
                    move |_, _, cx| {
                        let next = !settings.poll_window_enabled;
                        m_poll_win.update(cx, |m, cx| m.set_poll_window_enabled(next, cx));
                    },
                )),
        );

    if settings.poll_window_enabled {
        let start_min = settings.poll_start_minute.min(1425);
        let end_min = settings.poll_end_minute.clamp(start_min + 15, 1440);

        let m_day_wk = model_entity.clone();
        let m_day_all = model_entity.clone();
        let day_pills = vec![
            pill_btn(
                "poll-day-workdays",
                "仅工作日",
                settings.poll_weekdays_only,
                palette,
                move |_, _, cx| {
                    m_day_wk.update(cx, |m, cx| m.set_poll_weekdays_only(true, cx));
                },
            ),
            pill_btn(
                "poll-day-everyday",
                "每天",
                !settings.poll_weekdays_only,
                palette,
                move |_, _, cx| {
                    m_day_all.update(cx, |m, cx| m.set_poll_weekdays_only(false, cx));
                },
            ),
        ];

        let preset_pills: Vec<AnyElement> = [
            ("09:00-16:00", 540_u16, 960_u16),
            ("09:15-15:00", 555_u16, 900_u16),
            ("09:00-16:30", 540_u16, 990_u16),
        ]
        .iter()
        .map(|&(label, ps, pe)| {
            let m_pre = model_entity.clone();
            pill_btn(
                format!("poll-preset-{ps}-{pe}"),
                label,
                start_min == ps && end_min == pe,
                palette,
                move |_, _, cx| {
                    m_pre.update(cx, |m, cx| m.set_poll_window_minutes(ps, pe, cx));
                },
            )
        })
        .collect();

        let m_s_dec = model_entity.clone();
        let m_s_inc = model_entity.clone();
        let m_e_dec = model_entity.clone();
        let m_e_inc = model_entity.clone();

        poll_window_section = poll_window_section.child(
            div()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(palette.chart_bg)
                .border_1()
                .border_color(palette.divider)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section("生效日期", day_pills, palette))
                .child(section("快捷时段", preset_pills, palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(palette.dim)
                                .child("自定义时段"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(pill_btn(
                                    "poll-start-dec",
                                    "-",
                                    false,
                                    palette,
                                    move |_, _, cx| {
                                        let next_s = start_min.saturating_sub(15);
                                        m_s_dec.update(cx, |m, cx| {
                                            m.set_poll_window_minutes(next_s, end_min, cx);
                                        });
                                    },
                                ))
                                .child(
                                    div()
                                        .min_w(px(38.0))
                                        .text_size(px(11.0))
                                        .text_color(palette.text)
                                        .flex()
                                        .justify_center()
                                        .child(SharedString::from(fmt_minute_of_day(start_min))),
                                )
                                .child(pill_btn(
                                    "poll-start-inc",
                                    "+",
                                    false,
                                    palette,
                                    move |_, _, cx| {
                                        let next_s =
                                            (start_min + 15).min(end_min.saturating_sub(15));
                                        m_s_inc.update(cx, |m, cx| {
                                            m.set_poll_window_minutes(next_s, end_min, cx);
                                        });
                                    },
                                ))
                                .child(div().text_size(px(11.0)).text_color(palette.dim2).child("~"))
                                .child(pill_btn(
                                    "poll-end-dec",
                                    "-",
                                    false,
                                    palette,
                                    move |_, _, cx| {
                                        let next_e = end_min.saturating_sub(15).max(start_min + 15);
                                        m_e_dec.update(cx, |m, cx| {
                                            m.set_poll_window_minutes(start_min, next_e, cx);
                                        });
                                    },
                                ))
                                .child(
                                    div()
                                        .min_w(px(38.0))
                                        .text_size(px(11.0))
                                        .text_color(palette.text)
                                        .flex()
                                        .justify_center()
                                        .child(SharedString::from(fmt_minute_of_day(end_min))),
                                )
                                .child(pill_btn(
                                    "poll-end-inc",
                                    "+",
                                    false,
                                    palette,
                                    move |_, _, cx| {
                                        let next_e = (end_min + 15).min(1440);
                                        m_e_inc.update(cx, |m, cx| {
                                            m.set_poll_window_minutes(start_min, next_e, cx);
                                        });
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.dim2)
                        .child("默认工作日 09:00-16:00，非时段内停止自动请求防封禁，仍可手动刷新"),
                ),
        );
    }
    content = content.child(poll_window_section);

    // Sort mode
    let sort_pills: Vec<AnyElement> = SortMode::ALL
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
                    AppModel::sync_tray(cx);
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
    let autostart_label = if cfg!(target_os = "macos") {
        "开机自启 (LaunchAgent)"
    } else if cfg!(target_os = "windows") {
        "开机自启 (开机登录启动)"
    } else {
        "开机自启"
    };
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
                            .child(autostart_label),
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
                        .id("settings-back")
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
                                m.route = if let Some(sym) = &m.core.selected_symbol {
                                    PanelRoute::Detail(sym.clone())
                                } else {
                                    PanelRoute::List
                                };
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
