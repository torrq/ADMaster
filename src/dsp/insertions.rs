// SPDX-License-Identifier: MIT
//
// Copyright (c) 2026 torrq
//
// AD-only insertion (recap) detection adapted from ADSync v1.42:
//   https://github.com/JohnnyTheCoder1/ADSync
//   Copyright (c) 2026 Anilo (MIT License)

//! Confirms AD-only spans (e.g. a "previously on..." recap) that have no corresponding video time.
//!
//! A recap in the AD often correlates strongly with the earlier scene it recaps, so the decoded
//! path jumps back in video time and the overlapping match windows can disqualify a whole real
//! scene. Instead of trusting that path, both placements (before and after the insert) are
//! re-correlated against independent short windows, the switch between them is located with
//! normalized 10 ms blocks, and the span is returned as `[ad_start, ad_end]` pinned to one video
//! instant.

use crate::dsp::correlation::{normalized_sliding_correlation, parabolic_peak_refine};
use crate::dsp::warp::WarpPoint;
use serde::{Deserialize, Serialize};

/// Points at or below this confidence are decoder pass-throughs, not measurements.
const SYNTH_CONF: f64 = 0.12;

/// An AD-only span: `[ad_start, ad_end]` plays nothing in the video, which stays at `video_time`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Insertion {
    pub ad_start: f64,
    pub ad_end: f64,
    pub video_time: f64,
    pub score: f64,
}

/// Finds waveform-confirmed AD insertions in the raw decoded path (before vetting).
pub fn locate_insertions(
    path: &[WarpPoint],
    y_vid: &[f32],
    y_ad: &[f32],
    sr: u32,
    threshold: f64,
) -> Vec<Insertion> {
    let measured: Vec<WarpPoint> = path
        .iter()
        .copied()
        .filter(|p| p.confidence > SYNTH_CONF)
        .collect();
    let mut found: Vec<Insertion> = Vec::new();
    if measured.len() < 2 || sr == 0 {
        return found;
    }
    for i in 0..measured.len() - 1 {
        let left = measured[i];
        if let Some(last) = found.last() {
            if left.source_time < last.ad_end {
                continue;
            }
        }
        let before = left.target_time - left.source_time;
        let next = measured[i + 1];
        if before - (next.target_time - next.source_time) <= threshold {
            continue;
        }
        // The recap matched the scene it was recapping: skip the points that jumped back in
        // video time to find the first point that resumes near where the video left off.
        let mut j = i + 1;
        while j < measured.len() && measured[j].target_time < left.target_time - 8.0 {
            j += 1;
        }
        if j == measured.len() {
            continue;
        }
        let right = measured[j];
        let after = right.target_time - right.source_time;
        if before - after <= threshold || right.target_time - left.target_time > 20.0 {
            continue;
        }
        if let Some(m) = insertion_boundary(y_vid, y_ad, sr, left, right, before, after) {
            let fresh = match found.last() {
                Some(last) => m.ad_start > last.ad_end,
                None => true,
            };
            if m.ad_end - m.ad_start > threshold && fresh {
                found.push(m);
            }
        }
    }
    found
}

/// Independent Pearson-style lag: the central video template is searched inside the AD window.
/// Returns `(shift_delta_samples, score)` only for a strong, unambiguous interior peak.
fn strong_lag(video: &[f32], ad: &[f32], sr: u32, guard: usize) -> Option<(i64, f64)> {
    if video.len() <= 2 * guard || ad.len() < video.len() {
        return None;
    }
    let template = &video[guard..video.len() - guard];
    if template.len() < (sr as usize / 2).max(2) {
        return None;
    }
    let demean = |s: &[f32]| -> Vec<f32> {
        let mean = s.iter().map(|&v| v as f64).sum::<f64>() / s.len() as f64;
        s.iter().map(|&v| (v as f64 - mean) as f32).collect()
    };
    let scores = normalized_sliding_correlation(&demean(ad), &demean(template))?;
    let scores: Vec<f64> = scores
        .into_iter()
        .map(|s| {
            if s.is_finite() && s.abs() <= 1.0 + 1e-6 {
                s
            } else {
                f64::NEG_INFINITY
            }
        })
        .collect();
    let (peak, &best) = scores
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_finite())
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))?;
    let score = best.min(1.0);
    // Look for a rival peak only OUTSIDE the main peak's own skirt (+/-150 ms): a rival has to be a
    // clearly different alignment, not the same peak's shoulder.
    let exclude = (0.15 * sr as f64).round() as usize;
    let competing = scores
        .iter()
        .enumerate()
        .filter(|(i, s)| s.is_finite() && (*i + exclude < peak || *i > peak + exclude))
        .map(|(_, &s)| s)
        .fold(0.0_f64, f64::max);
    let ratio = score / competing.max(1e-12);
    let interior = peak > 0 && peak + 1 < scores.len();
    // Gate: strong (>= 0.5), unambiguous (at least 8% above any rival) and not pinned to the edge of
    // the search window (an edge peak means the true lag lies outside what was searched).
    if !(score >= 0.5 && ratio >= 1.08 && interior) {
        return None;
    }
    let finite_neighbours = scores[peak - 1].is_finite() && scores[peak + 1].is_finite();
    let peak_f = if finite_neighbours {
        parabolic_peak_refine(&scores, peak).0
    } else {
        peak as f64
    };
    Some((((guard as f64) - peak_f).round() as i64, score))
}

fn insertion_boundary(
    video: &[f32],
    ad: &[f32],
    sr: u32,
    left: WarpPoint,
    right: WarpPoint,
    before: f64,
    after: f64,
) -> Option<Insertion> {
    // Plan: (1) take the video span around the suspected join, (2) fetch the AD audio for that span
    // under BOTH offsets (before / after the insert), each re-aligned independently against short
    // video windows so a bad path estimate cannot mislead us, (3) find the instant where the video
    // stops matching the "before" AD and starts matching the "after" AD, (4) refine it to a sample.
    let sr_f = sr as f64;
    let two_s = (2.0 * sr_f).round() as i64;
    let guard = (0.1 * sr_f).round() as i64;
    let lo = ((left.target_time.min(right.target_time) - 2.0) * sr_f).round() as i64;
    let hi = ((left.target_time.max(right.target_time) + 2.0) * sr_f).round() as i64;
    if lo < two_s + guard || hi + two_s + guard > video.len() as i64 {
        return None;
    }

    let mut aligned: Vec<Vec<f64>> = vec![video[lo as usize..hi as usize]
        .iter()
        .map(|&v| v as f64)
        .collect()];
    let mut shifts: Vec<i64> = Vec::with_capacity(2);
    for (offset, start) in [(before, lo - two_s), (after, hi)] {
        let mut shift = (offset * sr_f).round() as i64;
        let (a, b) = (start - guard, start + two_s + guard);
        if a - shift < 0 || b - shift > ad.len() as i64 || a < 0 || b > video.len() as i64 {
            return None;
        }
        let (delta, _score) = strong_lag(
            &video[a as usize..b as usize],
            &ad[(a - shift) as usize..(b - shift) as usize],
            sr,
            guard as usize,
        )?;
        shift += delta;
        if lo - shift < 0 || hi - shift > ad.len() as i64 {
            return None;
        }
        aligned.push(
            ad[(lo - shift) as usize..(hi - shift) as usize]
                .iter()
                .map(|&v| v as f64)
                .collect(),
        );
        shifts.push(shift);
    }

    // Find the switch between the two placements using normalized 10 ms blocks.
    let block = ((sr_f * 0.01).round() as usize).max(1);
    let n_blocks = (hi - lo) as usize / block;
    // The evidence test below needs 50 blocks (0.5 s) on each side of the switch.
    if n_blocks < 101 {
        return None;
    }
    let normalized = |row: &[f64], k: usize| -> Vec<f64> {
        let frame = &row[k * block..(k + 1) * block];
        let mean = frame.iter().sum::<f64>() / block as f64;
        let centered: Vec<f64> = frame.iter().map(|v| v - mean).collect();
        let norm = centered.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
        centered.into_iter().map(|v| v / norm).collect()
    };
    let (mut a_corr, mut b_corr) = (Vec::with_capacity(n_blocks), Vec::with_capacity(n_blocks));
    for k in 0..n_blocks {
        let f0 = normalized(&aligned[0], k);
        let f1 = normalized(&aligned[1], k);
        let f2 = normalized(&aligned[2], k);
        a_corr.push(f0.iter().zip(&f1).map(|(x, y)| x * y).sum::<f64>());
        b_corr.push(f0.iter().zip(&f2).map(|(x, y)| x * y).sum::<f64>());
    }
    let mut running = 0.0_f64;
    let (mut split, mut best) = (0usize, f64::NEG_INFINITY);
    for k in 0..n_blocks {
        running += a_corr[k] - b_corr[k];
        if running > best {
            best = running;
            split = k;
        }
    }
    let split = split + 1;
    // A switch too close to either end of the window has no room for the 0.5 s evidence check.
    if split < 50 || split + 50 > n_blocks {
        return None;
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (pre, post) = (split - 50..split, split..split + 50);
    // Confirmed only if the video matches the "before" AD before the switch AND the "after" AD
    // after it (score = the weaker of the two), and each side clearly prefers its own AD by 0.3.
    let score = mean(&a_corr[pre.clone()]).min(mean(&b_corr[post.clone()]));
    if score < 0.5 || mean(&b_corr[pre]).max(mean(&a_corr[post])) > score - 0.3 {
        return None;
    }

    let mut cut = lo + (split * block) as i64;
    if score > 0.8 {
        // A partial block of recap audio can click at the join. Compare the two fits sample by sample.
        let center = split * block;
        let x = &aligned[0][center - block..center + block];
        let mut errors: Vec<Vec<f64>> = Vec::with_capacity(2);
        for (idx, side) in [(1usize, 0..block), (2usize, block..2 * block)] {
            let sig = &aligned[idx][center - block..center + block];
            let num: f64 = side.clone().map(|i| x[i] * sig[i]).sum();
            let den: f64 = side.map(|i| sig[i] * sig[i]).sum::<f64>().max(1e-12);
            let gain = num / den;
            errors.push(
                (0..2 * block)
                    .map(|i| (x[i] - gain * sig[i]).powi(2))
                    .collect(),
            );
        }
        let (mut run, mut best_run, mut best_idx) = (0.0_f64, 0.0_f64, 0usize);
        for i in 0..2 * block {
            run += errors[0][i] - errors[1][i];
            if run < best_run {
                best_run = run;
                best_idx = i + 1;
            }
        }
        cut += best_idx as i64 - block as i64;
    }
    Some(Insertion {
        ad_start: (cut - shifts[0]) as f64 / sr_f,
        ad_end: (cut - shifts[1]) as f64 / sr_f,
        video_time: cut as f64 / sr_f,
        score,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::warp::fit_and_refine_warp;

    const SR: u32 = 8000;

    fn noise(len: usize, seed: u64) -> Vec<f32> {
        let mut x = seed | 1;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                ((x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * 0.3
            })
            .collect()
    }

    /// Video: 120 s. AD: V[0..60] + recap copy of V[20..30] + V[60..120] (AD-only 10 s at 60 s).
    fn recap_scene() -> (Vec<f32>, Vec<f32>, Vec<WarpPoint>) {
        let s = SR as usize;
        let video = noise(120 * s, 7);
        let mut ad = video[..60 * s].to_vec();
        ad.extend_from_slice(&video[20 * s..30 * s]);
        ad.extend_from_slice(&video[60 * s..]);
        let pt = |a: f64, v: f64| WarpPoint {
            source_time: a,
            target_time: v,
            confidence: 0.5,
            is_anchor: false,
        };
        let mut path = Vec::new();
        for t in 1..60 {
            path.push(pt(t as f64, t as f64));
        }
        for t in 61..70 {
            path.push(pt(t as f64, t as f64 - 40.0)); // recap latched onto the earlier scene
        }
        for t in 71..130 {
            path.push(pt(t as f64, t as f64 - 10.0));
        }
        (video, ad, path)
    }

    #[test]
    fn recap_is_located_to_within_a_few_milliseconds() {
        let (video, ad, path) = recap_scene();
        let found = locate_insertions(&path, &video, &ad, SR, 2.0);
        assert_eq!(found.len(), 1, "{found:?}");
        let e = found[0];
        assert!((e.ad_start - 60.0).abs() < 0.02, "{e:?}");
        assert!((e.ad_end - 70.0).abs() < 0.02, "{e:?}");
        assert!((e.video_time - 60.0).abs() < 0.02, "{e:?}");
    }

    #[test]
    fn constant_offset_path_has_no_insertions() {
        let s = SR as usize;
        let video = noise(120 * s, 9);
        let path: Vec<WarpPoint> = (1..119)
            .map(|t| WarpPoint {
                source_time: t as f64,
                target_time: t as f64 + 1.5,
                confidence: 0.5,
                is_anchor: false,
            })
            .collect();
        let mut ad = vec![0.0_f32; (1.5 * SR as f64) as usize];
        ad.extend_from_slice(&video);
        assert!(locate_insertions(&path, &ad, &video, SR, 2.0).is_empty());
    }

    #[test]
    fn fit_drops_the_recap_and_never_overlaps_the_next_scene() {
        let (video, ad, path) = recap_scene();
        let plan = fit_and_refine_warp(path, 130.0, 120.0, &video, &ad, SR, 0.8, 0.6);
        assert_eq!(plan.insertions.len(), 1);
        // The recap reads as an ordinary "AD shifts here" cut at video 60 s, with no render gap.
        assert_eq!(plan.cuts.len(), 2, "{:?}", plan.cuts);
        assert!(
            (plan.cuts[1].vid_start - 60.0).abs() < 0.05,
            "{:?}",
            plan.cuts
        );
        assert!((plan.cuts[1].jump + 10.0).abs() < 0.05, "{:?}", plan.cuts);
        assert!(plan.explicit_gaps.is_empty(), "{:?}", plan.explicit_gaps);
        assert_eq!(plan.splines.len(), 2, "{:?}", plan.segment_ranges);
        let (r0, r1) = (plan.segment_ranges[0], plan.segment_ranges[1]);
        assert!(
            (r0.1 - 60.0).abs() < 0.05 && (r1.0 - 70.0).abs() < 0.05,
            "{r0:?} {r1:?}"
        );
        let end_left = plan.splines[0].eval(r0.1);
        let start_right = plan.splines[1].eval(r1.0);
        assert!((end_left - 60.0).abs() < 0.05 && (start_right - 60.0).abs() < 0.05);
        assert!(
            start_right >= end_left - 1e-6,
            "video time must not run backwards"
        );
    }

    /// Path offsets that are wrong by tens of milliseconds must be corrected by the lag search
    /// (this exercises the sign of the shift correction, which a perfect path never does).
    #[test]
    fn rough_path_offsets_are_corrected_in_both_directions() {
        for (err_before, err_after) in [(0.04, -0.06), (-0.07, 0.05), (0.06, 0.06), (-0.05, -0.05)]
        {
            let (video, ad, mut path) = recap_scene();
            for p in path.iter_mut() {
                if p.source_time < 60.0 {
                    p.target_time += err_before;
                } else if p.source_time > 70.0 {
                    p.target_time += err_after;
                }
            }
            let found = locate_insertions(&path, &video, &ad, SR, 2.0);
            assert_eq!(found.len(), 1, "errs {err_before}/{err_after}: {found:?}");
            let e = found[0];
            assert!(
                (e.ad_start - 60.0).abs() < 0.02,
                "errs {err_before}/{err_after}: {e:?}"
            );
            assert!(
                (e.ad_end - 70.0).abs() < 0.02,
                "errs {err_before}/{err_after}: {e:?}"
            );
            assert!(
                (e.video_time - 60.0).abs() < 0.02,
                "errs {err_before}/{err_after}: {e:?}"
            );
        }
    }

    /// A recap near the start has no room for independent evidence on its left side: ignore it
    /// (the old behaviour) rather than guess. A recap with room is covered by the other tests.
    #[test]
    fn insertion_without_room_for_evidence_is_ignored() {
        let s = SR as usize;
        let video = noise(30 * s, 3);
        let mut ad = video[..3 * s].to_vec();
        ad.extend_from_slice(&video[10 * s..14 * s]);
        ad.extend_from_slice(&video[3 * s..]);
        let pt = |a: f64, v: f64| WarpPoint {
            source_time: a,
            target_time: v,
            confidence: 0.5,
            is_anchor: false,
        };
        let mut path = vec![pt(1.0, 1.0), pt(2.9, 2.9)];
        path.extend((8..31).map(|t| pt(t as f64, t as f64 - 4.0)));
        assert!(locate_insertions(&path, &video, &ad, SR, 2.0).is_empty());
    }

    /// A short recap in the middle of a file is found with the same precision as a long one.
    #[test]
    fn four_second_recap_in_a_short_file_is_found() {
        let s = SR as usize;
        let video = noise(30 * s, 3);
        let mut ad = video[..10 * s].to_vec();
        ad.extend_from_slice(&video[2 * s..6 * s]);
        ad.extend_from_slice(&video[10 * s..]);
        let pt = |a: f64, v: f64| WarpPoint {
            source_time: a,
            target_time: v,
            confidence: 0.5,
            is_anchor: false,
        };
        let mut path = vec![pt(1.0, 1.0), pt(9.0, 9.0), pt(15.0, 11.0), pt(16.0, 12.0)];
        path.extend((20..33).map(|t| pt(t as f64, t as f64 - 4.0)));
        let found = locate_insertions(&path, &video, &ad, SR, 2.0);
        assert_eq!(found.len(), 1, "{found:?}");
        let e = found[0];
        assert!(
            (e.ad_start - 10.0).abs() < 0.02 && (e.ad_end - 14.0).abs() < 0.02,
            "{e:?}"
        );
    }

    /// Pass-through points (confidence <= 0.12) are not evidence.
    #[test]
    fn synthetic_points_never_create_insertions() {
        let (video, ad, mut path) = recap_scene();
        for p in path.iter_mut() {
            p.confidence = 0.05;
        }
        assert!(locate_insertions(&path, &video, &ad, SR, 2.0).is_empty());
    }

    /// Unrelated audio on both sides: a structurally plausible path must not produce an insertion.
    #[test]
    fn unrelated_audio_is_not_confirmed() {
        let (_video, _ad, path) = recap_scene();
        let video = noise(120 * SR as usize, 11);
        let ad = noise(130 * SR as usize, 12);
        assert!(locate_insertions(&path, &video, &ad, SR, 2.0).is_empty());
    }

    /// Garbage in must never panic: random paths over random and degenerate signals.
    #[test]
    fn random_inputs_never_panic() {
        let mut x = 99u64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let s = SR as usize;
        let signals = [
            noise(40 * s, 1),
            vec![0.0_f32; 40 * s],
            noise(3 * s, 2),
            Vec::new(),
        ];
        for round in 0..300 {
            let n = 2 + (rnd() * 30.0) as usize;
            let mut t = rnd() * 5.0;
            let mut path = Vec::new();
            for _ in 0..n {
                t += rnd() * 4.0;
                let off = (rnd() - 0.5) * 30.0;
                path.push(WarpPoint {
                    source_time: t,
                    target_time: (t + off).max(-5.0),
                    confidence: rnd(),
                    is_anchor: false,
                });
            }
            let v = &signals[round % signals.len()];
            let a = &signals[(round / 4) % signals.len()];
            let _ = locate_insertions(&path, v, a, SR, 2.0);
        }
    }
}
