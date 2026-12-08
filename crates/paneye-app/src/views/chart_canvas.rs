use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyElement, BorderStyle, Bounds, IntoElement, PathBuilder, Pixels, Point, SharedString,
    Styled, Window, base::plot::scale::{Scale, ScaleLinear}, canvas, div, fill, outline, point,
    prelude::*, px, size,
};
use paneye_core::{Candle, ChartData, Market, MinutePoint, fmt_price};

use crate::theme::{Palette, with_alpha};

pub const CHART_HEIGHT: f32 = 136.0;
const PAD_L: f32 = 4.0;
const PAD_R: f32 = 48.0;
const PAD_T: f32 = 8.0;
const PAD_B: f32 = 8.0;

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
            for (i, val) in pts.iter().enumerate() {
                let x = ox + (i as f32 / denom) * w;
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

pub struct ChartSummary {
    pub hi_label: String,
    pub lo_label: String,
    pub tooltip: Option<(f32, String)>,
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
            let tooltip = compute_hover_rel_x(bounds, hover_pos, plot_w).map(|rel_x| {
                let n = points.len();
                let idx = if n <= 1 {
                    0
                } else {
                    (((rel_x - PAD_L) / plot_w) * (n - 1) as f32)
                        .round()
                        .clamp(0.0, (n - 1) as f32) as usize
                };
                let pt = &points[idx];
                (
                    rel_x,
                    format!("{}  {}", pt.time, fmt_price(pt.price, market)),
                )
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
            let tooltip = compute_hover_rel_x(bounds, hover_pos, plot_w).map(|rel_x| {
                let n = candles.len();
                let step = plot_w / n as f32;
                let idx = (((rel_x - PAD_L) / step) - 0.5)
                    .round()
                    .clamp(0.0, (n - 1) as f32) as usize;
                let c = &candles[idx];
                (
                    rel_x,
                    format!(
                        "{} 开{} 高{} 低{} 收{}",
                        short_candle_time(&c.time),
                        fmt_price(c.open, market),
                        fmt_price(c.high, market),
                        fmt_price(c.low, market),
                        fmt_price(c.close, market),
                    ),
                )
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

            match &data {
                ChartData::Minute { prev_close, points } => {
                    paint_minute(
                        points,
                        *prev_close,
                        current_price,
                        ox,
                        oy,
                        plot_w,
                        main_h,
                        vol_h,
                        vol_top,
                        palette,
                        window,
                    );
                }
                ChartData::Candles(candles) => {
                    paint_candles(
                        candles,
                        ox,
                        oy,
                        plot_w,
                        main_h,
                        vol_h,
                        vol_top,
                        palette,
                        window,
                    );
                }
            }

            if let Some(rel_x) = compute_hover_rel_x(Some(bounds), hover_pos, plot_w) {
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

pub fn render_chart_with_overlays(
    data: ChartData,
    market: Market,
    current_price: f64,
    palette: Palette,
    hover_pos: Option<Point<Pixels>>,
    bounds_sink: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> AnyElement {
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

        if let Some((rel_x, text)) = summary.tooltip {
            let panel_w = bounds_sink
                .get()
                .map(|b| f32::from(b.size.width))
                .unwrap_or(288.0);
            let approx_w = (text.chars().count() as f32 * 6.5 + 14.0).min(panel_w - 8.0);
            let left = (rel_x - approx_w * 0.5).clamp(4.0, (panel_w - approx_w - 4.0).max(4.0));

            container = container.child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left(px(left))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(palette.hint_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_size(px(10.0))
                    .text_color(palette.text)
                    .child(SharedString::from(text)),
            );
        }
    }

    container.into_any_element()
}

fn compute_hover_rel_x(
    bounds: Option<Bounds<Pixels>>,
    hover_pos: Option<Point<Pixels>>,
    plot_w: f32,
) -> Option<f32> {
    let bounds = bounds?;
    let pos = hover_pos?;
    if !bounds.contains(&pos) {
        return None;
    }
    let rel_x: f32 = (pos.x - bounds.origin.x).into();
    if rel_x < PAD_L || rel_x > PAD_L + plot_w {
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

#[allow(clippy::too_many_arguments)]
fn paint_minute(
    points: &[MinutePoint],
    prev_close: f64,
    current_price: f64,
    ox: f32,
    oy: f32,
    plot_w: f32,
    main_h: f32,
    vol_h: f32,
    vol_top: f32,
    palette: Palette,
    window: &mut Window,
) {
    if points.is_empty() {
        return;
    }
    let (lo, hi) = minute_bounds(points, prev_close);
    let y_scale = ScaleLinear::new([lo, hi], [PAD_T + main_h, PAD_T]);
    let n = points.len();

    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            ox + PAD_L + plot_w * 0.5
        } else {
            ox + PAD_L + (i as f32 / (n - 1) as f32) * plot_w
        }
    };
    let y_of = |v: f64| -> f32 { oy + y_scale.tick(&v).unwrap_or(PAD_T + main_h * 0.5) };

    // Previous close dashed reference line
    if prev_close > 0.0 {
        let y_prev = y_of(prev_close);
        let mut ref_line = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
        ref_line.move_to(point(px(ox + PAD_L), px(y_prev)));
        ref_line.line_to(point(px(ox + PAD_L + plot_w), px(y_prev)));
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
        let bottom_y = oy + PAD_T + main_h;
        area.move_to(point(px(x_of(0)), px(y_of(points[0].price))));
        for (i, pt) in points.iter().enumerate().skip(1) {
            area.line_to(point(px(x_of(i)), px(y_of(pt.price))));
        }
        area.line_to(point(px(x_of(n - 1)), px(bottom_y)));
        area.line_to(point(px(x_of(0)), px(bottom_y)));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, with_alpha(line_col, 0.16));
        }

        // Price line
        let mut line = PathBuilder::stroke(px(1.4));
        line.move_to(point(px(x_of(0)), px(y_of(points[0].price))));
        for (i, pt) in points.iter().enumerate().skip(1) {
            line.line_to(point(px(x_of(i)), px(y_of(pt.price))));
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, line_col);
        }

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
        if started {
            if let Ok(path) = avg_path.build() {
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

    // Volume bars
    let max_vol = points
        .iter()
        .map(|p| p.volume)
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let bw = (plot_w / n.max(1) as f32 - 0.5).max(1.0);

    for (i, pt) in points.iter().enumerate() {
        let ratio = (pt.volume / max_vol).clamp(0.08, 1.0) as f32;
        let vh = ratio * vol_h;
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
        let y = oy + vol_top + vol_h - vh;
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(y)), size(px(bw), px(vh))),
            col,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_candles(
    candles: &[Candle],
    ox: f32,
    oy: f32,
    plot_w: f32,
    main_h: f32,
    vol_h: f32,
    vol_top: f32,
    palette: Palette,
    window: &mut Window,
) {
    if candles.is_empty() {
        return;
    }
    let (lo, hi) = candle_bounds(candles);
    let y_scale = ScaleLinear::new([lo, hi], [PAD_T + main_h, PAD_T]);
    let n = candles.len();
    let gap = plot_w / n as f32;
    let bw = (gap * 0.66).clamp(1.5, 9.0);

    let cx_of = |i: usize| -> f32 { ox + PAD_L + gap * (i as f32 + 0.5) };
    let cy_of = |v: f64| -> f32 { oy + y_scale.tick(&v).unwrap_or(PAD_T + main_h * 0.5) };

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
        let mut ma_path = PathBuilder::stroke(px(1.0));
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
        if started {
            if let Ok(path) = ma_path.build() {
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

        // Candle body (hollow red on up, filled green on down)
        let body_top = y_o.min(y_c);
        let body_h = (y_c - y_o).abs().max(1.5);
        let rect = Bounds::new(point(px(x - bw * 0.5), px(body_top)), size(px(bw), px(body_h)));
        if is_up {
            window.paint_quad(fill(rect, palette.panel_bg));
            window.paint_quad(outline(rect, col, BorderStyle::Solid));
        } else {
            window.paint_quad(fill(rect, col));
        }

        // Volume bar
        let v_ratio = (c.volume / max_vol).clamp(0.08, 1.0) as f32;
        let vh = v_ratio * vol_h;
        window.paint_quad(fill(
            Bounds::new(
                point(px(x - bw * 0.5), px(oy + vol_top + vol_h - vh)),
                size(px(bw), px(vh)),
            ),
            with_alpha(col, 0.50),
        ));
    }
}

fn short_candle_time(raw: &str) -> &str {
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
