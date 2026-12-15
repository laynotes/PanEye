use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyElement, BorderStyle, Bounds, FontWeight, IntoElement, PathBuilder, Pixels, Point,
    SharedString, Styled, Window, base::plot::scale::{Scale, ScaleLinear}, canvas, div, fill,
    outline, point, prelude::*, px, size,
};
use paneye_core::{
    Candle, ChartData, KlinePeriod, Market, MinutePoint, fmt_pct, fmt_price, fmt_price_commas,
};

use crate::theme::{Palette, with_alpha};

pub const CHART_HEIGHT: f32 = 136.0;
const PAD_L: f32 = 4.0;
const PAD_R: f32 = 48.0;
const PAD_T: f32 = 8.0;
const PAD_B: f32 = 8.0;

const DESK_PAD_L: f32 = 12.0;
const DESK_PAD_R: f32 = 68.0;
const DESK_PAD_T: f32 = 28.0;
const DESK_PAD_B: f32 = 22.0;

#[derive(Debug, Clone)]
pub struct DesktopChartOptions {
    pub show_ma: bool,
    pub show_vol: bool,
    pub show_crosshair: bool,
    pub hover_pos: Option<Point<Pixels>>,
    pub bounds_sink: Rc<Cell<Option<Bounds<Pixels>>>>,
}

#[derive(Debug, Clone, Copy)]
struct ChartPaintLayout {
    ox: f32,
    oy: f32,
    pad_l: f32,
    pad_t: f32,
    plot_w: f32,
    main_h: f32,
    vol_h: f32,
    vol_top: f32,
    show_ma: bool,
    show_vol: bool,
    filled_up_candles: bool,
}

fn desktop_vertical_split(total_h: f32, show_vol: bool) -> (f32, f32, f32) {
    let plot_h = (total_h - DESK_PAD_T - DESK_PAD_B).max(40.0);
    if show_vol {
        let vol_h = (plot_h * 0.20).clamp(24.0, 140.0);
        let main_h = (plot_h - vol_h - 16.0).max(40.0);
        let vol_top = DESK_PAD_T + main_h + 16.0;
        (main_h, vol_h, vol_top)
    } else {
        (plot_h, 0.0, DESK_PAD_T + plot_h)
    }
}

pub fn render_sparkline(
    points: &[f64],
    prev_close: f64,
    is_up: bool,
    palette: Palette,
) -> AnyElement {
    let pts = points.to_vec();
    let color = if is_up { palette.up } else { palette.down };

    canvas(
        |bounds, _window, _cx| bounds,
        move |bounds, _, window, _cx| {
            if pts.len() < 2 {
                return;
            }
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w <= 2.0 || h <= 2.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();

            let mut lo = pts.iter().copied().fold(f64::INFINITY, f64::min);
            let mut hi = pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if prev_close > 0.0 {
                lo = lo.min(prev_close);
                hi = hi.max(prev_close);
            }
            let span = (hi - lo).max(hi * 0.002).max(0.01);
            lo -= span * 0.1;
            hi += span * 0.1;

            let y_scale = ScaleLinear::new([lo, hi], [h - 2.0, 2.0]);
            let mut builder = PathBuilder::stroke(px(1.2));
            let denom = (pts.len() - 1) as f32;
            let draw_w = (w - 2.0).max(1.0);
            for (i, val) in pts.iter().enumerate() {
                let x = ox + 1.0 + (i as f32 / denom) * draw_w;
                let y = oy + y_scale.tick(val).unwrap_or(h * 0.5);
                if i == 0 {
                    builder.move_to(point(px(x), px(y)));
                } else {
                    builder.line_to(point(px(x), px(y)));
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(44.0))
    .h(px(18.0))
    .into_any_element()
}

#[derive(Debug, Clone)]
pub enum TooltipContent {
    Minute {
        time: String,
        price: String,
        pct: String,
        pct_val: f64,
    },
    Candle {
        time: String,
        open: String,
        high: String,
        low: String,
        close: String,
        close_delta: f64,
    },
}

pub struct ChartSummary {
    pub hi_label: String,
    pub lo_label: String,
    pub tooltip: Option<(f32, TooltipContent)>,
}

fn minute_tooltip_content(
    pt: &MinutePoint,
    prev_close: f64,
    market: Market,
    use_commas: bool,
) -> TooltipContent {
    let pct_val = if prev_close > 0.0 {
        (pt.price - prev_close) / prev_close * 100.0
    } else {
        0.0
    };
    let price = if use_commas {
        fmt_price_commas(pt.price, market)
    } else {
        fmt_price(pt.price, market)
    };
    TooltipContent::Minute {
        time: pt.time.clone(),
        price,
        pct: fmt_pct(pct_val),
        pct_val,
    }
}

fn candle_tooltip_content(c: &Candle, market: Market) -> TooltipContent {
    TooltipContent::Candle {
        time: short_candle_time(&c.time).to_string(),
        open: fmt_price(c.open, market),
        high: fmt_price(c.high, market),
        low: fmt_price(c.low, market),
        close: fmt_price(c.close, market),
        close_delta: c.close - c.open,
    }
}

pub fn compute_chart_summary(
    data: &ChartData,
    market: Market,
    bounds: Option<Bounds<Pixels>>,
    hover_pos: Option<Point<Pixels>>,
) -> Option<ChartSummary> {
    let plot_w = bounds
        .map(|b| {
            let w: f32 = b.size.width.into();
            (w - PAD_L - PAD_R).max(20.0)
        })
        .unwrap_or(236.0);

    match data {
        ChartData::Minute { prev_close, points } => {
            if points.is_empty() {
                return None;
            }
            let (lo, hi) = minute_bounds(points, *prev_close);
            let tooltip = compute_hover_rel_x(bounds, hover_pos, PAD_L, plot_w).map(|rel_x| {
                let n = points.len();
                let idx = if n <= 1 {
                    0
                } else {
                    (((rel_x - PAD_L) / plot_w) * (n - 1) as f32)
                        .round()
                        .clamp(0.0, (n - 1) as f32) as usize
                };
                let pt = &points[idx];
                (rel_x, minute_tooltip_content(pt, *prev_close, market, false))
            });

            Some(ChartSummary {
                hi_label: fmt_price(hi, market),
                lo_label: fmt_price(lo, market),
                tooltip,
            })
        }
        ChartData::Candles(candles) => {
            if candles.is_empty() {
                return None;
            }
            let (lo, hi) = candle_bounds(candles);
            let tooltip = compute_hover_rel_x(bounds, hover_pos, PAD_L, plot_w).map(|rel_x| {
                let n = candles.len();
                let step = plot_w / n as f32;
                let idx = (((rel_x - PAD_L) / step) - 0.5)
                    .round()
                    .clamp(0.0, (n - 1) as f32) as usize;
                let c = &candles[idx];
                (rel_x, candle_tooltip_content(c, market))
            });

            Some(ChartSummary {
                hi_label: fmt_price(hi, market),
                lo_label: fmt_price(lo, market),
                tooltip,
            })
        }
    }
}

pub fn render_chart_canvas(
    data: ChartData,
    current_price: f64,
    palette: Palette,
    hover_pos: Option<Point<Pixels>>,
    bounds_sink: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> AnyElement {
    canvas(
        move |bounds, _window, _cx| {
            bounds_sink.set(Some(bounds));
            bounds
        },
        move |bounds, _, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w <= PAD_L + PAD_R + 10.0 || h <= PAD_T + PAD_B + 10.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();

            let plot_w = w - PAD_L - PAD_R;
            let plot_h = h - PAD_T - PAD_B;
            let main_h = plot_h * 0.72;
            let vol_h = plot_h * 0.22;
            let vol_top = PAD_T + main_h + plot_h * 0.06;
            let layout = ChartPaintLayout {
                ox,
                oy,
                pad_l: PAD_L,
                pad_t: PAD_T,
                plot_w,
                main_h,
                vol_h,
                vol_top,
                show_ma: true,
                show_vol: true,
                filled_up_candles: false,
            };

            match &data {
                ChartData::Minute { prev_close, points } => {
                    paint_minute(points, *prev_close, current_price, layout, palette, window);
                }
                ChartData::Candles(candles) => {
                    let slice = if candles.len() > 48 {
                        &candles[candles.len() - 48..]
                    } else {
                        candles.as_slice()
                    };
                    paint_candles(slice, layout, palette, window);
                }
            }

            if let Some(rel_x) = compute_hover_rel_x(Some(bounds), hover_pos, PAD_L, plot_w) {
                let x = ox + rel_x;
                let mut cross = PathBuilder::stroke(px(1.0)).dash_array(&[px(2.0), px(2.0)]);
                cross.move_to(point(px(x), px(oy + PAD_T)));
                cross.line_to(point(px(x), px(oy + PAD_T + main_h)));
                if let Ok(path) = cross.build() {
                    window.paint_path(path, palette.crosshair);
                }
            }
        },
    )
    .w_full()
    .h(px(CHART_HEIGHT))
    .into_any_element()
}

pub fn render_desktop_chart_with_overlays(
    data: ChartData,
    market: Market,
    period: KlinePeriod,
    current_price: f64,
    palette: Palette,
    opts: DesktopChartOptions,
    on_resize: impl Fn(&mut Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let hover_pos = opts.hover_pos;
    let bounds_sink = opts.bounds_sink;
    let bounds = bounds_sink.get();
    let total_w = bounds.map(|b| f32::from(b.size.width)).unwrap_or(680.0);
    let total_h = bounds.map(|b| f32::from(b.size.height)).unwrap_or(420.0);
    let desk_plot_w = (total_w - DESK_PAD_L - DESK_PAD_R).max(40.0);
    let (main_h, _, vol_top) = desktop_vertical_split(total_h, opts.show_vol);

    let (y_labels, legend_items, left_axis_label, right_axis_label, tooltip) = match &data {
        ChartData::Minute { prev_close, points } => {
            let (lo, hi) = if points.is_empty() {
                (current_price * 0.99, current_price * 1.01)
            } else {
                minute_bounds(points, *prev_close)
            };
            let labels = (0..=5)
                .map(|i| {
                    let val = hi - (hi - lo) * (i as f64 / 5.0);
                    fmt_price_commas(val, market)
                })
                .collect::<Vec<_>>();
            let latest = points.last().map(|p| p.price).unwrap_or(current_price);
            let leg = vec![
                ("分时".to_string(), palette.dim),
                (
                    format!("最新 {}", fmt_price_commas(latest, market)),
                    if latest >= *prev_close {
                        palette.up
                    } else {
                        palette.down
                    },
                ),
                (
                    format!("昨收 {}", fmt_price_commas(*prev_close, market)),
                    palette.dim,
                ),
            ];
            let tip = if opts.show_crosshair && !points.is_empty() {
                compute_hover_rel_x(bounds, hover_pos, DESK_PAD_L, desk_plot_w).map(|rel_x| {
                    let n = points.len();
                    let idx = if n <= 1 {
                        0
                    } else {
                        (((rel_x - DESK_PAD_L) / desk_plot_w) * (n - 1) as f32)
                            .round()
                            .clamp(0.0, (n - 1) as f32) as usize
                    };
                    let pt = &points[idx];
                    (rel_x, minute_tooltip_content(pt, *prev_close, market, true))
                })
            } else {
                None
            };
            (labels, leg, "09:30".to_string(), "15:00".to_string(), tip)
        }
        ChartData::Candles(candles) => {
            let (lo, hi) = if candles.is_empty() {
                (0.0, 1.0)
            } else {
                candle_bounds(candles)
            };
            let labels = (0..=5)
                .map(|i| {
                    let val = hi - (hi - lo) * (i as f64 / 5.0);
                    fmt_price_commas(val, market)
                })
                .collect::<Vec<_>>();
            let leg = if opts.show_ma {
                let last_ma = |p: usize| -> Option<f64> {
                    if candles.len() < p {
                        return None;
                    }
                    let slice = &candles[candles.len() - p..];
                    Some(slice.iter().map(|c| c.close).sum::<f64>() / p as f64)
                };
                let fmt_ma = |name: &str, p: usize| -> String {
                    match last_ma(p) {
                        Some(v) => format!("{name} {}", fmt_price_commas(v, market)),
                        None => name.to_string(),
                    }
                };
                vec![
                    (fmt_ma("MA5", 5), palette.ma5),
                    (fmt_ma("MA10", 10), palette.ma10),
                    (fmt_ma("MA20", 20), palette.ma20),
                ]
            } else {
                Vec::new()
            };
            let span_label = match period {
                KlinePeriod::Min5 => format!("近{}根5分", candles.len()),
                KlinePeriod::Day => format!("近{}日", candles.len()),
                KlinePeriod::Week => format!("近{}周", candles.len()),
                KlinePeriod::Month => format!("近{}月", candles.len()),
                KlinePeriod::Minute => "分时".to_string(),
            };
            let tip = if opts.show_crosshair && !candles.is_empty() {
                compute_hover_rel_x(bounds, hover_pos, DESK_PAD_L, desk_plot_w).map(|rel_x| {
                    let n = candles.len();
                    let step = desk_plot_w / n as f32;
                    let idx = (((rel_x - DESK_PAD_L) / step) - 0.5)
                        .round()
                        .clamp(0.0, (n - 1) as f32) as usize;
                    let c = &candles[idx];
                    (rel_x, candle_tooltip_content(c, market))
                })
            } else {
                None
            };
            (labels, leg, span_label, "最新".to_string(), tip)
        }
    };

    let data_for_canvas = data.clone();
    let bounds_for_canvas = bounds_sink.clone();
    let canvas_el = canvas(
        move |b, window, cx| {
            let prev = bounds_for_canvas.get().map(|old| old.size);
            bounds_for_canvas.set(Some(b));
            if prev != Some(b.size) {
                on_resize(window, cx);
            }
            b
        },
        move |b, _, window, _cx| {
            let w: f32 = b.size.width.into();
            let h: f32 = b.size.height.into();
            if w <= DESK_PAD_L + DESK_PAD_R + 20.0 || h <= DESK_PAD_T + DESK_PAD_B + 40.0 {
                return;
            }
            let ox: f32 = b.origin.x.into();
            let oy: f32 = b.origin.y.into();
            let plot_w = w - DESK_PAD_L - DESK_PAD_R;
            let (m_h, v_h, v_top) = desktop_vertical_split(h, opts.show_vol);

            // 5 horizontal background gridlines
            for i in 0..=5 {
                let y = oy + DESK_PAD_T + m_h * (i as f32 / 5.0);
                let mut grid = PathBuilder::stroke(px(1.0));
                grid.move_to(point(px(ox + DESK_PAD_L), px(y)));
                grid.line_to(point(px(ox + DESK_PAD_L + plot_w), px(y)));
                if let Ok(path) = grid.build() {
                    window.paint_path(path, palette.desktop_grid);
                }
            }

            let layout = ChartPaintLayout {
                ox,
                oy,
                pad_l: DESK_PAD_L,
                pad_t: DESK_PAD_T,
                plot_w,
                main_h: m_h,
                vol_h: v_h,
                vol_top: v_top,
                show_ma: opts.show_ma,
                show_vol: opts.show_vol,
                filled_up_candles: true,
            };

            match &data_for_canvas {
                ChartData::Minute { prev_close, points } => {
                    paint_minute(points, *prev_close, current_price, layout, palette, window);
                }
                ChartData::Candles(candles) => {
                    paint_candles(candles, layout, palette, window);
                }
            }

            if opts.show_crosshair
                && let Some(rel_x) = compute_hover_rel_x(Some(b), hover_pos, DESK_PAD_L, plot_w)
            {
                let x = ox + rel_x;
                let mut v_cross = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
                v_cross.move_to(point(px(x), px(oy + DESK_PAD_T)));
                v_cross.line_to(point(px(x), px(oy + DESK_PAD_T + m_h)));
                if let Ok(path) = v_cross.build() {
                    window.paint_path(path, palette.crosshair);
                }
                if let Some(pos) = hover_pos {
                    let mouse_y: f32 = pos.y.into();
                    let clamped_y = mouse_y.clamp(oy + DESK_PAD_T, oy + DESK_PAD_T + m_h);
                    let mut h_cross = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
                    h_cross.move_to(point(px(ox + DESK_PAD_L), px(clamped_y)));
                    h_cross.line_to(point(px(ox + DESK_PAD_L + plot_w), px(clamped_y)));
                    if let Ok(path) = h_cross.build() {
                        window.paint_path(path, palette.crosshair);
                    }
                }
            }
        },
    )
    .w_full()
    .h_full()
    .into_any_element();

    let mut container = div()
        .relative()
        .w_full()
        .h_full()
        .bg(palette.desktop_bg)
        .overflow_hidden()
        .child(canvas_el);

    if !legend_items.is_empty() {
        container = container.child(
            div()
                .absolute()
                .top(px(8.0))
                .left(px(14.0))
                .flex()
                .items_center()
                .gap(px(14.0))
                .text_size(px(10.5))
                .children(legend_items.into_iter().map(|(label, col)| {
                    div()
                        .text_color(col)
                        .child(SharedString::from(label))
                        .into_any_element()
                })),
        );
    }

    for (i, label) in y_labels.into_iter().enumerate() {
        let y = DESK_PAD_T + main_h * (i as f32 / 5.0) - 6.0;
        container = container.child(
            div()
                .absolute()
                .top(px(y))
                .left(px(DESK_PAD_L + desk_plot_w + 8.0))
                .text_size(px(10.0))
                .text_color(palette.dim2)
                .child(SharedString::from(label)),
        );
    }

    if opts.show_vol {
        container = container.child(
            div()
                .absolute()
                .top(px((vol_top - 13.0).max(DESK_PAD_T)))
                .left(px(DESK_PAD_L + desk_plot_w * 0.5 - 16.0))
                .text_size(px(10.0))
                .text_color(palette.dim2)
                .child("成交量"),
        );
    }

    container = container
        .child(
            div()
                .absolute()
                .bottom(px(5.0))
                .left(px(DESK_PAD_L))
                .text_size(px(10.0))
                .text_color(palette.dim2)
                .child(SharedString::from(left_axis_label)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(5.0))
                .left(px((DESK_PAD_L + desk_plot_w - 28.0).max(DESK_PAD_L)))
                .text_size(px(10.0))
                .text_color(palette.dim2)
                .child(SharedString::from(right_axis_label)),
        );

    if let Some((rel_x, content)) = tooltip {
        container = container.child(render_chart_tooltip(
            rel_x,
            content,
            total_w,
            DESK_PAD_R,
            6.0,
            10.5,
            palette,
        ));
    }

    container.into_any_element()
}

pub fn render_chart_with_overlays(
    data: ChartData,
    market: Market,
    current_price: f64,
    palette: Palette,
    hover_pos: Option<Point<Pixels>>,
    bounds_sink: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> AnyElement {
    let data = match data {
        ChartData::Candles(candles) if candles.len() > 48 => {
            ChartData::Candles(candles[candles.len() - 48..].to_vec())
        }
        other => other,
    };
    let summary = compute_chart_summary(&data, market, bounds_sink.get(), hover_pos);
    let canvas_el = render_chart_canvas(data, current_price, palette, hover_pos, bounds_sink.clone());

    let mut container = div()
        .relative()
        .w_full()
        .h(px(CHART_HEIGHT))
        .rounded(px(6.0))
        .bg(palette.chart_bg)
        .overflow_hidden()
        .child(canvas_el);

    if let Some(summary) = summary {
        container = container
            .child(
                div()
                    .absolute()
                    .top(px(6.0))
                    .right(px(4.0))
                    .text_size(px(9.5))
                    .text_color(palette.dim2)
                    .child(SharedString::from(summary.hi_label)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(PAD_T + (CHART_HEIGHT - PAD_T - PAD_B) * 0.72 - 12.0))
                    .right(px(4.0))
                    .text_size(px(9.5))
                    .text_color(palette.dim2)
                    .child(SharedString::from(summary.lo_label)),
            );

        if let Some((rel_x, content)) = summary.tooltip {
            let panel_w = bounds_sink
                .get()
                .map(|b| f32::from(b.size.width))
                .unwrap_or(328.0);
            container = container.child(render_chart_tooltip(
                rel_x,
                content,
                panel_w,
                PAD_R,
                4.0,
                10.0,
                palette,
            ));
        }
    }

    container.into_any_element()
}

fn text_visual_width(s: &str, font_size: f32) -> f32 {
    s.chars()
        .map(|c| {
            if c.is_ascii() {
                font_size * 0.62
            } else {
                font_size * 1.05
            }
        })
        .sum()
}

fn estimated_tooltip_width(content: &TooltipContent, font_size: f32) -> f32 {
    let outer_pad = 16.0;
    match content {
        TooltipContent::Minute {
            time, price, pct, ..
        } => {
            outer_pad
                + 12.0
                + text_visual_width(time, font_size)
                + text_visual_width(price, font_size)
                + text_visual_width(pct, font_size)
        }
        TooltipContent::Candle {
            time,
            open,
            high,
            low,
            close,
            ..
        } => {
            let labels_w = font_size * 1.05 * 4.0;
            let vals_w = text_visual_width(time, font_size)
                + text_visual_width(open, font_size)
                + text_visual_width(high, font_size)
                + text_visual_width(low, font_size)
                + text_visual_width(close, font_size);
            outer_pad + 32.0 + labels_w + vals_w
        }
    }
}

fn tooltip_kv(
    label: &'static str,
    val: String,
    val_color: gpui_kit::Rgba,
    val_weight: FontWeight,
    palette: Palette,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .child(div().text_color(palette.hint_dim).child(label))
        .child(
            div()
                .font_weight(val_weight)
                .text_color(val_color)
                .child(SharedString::from(val)),
        )
        .into_any_element()
}

fn render_chart_tooltip(
    rel_x: f32,
    content: TooltipContent,
    total_w: f32,
    pad_r: f32,
    top_px: f32,
    font_size: f32,
    palette: Palette,
) -> AnyElement {
    let approx_w = estimated_tooltip_width(&content, font_size).min((total_w - 8.0).max(40.0));
    let plot_right = (total_w - pad_r - 4.0).max(4.0);
    let max_left = if approx_w + 8.0 <= plot_right {
        (plot_right - approx_w).max(4.0)
    } else {
        (total_w - approx_w - 4.0).max(4.0)
    };
    let left = (rel_x - approx_w * 0.5).clamp(4.0, max_left);

    let mut card = div()
        .absolute()
        .top(px(top_px))
        .left(px(left))
        .px(px(8.0))
        .py(px(3.5))
        .rounded(px(6.0))
        .bg(palette.hint_bg)
        .border_1()
        .border_color(palette.hint_border)
        .shadow_sm()
        .flex()
        .items_center()
        .gap(px(6.0))
        .whitespace_nowrap()
        .text_size(px(font_size));

    card = match content {
        TooltipContent::Minute {
            time,
            price,
            pct,
            pct_val,
        } => {
            let val_col = if pct_val.abs() <= 0.0001 {
                palette.hint_text
            } else {
                palette.price_color(pct_val)
            };
            card.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.hint_dim)
                    .child(SharedString::from(time)),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(val_col)
                    .child(SharedString::from(price)),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(val_col)
                    .child(SharedString::from(pct)),
            )
        }
        TooltipContent::Candle {
            time,
            open,
            high,
            low,
            close,
            close_delta,
        } => {
            let close_col = if close_delta > 0.0001 {
                palette.up
            } else if close_delta < -0.0001 {
                palette.down
            } else {
                palette.hint_text
            };
            card.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.hint_text)
                    .child(SharedString::from(time)),
            )
            .child(tooltip_kv("开", open, palette.hint_text, FontWeight::MEDIUM, palette))
            .child(tooltip_kv("高", high, palette.up, FontWeight::MEDIUM, palette))
            .child(tooltip_kv("低", low, palette.down, FontWeight::MEDIUM, palette))
            .child(tooltip_kv("收", close, close_col, FontWeight::SEMIBOLD, palette))
        }
    };

    card.into_any_element()
}

fn compute_hover_rel_x(
    bounds: Option<Bounds<Pixels>>,
    hover_pos: Option<Point<Pixels>>,
    pad_l: f32,
    plot_w: f32,
) -> Option<f32> {
    let bounds = bounds?;
    let pos = hover_pos?;
    if !bounds.contains(&pos) {
        return None;
    }
    let rel_x: f32 = (pos.x - bounds.origin.x).into();
    if rel_x < pad_l || rel_x > pad_l + plot_w {
        return None;
    }
    Some(rel_x)
}

fn minute_bounds(points: &[MinutePoint], prev_close: f64) -> (f64, f64) {
    let mut lo = points.iter().map(|p| p.price).fold(f64::INFINITY, f64::min);
    let mut hi = points
        .iter()
        .map(|p| p.price)
        .fold(f64::NEG_INFINITY, f64::max);
    if prev_close > 0.0 {
        lo = lo.min(prev_close);
        hi = hi.max(prev_close);
    }
    let pad = (hi - lo) * 0.12;
    let fallback_pad = prev_close.max(hi) * 0.002;
    let delta = if pad > 0.0 { pad } else { fallback_pad.max(0.01) };
    (lo - delta, hi + delta)
}

fn candle_bounds(candles: &[Candle]) -> (f64, f64) {
    let mut lo = candles.iter().map(|c| c.l_safe()).fold(f64::INFINITY, f64::min);
    let mut hi = candles.iter().map(|c| c.h_safe()).fold(f64::NEG_INFINITY, f64::max);
    let pad = ((hi - lo) * 0.08).max(hi * 0.005).max(0.01);
    lo -= pad;
    hi += pad;
    (lo, hi)
}

trait CandleExt {
    fn h_safe(&self) -> f64;
    fn l_safe(&self) -> f64;
}

impl CandleExt for Candle {
    fn h_safe(&self) -> f64 {
        self.high.max(self.open).max(self.close)
    }

    fn l_safe(&self) -> f64 {
        self.low.min(self.open).min(self.close)
    }
}

fn paint_minute(
    points: &[MinutePoint],
    prev_close: f64,
    current_price: f64,
    layout: ChartPaintLayout,
    palette: Palette,
    window: &mut Window,
) {
    if points.is_empty() {
        return;
    }
    let (lo, hi) = minute_bounds(points, prev_close);
    let y_scale = ScaleLinear::new([lo, hi], [layout.pad_t + layout.main_h, layout.pad_t]);
    let n = points.len();

    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            layout.ox + layout.pad_l + layout.plot_w * 0.5
        } else {
            layout.ox + layout.pad_l + (i as f32 / (n - 1) as f32) * layout.plot_w
        }
    };
    let y_of = |v: f64| -> f32 {
        layout.oy + y_scale.tick(&v).unwrap_or(layout.pad_t + layout.main_h * 0.5)
    };

    // Previous close dashed reference line
    if prev_close > 0.0 {
        let y_prev = y_of(prev_close);
        let mut ref_line = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
        ref_line.move_to(point(px(layout.ox + layout.pad_l), px(y_prev)));
        ref_line.line_to(point(px(layout.ox + layout.pad_l + layout.plot_w), px(y_prev)));
        if let Ok(path) = ref_line.build() {
            window.paint_path(path, palette.prev_line);
        }
    }

    let last_price = points.last().map(|p| p.price).unwrap_or(current_price);
    let is_up = last_price >= prev_close;
    let line_col = if is_up { palette.up } else { palette.down };

    // Translucent area under minute line
    if n >= 2 {
        let mut area = PathBuilder::fill();
        let bottom_y = layout.oy + layout.pad_t + layout.main_h;
        area.move_to(point(px(x_of(0)), px(y_of(points[0].price))));
        for (i, pt) in points.iter().enumerate().skip(1) {
            area.line_to(point(px(x_of(i)), px(y_of(pt.price))));
        }
        area.line_to(point(px(x_of(n - 1)), px(bottom_y)));
        area.line_to(point(px(x_of(0)), px(bottom_y)));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, with_alpha(line_col, 0.18));
        }

        // Price line
        let mut line = PathBuilder::stroke(px(1.5));
        line.move_to(point(px(x_of(0)), px(y_of(points[0].price))));
        for (i, pt) in points.iter().enumerate().skip(1) {
            line.line_to(point(px(x_of(i)), px(y_of(pt.price))));
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, line_col);
        }

        if layout.show_ma {
            // Average (VWAP) yellow line when available
            let mut avg_path = PathBuilder::stroke(px(1.0));
            let mut started = false;
            for (i, pt) in points.iter().enumerate() {
                if let Some(avg) = pt.avg_price {
                    let p = point(px(x_of(i)), px(y_of(avg)));
                    if !started {
                        avg_path.move_to(p);
                        started = true;
                    } else {
                        avg_path.line_to(p);
                    }
                }
            }
            if started && let Ok(path) = avg_path.build() {
                window.paint_path(path, with_alpha(palette.ma5, 0.8));
            }
        }
    }

    // Latest point dot
    if let Some(last) = points.last() {
        let lx = x_of(n - 1);
        let ly = y_of(last.price);
        window.paint_quad(fill(
            Bounds::new(point(px(lx - 2.2), px(ly - 2.2)), size(px(4.4), px(4.4))),
            line_col,
        ));
    }

    if !layout.show_vol || layout.vol_h <= 0.0 {
        return;
    }

    // Volume bars
    let max_vol = points
        .iter()
        .map(|p| p.volume)
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let bw = (layout.plot_w / n.max(1) as f32 - 0.5).max(1.0);

    for (i, pt) in points.iter().enumerate() {
        let ratio = (pt.volume / max_vol).clamp(0.08, 1.0) as f32;
        let vh = ratio * layout.vol_h;
        let up_bar = if i == 0 {
            pt.price >= prev_close
        } else {
            pt.price >= points[i - 1].price
        };
        let col = if up_bar {
            with_alpha(palette.up, 0.52)
        } else {
            with_alpha(palette.down, 0.52)
        };
        let x = x_of(i) - bw * 0.5;
        let y = layout.oy + layout.vol_top + layout.vol_h - vh;
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(y)), size(px(bw), px(vh))),
            col,
        ));
    }
}

fn paint_candles(
    candles: &[Candle],
    layout: ChartPaintLayout,
    palette: Palette,
    window: &mut Window,
) {
    if candles.is_empty() {
        return;
    }
    let (lo, hi) = candle_bounds(candles);
    let y_scale = ScaleLinear::new([lo, hi], [layout.pad_t + layout.main_h, layout.pad_t]);
    let n = candles.len();
    let gap = layout.plot_w / n as f32;
    let bw = (gap * 0.64).clamp(1.5, 11.0);

    let cx_of = |i: usize| -> f32 { layout.ox + layout.pad_l + gap * (i as f32 + 0.5) };
    let cy_of = |v: f64| -> f32 {
        layout.oy + y_scale.tick(&v).unwrap_or(layout.pad_t + layout.main_h * 0.5)
    };

    if layout.show_ma {
        // Moving averages: MA5, MA10, MA20
        let mas = [
            (5_usize, palette.ma5),
            (10_usize, palette.ma10),
            (20_usize, palette.ma20),
        ];
        for (period, color) in mas {
            if n < period {
                continue;
            }
            let mut ma_path = PathBuilder::stroke(px(1.1));
            let mut started = false;
            for i in (period - 1)..n {
                let sum: f64 = candles[(i + 1 - period)..=i].iter().map(|c| c.close).sum();
                let avg = sum / period as f64;
                let p = point(px(cx_of(i)), px(cy_of(avg)));
                if !started {
                    ma_path.move_to(p);
                    started = true;
                } else {
                    ma_path.line_to(p);
                }
            }
            if started && let Ok(path) = ma_path.build() {
                window.paint_path(path, color);
            }
        }
    }

    let max_vol = candles
        .iter()
        .map(|c| c.volume)
        .fold(0.0_f64, f64::max)
        .max(1.0);

    for (i, c) in candles.iter().enumerate() {
        let is_up = c.close >= c.open;
        let col = if is_up { palette.up } else { palette.down };
        let x = cx_of(i);
        let y_o = cy_of(c.open);
        let y_c = cy_of(c.close);
        let y_h = cy_of(c.h_safe());
        let y_l = cy_of(c.l_safe());

        // High-low wick
        let wick_h = (y_l - y_h).abs().max(1.0);
        let wick_top = y_h.min(y_l);
        window.paint_quad(fill(
            Bounds::new(point(px(x - 0.5), px(wick_top)), size(px(1.0), px(wick_h))),
            col,
        ));

        let body_top = y_o.min(y_c);
        let body_h = (y_c - y_o).abs().max(1.5);
        let rect = Bounds::new(point(px(x - bw * 0.5), px(body_top)), size(px(bw), px(body_h)));
        if is_up && !layout.filled_up_candles {
            window.paint_quad(fill(rect, palette.panel_bg));
            window.paint_quad(outline(rect, col, BorderStyle::Solid));
        } else {
            window.paint_quad(fill(rect, col));
        }

        if layout.show_vol && layout.vol_h > 0.0 {
            let v_ratio = (c.volume / max_vol).clamp(0.08, 1.0) as f32;
            let vh = v_ratio * layout.vol_h;
            window.paint_quad(fill(
                Bounds::new(
                    point(px(x - bw * 0.5), px(layout.oy + layout.vol_top + layout.vol_h - vh)),
                    size(px(bw), px(vh)),
                ),
                with_alpha(col, 0.50),
            ));
        }
    }
}

fn short_candle_time(raw: &str) -> &str {
    if !raw.is_ascii() {
        return raw;
    }
    if raw.len() >= 16 {
        // "2026-12-08 14:50" -> "12-08 14:50"
        &raw[5..16]
    } else if raw.len() == 10 {
        // "2026-12-08" -> "12-08"
        &raw[5..]
    } else {
        raw
    }
}
