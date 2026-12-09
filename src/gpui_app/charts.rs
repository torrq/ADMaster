use super::theme::{scaled_px, AdPalette};
use admaster::pipeline::TrackSyncResult;
use admaster::ui_model::format_hms_short;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    canvas, div, fill, point, px, quad, size, App, BorderStyle, Bounds, Corners, Edges, Hsla,
    InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _, PathBuilder, Pixels,
    Point, StatefulInteractiveElement as _, Styled, Window,
};
use std::cell::Cell;
use std::rc::Rc;

pub type HoverCallback = Rc<dyn Fn(Option<f32>, &mut Window, &mut App)>;

fn anchor_dot_color(raw_conf: f64, pal: &AdPalette) -> Hsla {
    if raw_conf >= 0.45 {
        pal.success
    } else if raw_conf >= 0.18 {
        pal.warning
    } else {
        pal.error
    }
}

pub fn render_filmstrip_map(
    ad: &TrackSyncResult,
    target_duration: f64,
    hover_frac: Option<f32>,
    bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
    on_hover: HoverCallback,
    pal: &AdPalette,
    scale: f32,
) -> impl IntoElement {
    let dur = target_duration.max(1.0);
    let cuts = ad.warp_cuts.clone();
    let gaps = ad.filled_gaps.clone();
    let pal = *pal;
    let bounds_store = bounds_cell.clone();

    let map_canvas = canvas(
        move |bounds, _, _| {
            bounds_store.set(Some(bounds));
            bounds
        },
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let x0: f32 = bounds.origin.x.into();
            let y0: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w <= 2.0 || h <= 2.0 {
                return;
            }

            window.paint_quad(quad(
                bounds,
                Corners::all(px(5.0)),
                pal.well,
                Edges::all(px(1.0)),
                pal.border,
                BorderStyle::Solid,
            ));

            let matched_bounds = Bounds {
                origin: point(px(x0 + 1.0), px(y0 + 1.0)),
                size: size(px((w - 2.0).max(1.0)), px((h - 2.0).max(1.0))),
            };
            window.paint_quad(fill(matched_bounds, pal.success.opacity(0.65)).corner_radii(px(4.0)));

            for g in &gaps {
                let gx0 = x0 + 1.0 + ((g.start_sec / dur) as f32).clamp(0.0, 1.0) * (w - 2.0);
                let gx1 = x0 + 1.0 + ((g.end_sec / dur) as f32).clamp(0.0, 1.0) * (w - 2.0);
                let gw = (gx1 - gx0).max(3.0).min(x0 + w - 1.0 - gx0);
                let is_edge = g.start_sec <= 5.0 || (dur > 30.0 && g.end_sec >= dur - 15.0);
                let c = if is_edge { pal.text_muted } else { pal.warning };
                if gw > 0.0 {
                    window.paint_quad(fill(
                        Bounds {
                            origin: point(px(gx0), px(y0 + 1.0)),
                            size: size(px(gw), px((h - 2.0).max(1.0))),
                        },
                        c,
                    ));
                }
            }

            for cut in cuts.iter().skip(1) {
                let cx = x0 + 1.0 + ((cut.vid_start / dur) as f32).clamp(0.0, 1.0) * (w - 2.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px((cx - 1.0).max(x0 + 1.0)), px(y0)),
                        size: size(px(2.5), px(h)),
                    },
                    pal.accent_hover,
                ));
            }

            if let Some(f) = hover_frac {
                let hx = x0 + 1.0 + f.clamp(0.0, 1.0) * (w - 2.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(hx), px(y0)),
                        size: size(px(1.5), px(h)),
                    },
                    pal.text_primary,
                ));
            }
        },
    )
    .w_full()
    .h(scaled_px(24.0, scale));

    let on_move_cb = on_hover.clone();
    let on_leave_cb = on_hover;
    let bounds_move = bounds_cell;

    let hover_bar = div()
        .id("filmstrip-hover-wrap")
        .w_full()
        .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
            if let Some(b) = bounds_move.get() {
                let x0: f32 = b.origin.x.into();
                let w: f32 = b.size.width.into();
                let mx: f32 = ev.position.x.into();
                if w > 2.0 {
                    let frac = ((mx - (x0 + 1.0)) / (w - 2.0)).clamp(0.0, 1.0);
                    on_move_cb(Some(frac), window, cx);
                }
            }
        })
        .on_hover(move |hovered: &bool, window, cx| {
            if !*hovered {
                on_leave_cb(None, window, cx);
            }
        })
        .child(map_canvas);

    div()
        .flex()
        .flex_col()
        .gap(scaled_px(6.0, scale))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_primary)
                        .child("Movie Structure Map"),
                )
                .child(
                    div()
                        .text_size(scaled_px(11.5, scale))
                        .text_color(pal.text_muted)
                        .child(format!("00:00:00 -> {}", format_hms_short(dur))),
                ),
        )
        .child(hover_bar)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(scaled_px(14.0, scale))
                .text_size(scaled_px(11.0, scale))
                .text_color(pal.text_muted)
                .child(legend_swatch("Matched AD", pal.success, scale))
                .child(legend_swatch("Timing Shift / Cut", pal.accent_hover, scale))
                .child(legend_swatch("Filled Scene Gap", pal.warning, scale))
                .child(legend_swatch("Intro / Outro Fill", pal.text_muted, scale)),
        )
}

pub fn render_offset_curve_card(
    ad: &TrackSyncResult,
    target_duration: f64,
    hover_frac: Option<f32>,
    bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>>,
    on_hover: HoverCallback,
    pal: &AdPalette,
    scale: f32,
) -> impl IntoElement {
    let dur = target_duration.max(1.0);
    let anchors = ad.anchor_measurements.clone();
    let warp_pts = ad.warp_points.clone();
    let cuts = ad.warp_cuts.clone();
    let gaps = ad.filled_gaps.clone();
    let base_offset = ad.offset;

    let mut min_y = base_offset;
    let mut max_y = base_offset;
    for a in &anchors {
        min_y = min_y.min(a.offset_sec - 0.5);
        max_y = max_y.max(a.offset_sec + 0.5);
    }
    for wp in &warp_pts {
        let off = wp.source_time - wp.target_time;
        min_y = min_y.min(off);
        max_y = max_y.max(off);
    }
    let span = (max_y - min_y).max(0.5);
    let y_lo = min_y - span * 0.12;
    let y_hi = max_y + span * 0.12;
    let pal = *pal;

    let hover_readout = compute_hover_readout(ad, dur, hover_frac, &pal);
    let bounds_store = bounds_cell.clone();

    let chart_canvas = canvas(
        move |bounds, _, _| {
            bounds_store.set(Some(bounds));
            bounds
        },
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let x0: f32 = bounds.origin.x.into();
            let y0: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w <= 10.0 || h <= 10.0 {
                return;
            }

            window.paint_quad(quad(
                bounds,
                Corners::all(px(6.0)),
                pal.well,
                Edges::all(px(1.0)),
                pal.border,
                BorderStyle::Solid,
            ));

            let pad_x = 8.0f32;
            let pad_y = 10.0f32;
            let plot_w = (w - pad_x * 2.0).max(1.0);
            let plot_h = (h - pad_y * 2.0).max(1.0);
            let to_pt = |t_sec: f64, off_sec: f64| -> Point<Pixels> {
                let fx = ((t_sec / dur) as f32).clamp(0.0, 1.0);
                let fy = (((off_sec - y_lo) / (y_hi - y_lo)) as f32).clamp(0.0, 1.0);
                point(px(x0 + pad_x + fx * plot_w), px(y0 + pad_y + (1.0 - fy) * plot_h))
            };

            for frac in [0.25f32, 0.5, 0.75] {
                let gy = y0 + pad_y + frac * plot_h;
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(x0 + pad_x), px(gy)),
                        size: size(px(plot_w), px(1.0)),
                    },
                    pal.border.opacity(0.45),
                ));
            }

            if y_lo <= 0.0 && y_hi >= 0.0 {
                let zero_pt = to_pt(0.0, 0.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(x0 + pad_x), zero_pt.y),
                        size: size(px(plot_w), px(1.2)),
                    },
                    pal.text_muted.opacity(0.55),
                ));
            }

            for g in &gaps {
                let gx0 = x0 + pad_x + ((g.start_sec / dur) as f32).clamp(0.0, 1.0) * plot_w;
                let gx1 = x0 + pad_x + ((g.end_sec / dur) as f32).clamp(0.0, 1.0) * plot_w;
                let gw = (gx1 - gx0).max(2.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(gx0), px(y0 + pad_y)),
                        size: size(px(gw), px(plot_h)),
                    },
                    pal.warning.opacity(0.18),
                ));
            }

            for cut in cuts.iter().skip(1) {
                let fx = ((cut.vid_start / dur) as f32).clamp(0.0, 1.0);
                let cx = x0 + pad_x + fx * plot_w;
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(cx), px(y0 + pad_y)),
                        size: size(px(1.5), px(plot_h)),
                    },
                    pal.warning.opacity(0.60),
                ));
            }

            let mut pb = PathBuilder::stroke(px(2.2));
            if warp_pts.len() >= 2 {
                let step = (warp_pts.len() / 600).max(1);
                let mut first = true;
                for (i, wp) in warp_pts.iter().enumerate() {
                    if i % step != 0 && i + 1 != warp_pts.len() {
                        continue;
                    }
                    let pt = to_pt(wp.target_time, wp.source_time - wp.target_time);
                    if first {
                        pb.move_to(pt);
                        first = false;
                    } else {
                        pb.line_to(pt);
                    }
                }
            } else {
                pb.move_to(to_pt(0.0, base_offset));
                pb.line_to(to_pt(dur, base_offset));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, pal.accent);
            }

            for a in &anchors {
                let pt = to_pt(a.anchor_sec, a.offset_sec);
                let r = if a.confidence >= 0.45 { 3.5 } else { 2.8 };
                let c = anchor_dot_color(a.confidence, &pal);
                window.paint_quad(
                    fill(
                        Bounds {
                            origin: point(px(f32::from(pt.x) - r), px(f32::from(pt.y) - r)),
                            size: size(px(r * 2.0), px(r * 2.0)),
                        },
                        c,
                    )
                    .corner_radii(px(r)),
                );
            }

            if let Some(f) = hover_frac {
                let hx = x0 + pad_x + f.clamp(0.0, 1.0) * plot_w;
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(hx), px(y0 + pad_y)),
                        size: size(px(1.2), px(plot_h)),
                    },
                    pal.text_primary.opacity(0.85),
                ));
            }
        },
    )
    .w_full()
    .h(scaled_px(136.0, scale));

    let on_move_cb = on_hover.clone();
    let on_leave_cb = on_hover;
    let bounds_move = bounds_cell;

    let hover_chart = div()
        .id("offset-curve-hover-wrap")
        .w_full()
        .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
            if let Some(b) = bounds_move.get() {
                let x0: f32 = b.origin.x.into();
                let w: f32 = b.size.width.into();
                let mx: f32 = ev.position.x.into();
                let plot_w = (w - 16.0).max(1.0);
                let frac = ((mx - (x0 + 8.0)) / plot_w).clamp(0.0, 1.0);
                on_move_cb(Some(frac), window, cx);
            }
        })
        .on_hover(move |hovered: &bool, window, cx| {
            if !*hovered {
                on_leave_cb(None, window, cx);
            }
        })
        .child(chart_canvas);

    div()
        .flex()
        .flex_col()
        .gap(scaled_px(6.0, scale))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_primary)
                        .child("Alignment Offset Curve & Anchor Checks"),
                )
                .child(
                    div()
                        .text_size(scaled_px(11.0, scale))
                        .text_color(pal.text_muted)
                        .child(format!("Range: {:+.2}s .. {:+.2}s", y_lo, y_hi)),
                ),
        )
        .child(hover_chart)
        .child(
            div()
                .px(scaled_px(8.0, scale))
                .py(scaled_px(4.0, scale))
                .rounded(px(5.0))
                .bg(pal.surface_alt)
                .text_size(scaled_px(11.5, scale))
                .when(hover_readout.1, |d| d.font_weight(gpui_kit::FontWeight::SEMIBOLD))
                .text_color(hover_readout.2)
                .child(hover_readout.0),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(scaled_px(10.0, scale))
                .text_size(scaled_px(11.0, scale))
                .text_color(pal.text_muted)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(12.0, scale))
                        .child(legend_swatch("Alignment Curve", pal.accent, scale))
                        .child(legend_swatch("Strong Check (>=45%)", pal.success, scale))
                        .child(legend_swatch("Fair Check", pal.warning, scale))
                        .child(legend_swatch("Weak / Outlier", pal.error, scale)),
                )
                .child(format!(
                    "Start 00:00:00  |  End {}",
                    format_hms_short(dur)
                )),
        )
}

fn compute_hover_readout(
    ad: &TrackSyncResult,
    dur: f64,
    hover_frac: Option<f32>,
    pal: &AdPalette,
) -> (String, bool, Hsla) {
    let Some(f) = hover_frac else {
        return (
            "Hover chart to inspect timing and match quality at any point in the movie".to_string(),
            false,
            pal.text_muted,
        );
    };
    let hover_t = (f as f64) * dur;
    let ts = format_hms_short(hover_t);

    if let Some(g) = ad
        .filled_gaps
        .iter()
        .find(|g| hover_t >= g.start_sec && hover_t <= g.end_sec)
    {
        let db = if g.gain_start > 1e-6 {
            20.0 * g.gain_start.log10()
        } else {
            -60.0
        };
        return (
            format!(
                "{} -- Filled Gap ({} -> {}, {:.1}s, {:+.1} dB level match)",
                ts,
                format_hms_short(g.start_sec),
                format_hms_short(g.end_sec),
                g.duration_sec,
                db
            ),
            true,
            pal.warning,
        );
    }

    if let Some(wp) = ad.warp_points.iter().min_by(|a, b| {
        (a.target_time - hover_t)
            .abs()
            .partial_cmp(&(b.target_time - hover_t).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        let off = wp.source_time - wp.target_time;
        return (
            format!(
                "{} -- Warp Offset: {:+.3}s  |  Match Confidence: {:.0}%",
                ts,
                off,
                (wp.confidence * 100.0).clamp(0.0, 100.0)
            ),
            true,
            pal.accent_hover,
        );
    }

    if let Some(am) = ad.anchor_measurements.iter().min_by(|a, b| {
        (a.anchor_sec - hover_t)
            .abs()
            .partial_cmp(&(b.anchor_sec - hover_t).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        return (
            format!(
                "{} -- Anchor Offset: {:+.3}s  |  Match Quality: {:.0}%",
                ts,
                am.offset_sec,
                (am.confidence * 100.0).clamp(0.0, 100.0)
            ),
            true,
            anchor_dot_color(am.confidence, pal),
        );
    }

    (
        format!("{} -- Global Offset: {:+.3}s", ts, ad.offset),
        true,
        pal.text_primary,
    )
}

fn legend_swatch(label: &'static str, color: Hsla, scale: f32) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(scaled_px(5.0, scale))
        .child(
            div()
                .size(scaled_px(9.0, scale))
                .rounded(px(2.0))
                .bg(color),
        )
        .child(label)
}
