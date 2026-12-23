use crate::dsp::correlation::{normalized_sliding_correlation, parabolic_peak_refine};
use crate::dsp::filters::{Butter4Lowpass, BAND_EDGES, BAND_WEIGHTS};
use crate::dsp::fingerprint::FingerprintResult;
use crate::dsp::insertions::{locate_insertions, Insertion};
use crate::media::{WavStreamReader, WavStreamWriter};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OffsetCandidate {
    pub offset_sec: f64,
    pub score: f64,
    pub peak_sharpness: f64,
    pub peak_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateWindow {
    pub source_center: f64,
    pub candidates: Vec<OffsetCandidate>,
    pub speech_score: f64,
    pub energy: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WarpPoint {
    pub source_time: f64,
    pub target_time: f64,
    pub confidence: f64,
    pub is_anchor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarpCut {
    pub index: usize,
    pub vid_start: f64,
    pub vid_end: f64,
    pub offset: f64,
    pub jump: f64,
    pub is_initial: bool,
}

/// Monotone Piecewise Cubic Hermite Interpolating Polynomial (Fritsch-Carlson PCHIP).
/// Guarantees strict monotonicity on strictly increasing knots with C1 continuous first derivatives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PchipSpline {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub d: Vec<f64>,
}

impl PchipSpline {
    pub fn new(mut xs: Vec<f64>, mut ys: Vec<f64>) -> Self {
        assert!(!xs.is_empty() && xs.len() == ys.len());
        if xs.len() == 1 {
            let x0 = xs[0];
            let y0 = ys[0];
            xs = vec![x0, x0 + 1.0];
            ys = vec![y0, y0 + 1.0];
        }
        // Ensure strictly increasing x and y
        for i in 1..xs.len() {
            if xs[i] <= xs[i - 1] {
                xs[i] = xs[i - 1] + 1e-7;
            }
            if ys[i] <= ys[i - 1] {
                ys[i] = ys[i - 1] + 1e-7;
            }
        }

        let n = xs.len();
        let mut h = Vec::with_capacity(n - 1);
        let mut delta = Vec::with_capacity(n - 1);
        for i in 0..n - 1 {
            let hi = (xs[i + 1] - xs[i]).max(1e-12);
            let di = (ys[i + 1] - ys[i]) / hi;
            h.push(hi);
            delta.push(di);
        }

        let mut d = vec![0.0_f64; n];
        if n == 2 {
            d[0] = delta[0];
            d[1] = delta[0];
        } else {
            for i in 1..n - 1 {
                if delta[i - 1] * delta[i] > 0.0 {
                    let w1 = 2.0 * h[i] + h[i - 1];
                    let w2 = h[i] + 2.0 * h[i - 1];
                    d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
                } else {
                    d[i] = 0.0;
                }
            }
            // Endpoint slopes (one-sided shape-preserving three-point formula)
            d[0] = Self::edge_slope(h[0], h[1], delta[0], delta[1]);
            d[n - 1] = Self::edge_slope(h[n - 2], h[n - 3], delta[n - 2], delta[n - 3]);
        }

        Self { x: xs, y: ys, d }
    }

    fn edge_slope(h0: f64, h1: f64, del0: f64, del1: f64) -> f64 {
        let mut d = ((2.0 * h0 + h1) * del0 - h0 * del1) / (h0 + h1);
        if d * del0 <= 0.0 {
            d = 0.0;
        } else if del0 * del1 < 0.0 && d.abs() > 3.0 * del0.abs() {
            d = 3.0 * del0;
        }
        d
    }

    #[inline]
    pub fn eval(&self, t: f64) -> f64 {
        let n = self.x.len();
        if t <= self.x[0] {
            return self.y[0] + (t - self.x[0]) * self.d[0];
        }
        if t >= self.x[n - 1] {
            return self.y[n - 1] + (t - self.x[n - 1]) * self.d[n - 1];
        }
        let idx = match self
            .x
            .binary_search_by(|v| v.partial_cmp(&t).unwrap_or(std::cmp::Ordering::Equal))
        {
            Ok(i) => i.min(n - 2),
            Err(i) => i.saturating_sub(1).min(n - 2),
        };
        let h = self.x[idx + 1] - self.x[idx];
        let s = (t - self.x[idx]) / h;
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        h00 * self.y[idx]
            + h10 * h * self.d[idx]
            + h01 * self.y[idx + 1]
            + h11 * h * self.d[idx + 1]
    }

    #[inline]
    pub fn derivative(&self, t: f64) -> f64 {
        let n = self.x.len();
        if t <= self.x[0] {
            return self.d[0];
        }
        if t >= self.x[n - 1] {
            return self.d[n - 1];
        }
        let idx = match self
            .x
            .binary_search_by(|v| v.partial_cmp(&t).unwrap_or(std::cmp::Ordering::Equal))
        {
            Ok(i) => i.min(n - 2),
            Err(i) => i.saturating_sub(1).min(n - 2),
        };
        let h = self.x[idx + 1] - self.x[idx];
        let s = (t - self.x[idx]) / h;
        let s2 = s * s;
        let dh00 = (6.0 * s2 - 6.0 * s) / h;
        let dh10 = 3.0 * s2 - 4.0 * s + 1.0;
        let dh01 = (-6.0 * s2 + 6.0 * s) / h;
        let dh11 = 3.0 * s2 - 2.0 * s;
        dh00 * self.y[idx]
            + dh10 * self.d[idx]
            + dh01 * self.y[idx + 1]
            + dh11 * self.d[idx + 1]
    }

    /// Inverts forward warp (AD -> video) on `seg_range` into an inverse PCHIP (video -> AD).
    pub fn invert(&self, seg_range: (f64, f64)) -> Self {
        let (src_start, src_end) = seg_range;
        let n_pts = (((src_end - src_start) / 0.02) as usize).max(16);
        let step = (src_end - src_start) / ((n_pts - 1) as f64);
        let mut ad_times = Vec::with_capacity(n_pts);
        let mut vid_times = Vec::with_capacity(n_pts);
        for i in 0..n_pts {
            let at = src_start + (i as f64) * step;
            let vt = self.eval(at);
            ad_times.push(at);
            vid_times.push(vt);
        }
        Self::new(vid_times, ad_times)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarpPlan {
    pub splines: Vec<PchipSpline>,
    pub segment_ranges: Vec<(f64, f64)>,
    pub points: Vec<WarpPoint>,
    pub anchor_points: Vec<WarpPoint>,
    pub cuts: Vec<WarpCut>,
    pub explicit_gaps: Vec<(f64, f64, f64)>,
    /// Waveform-confirmed AD-only spans (e.g. recaps) that are dropped from the render.
    #[serde(default)]
    pub insertions: Vec<Insertion>,
    pub confidence: f64,
    pub global_offset: f64,
}

fn downsample_2x(y: &[f32]) -> Vec<f32> {
    let n = y.len() / 2;
    let mut out = Vec::with_capacity(n);
    for pair in y.chunks_exact(2) {
        out.push(0.5 * (pair[0] + pair[1]));
    }
    out
}

/// Builds the candidate lattice at ~4 kHz using 3-band narration-suppressed cross-correlation.
#[allow(clippy::too_many_arguments)]
pub fn build_candidate_lattice<F>(
    y_vid_8k: &[f32],
    y_ad_8k: &[f32],
    sr_in: u32,
    window_sec: f64,
    step_sec: f64,
    search_radius_sec: f64,
    offset_hint: f64,
    fp: Option<&FingerprintResult>,
    max_candidates: usize,
    multiband: bool,
    cancel_flag: &std::sync::atomic::AtomicBool,
    on_progress: F,
) -> Vec<CandidateWindow>
where
    F: Fn(usize, usize) + Sync,
{
    let (vid, ad, ds_sr) = if sr_in >= 8000 {
        (
            downsample_2x(y_vid_8k),
            downsample_2x(y_ad_8k),
            (sr_in / 2) as f64,
        )
    } else {
        (y_vid_8k.to_vec(), y_ad_8k.to_vec(), sr_in as f64)
    };
    let sec_per_sample = 1.0 / ds_sr;

    let mut vid_low = Vec::new();
    let mut vid_mid = Vec::new();
    let mut vid_high = Vec::new();
    let mut ad_low = Vec::new();
    let mut ad_mid = Vec::new();
    let mut ad_high = Vec::new();

    if multiband {
        let split_bands = |sig: &[f32]| -> (Vec<f32>, Vec<f32>, Vec<f32>) {
            let f0 = Butter4Lowpass::new(BAND_EDGES.0, ds_sr);
            let f1 = Butter4Lowpass::new(BAND_EDGES.1, ds_sr);
            let mut l0 = Vec::new();
            let mut l1 = Vec::new();
            f0.filtfilt(sig, &mut l0);
            f1.filtfilt(sig, &mut l1);
            let mid: Vec<f32> = l1.iter().zip(l0.iter()).map(|(&a, &b)| a - b).collect();
            let high: Vec<f32> = sig.iter().zip(l1.iter()).map(|(&a, &b)| a - b).collect();
            (l0, mid, high)
        };
        let ((vl, vm, vh), (al, am, ah)) =
            rayon::join(|| split_bands(&vid), || split_bands(&ad));
        vid_low = vl;
        vid_mid = vm;
        vid_high = vh;
        ad_low = al;
        ad_mid = am;
        ad_high = ah;
    }

    let win_samples = (window_sec / sec_per_sample) as usize;
    let step_samples = ((step_sec / sec_per_sample) as usize).max(1);
    let full_search_samples = (search_radius_sec / sec_per_sample) as usize;
    let tight_search_samples = ((search_radius_sec.min(8.0)) / sec_per_sample) as usize;
    let min_peak_dist = (win_samples / 4).max(1);
    let min_score = 0.28_f64;

    if ad.len() < win_samples {
        return Vec::new();
    }

    // Inclusive of the final legal window position, so the tail of the AD is always analysed.
    let ad_positions: Vec<usize> = (0..=ad.len() - win_samples).step_by(step_samples).collect();
    let total_windows = ad_positions.len();
    let use_fp = fp.filter(|f| f.is_strong());
    let completed = std::sync::atomic::AtomicUsize::new(0);

    let mut lattice: Vec<CandidateWindow> = ad_positions
        .par_iter()
        .map(|&ad_start| {
            let ad_end = ad_start + win_samples;
            let a_full = &ad[ad_start..ad_end];
            let ad_center_sec = ((ad_start as f64) + (win_samples as f64) * 0.5) * sec_per_sample;
            if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                return CandidateWindow {
                    source_center: ad_center_sec,
                    candidates: Vec::new(),
                    speech_score: 0.0,
                    energy: 0.0,
                };
            }

            let result = (|| -> CandidateWindow {
                let mean_a: f64 =
                    a_full.iter().map(|&x| x as f64).sum::<f64>() / (win_samples as f64);
                let mut a_energy_sq = 0.0_f64;
                for &x in a_full {
                    let c = (x as f64) - mean_a;
                    a_energy_sq += c * c;
                }
                let ad_energy = a_energy_sq.sqrt();
                if ad_energy < 1e-8 {
                    return CandidateWindow {
                        source_center: ad_center_sec,
                        candidates: Vec::new(),
                        speech_score: 0.0,
                        energy: 0.0,
                    };
                }

                // Inside the verified interior of a continuous strong fingerprint span
                // (>12s from span edges), offset is already known within +/-0.5s, so a tight
                // +/-8s search captures local drift while keeping FFTs small and cache-hot.
                // Near span edges or outside spans, use the full search radius for cuts/jumps.
                let mut expected_off = offset_hint;
                let mut local_search_samples = full_search_samples;
                if let Some(f) = use_fp {
                    if let Some(off) = f.offset_at(ad_center_sec) {
                        expected_off = off;
                        if f.spans.iter().any(|s| {
                            ad_center_sec >= s.ad_start + 12.0 && ad_center_sec <= s.ad_end - 12.0
                        }) {
                            local_search_samples = tight_search_samples;
                        }
                    }
                }

                let hint_samples = (expected_off / sec_per_sample).round() as isize;
                let nominal_vid = (ad_start as isize) + hint_samples;
                let search_start = (nominal_vid - (local_search_samples as isize)).max(0) as usize;
                let search_end = ((nominal_vid
                    + (local_search_samples as isize)
                    + (win_samples as isize))
                    .max(0) as usize)
                    .min(vid.len());

                if search_end <= search_start || (search_end - search_start) < win_samples {
                    return CandidateWindow {
                        source_center: ad_center_sec,
                        candidates: Vec::new(),
                        speech_score: 0.0,
                        energy: ad_energy,
                    };
                }

                let v_full = &vid[search_start..search_end];
                let mut norm_corr: Option<Vec<f64>> = None;
                let mut speech_score = 0.35_f64;

                if multiband && !vid_low.is_empty() {
                    let vl = &vid_low[search_start..search_end];
                    let vm = &vid_mid[search_start..search_end];
                    let vh = &vid_high[search_start..search_end];
                    let al = &ad_low[ad_start..ad_end];
                    let am = &ad_mid[ad_start..ad_end];
                    let ah = &ad_high[ad_start..ad_end];

                    // Estimate speech ratio from mid-band energy vs full energy
                    let mid_e: f64 = am.iter().map(|&x| (x as f64) * (x as f64)).sum();
                    speech_score = (mid_e / (a_energy_sq + 1e-12)).clamp(0.0, 1.0);

                    let bands = [
                        (vl, al, BAND_WEIGHTS[0]),
                        (vm, am, BAND_WEIGHTS[1]),
                        (vh, ah, BAND_WEIGHTS[2]),
                    ];
                    let mut weight_sum = 0.0_f64;
                    for (vs, asig, w) in bands {
                        if let Some(c) = normalized_sliding_correlation(vs, asig) {
                            match &mut norm_corr {
                                None => norm_corr = Some(c.into_iter().map(|v| v * w).collect()),
                                Some(acc) => {
                                    for (a, v) in acc.iter_mut().zip(c.into_iter()) {
                                        *a += v * w;
                                    }
                                }
                            }
                            weight_sum += w;
                        }
                    }
                    if let Some(ref mut acc) = norm_corr {
                        if weight_sum > 0.0 {
                            for v in acc.iter_mut() {
                                *v /= weight_sum;
                            }
                        }
                    }
                } else {
                    norm_corr = normalized_sliding_correlation(v_full, a_full);
                }

                let Some(corr) = norm_corr else {
                    return CandidateWindow {
                        source_center: ad_center_sec,
                        candidates: Vec::new(),
                        speech_score,
                        energy: ad_energy,
                    };
                };
                if corr.is_empty() {
                    return CandidateWindow {
                        source_center: ad_center_sec,
                        candidates: Vec::new(),
                        speech_score,
                        energy: ad_energy,
                    };
                }

                let mean_corr: f64 =
                    corr.iter().map(|v| v.abs()).sum::<f64>() / (corr.len() as f64);

                // Find local peaks separated by at least min_peak_dist
                let mut raw_peaks: Vec<(usize, f64)> = Vec::new();
                // The first and last legal lags count as peaks when they beat their one neighbour.
                for i in 0..corr.len() {
                    let left = i.checked_sub(1).map_or(f64::NEG_INFINITY, |k| corr[k]);
                    let right = corr.get(i + 1).copied().unwrap_or(f64::NEG_INFINITY);
                    if corr[i] >= min_score && corr[i] >= left && corr[i] >= right {
                        raw_peaks.push((i, corr[i]));
                    }
                }
                if raw_peaks.is_empty() {
                    if let Some((bi, &bv)) = corr
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    {
                        if bv >= min_score {
                            raw_peaks.push((bi, bv));
                        }
                    }
                }
                raw_peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

                let mut chosen: Vec<(usize, f64)> = Vec::with_capacity(max_candidates);
                for (pidx, pscore) in raw_peaks {
                    if chosen
                        .iter()
                        .all(|&(ci, _)| ci.abs_diff(pidx) >= min_peak_dist)
                    {
                        chosen.push((pidx, pscore));
                        if chosen.len() >= max_candidates {
                            break;
                        }
                    }
                }

                if chosen.is_empty() {
                    return CandidateWindow {
                        source_center: ad_center_sec,
                        candidates: Vec::new(),
                        speech_score,
                        energy: ad_energy,
                    };
                }

                let best_peak_score = chosen[0].1;
                let second_best = chosen.get(1).map(|c| c.1).unwrap_or(0.0);
                let mut candidates = Vec::with_capacity(chosen.len());

                for (rank, (pidx, _)) in chosen.into_iter().enumerate() {
                    let (refined_pos, refined_score) = parabolic_peak_refine(&corr, pidx);
                    let vid_match_start = (search_start as f64) + refined_pos;
                    let vid_center_sec =
                        (vid_match_start + (win_samples as f64) * 0.5) * sec_per_sample;
                    let offset_sec = vid_center_sec - ad_center_sec;
                    let sharpness = refined_score / mean_corr.max(1e-10);
                    let ratio = if rank == 0 {
                        (refined_score / second_best.max(1e-10)).min(10.0)
                    } else {
                        refined_score / best_peak_score.max(1e-10)
                    };
                    candidates.push(OffsetCandidate {
                        offset_sec,
                        score: refined_score,
                        peak_sharpness: sharpness,
                        peak_ratio: ratio,
                    });
                }

                CandidateWindow {
                    source_center: ad_center_sec,
                    candidates,
                    speech_score,
                    energy: ad_energy,
                }
            })();

            let done = completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if done % 64 == 0 || done == total_windows {
                on_progress(done, total_windows);
            }
            result
        })
        .collect();

    // Augment starved windows with fingerprint matches if available
    if let Some(fp_res) = use_fp {
        augment_lattice_with_fingerprint(&mut lattice, fp_res);
    }

    lattice
}

fn augment_lattice_with_fingerprint(lattice: &mut [CandidateWindow], fp: &FingerprintResult) {
    if fp.match_t_ad.is_empty() {
        return;
    }
    let half_win = 4.0_f64;
    for w in lattice.iter_mut() {
        let lo = fp
            .match_t_ad
            .partition_point(|&t| (t as f64) < w.source_center - half_win);
        let hi = fp
            .match_t_ad
            .partition_point(|&t| (t as f64) <= w.source_center + half_win);
        if hi - lo >= 6 {
            let mut offs: Vec<f64> = (lo..hi)
                .map(|i| (fp.match_t_vid[i] as f64) - (fp.match_t_ad[i] as f64))
                .collect();
            offs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let med = offs[offs.len() / 2];
            let has_strong = w
                .candidates
                .iter()
                .any(|c| c.score >= 0.55 && (c.offset_sec - med).abs() <= 0.15);
            if !has_strong {
                let score = (0.4 + 0.02 * ((hi - lo) as f64)).min(0.8);
                w.candidates.push(OffsetCandidate {
                    offset_sec: med,
                    score,
                    peak_sharpness: 1.0,
                    peak_ratio: 1.0,
                });
                w.candidates.sort_by(|a, b| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            }
        }
    }
}

/// Second-order Viterbi DP over `(prev, curr)` candidate pairs with jump, curvature, and speech penalties,
/// followed by spur suppression.
pub fn decode_warp_path(
    lattice: &[CandidateWindow],
    offset_hint: f64,
    fp: Option<&FingerprintResult>,
) -> (Vec<WarpPoint>, f64) {
    if lattice.is_empty() {
        return (Vec::new(), 0.0);
    }

    let use_fp = fp.filter(|f| f.is_strong());
    let prepared = prepare_lattice(lattice, offset_hint, use_fp);
    let n = prepared.len();
    let ks: Vec<usize> = prepared.iter().map(|w| w.candidates.len()).collect();
    if ks.iter().all(|&k| k == 0) {
        return (Vec::new(), 0.0);
    }

    let lambda_jump = 2.0_f64;
    let lambda_curve = 5.0_f64;
    let lambda_speech = 0.3_f64;
    let hint_weight = 0.02_f64;
    let hint_clamp = 10.0_f64;

    let hint_at: Vec<Option<f64>> = prepared
        .iter()
        .map(|w| use_fp.and_then(|f| f.offset_at(w.source_center)))
        .collect();

    let reward = |t: usize, cand: &OffsetCandidate| -> f64 {
        let mut r = -cand.score - lambda_speech * prepared[t].speech_score * cand.score;
        if let Some(h) = hint_at[t] {
            r += hint_weight * (cand.offset_sec - h).abs().min(hint_clamp);
        }
        r
    };

    let offsets_by_t: Vec<Vec<f64>> = prepared
        .iter()
        .map(|w| w.candidates.iter().map(|c| c.offset_sec).collect())
        .collect();

    let cost0: Vec<f64> = prepared[0]
        .candidates
        .iter()
        .map(|c| reward(0, c) + 0.3 * (c.offset_sec - offset_hint).abs())
        .collect();

    let (path_indices, total_cost) = if n == 1 {
        let (bi, &bc) = cost0
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap();
        (vec![bi], bc)
    } else {
        let mut pair_cost: Vec<Vec<f64>> = (0..ks[0])
            .map(|j| {
                (0..ks[1])
                    .map(|k| {
                        cost0[j]
                            + lambda_jump * (offsets_by_t[1][k] - offsets_by_t[0][j]).abs()
                            + reward(1, &prepared[1].candidates[k])
                    })
                    .collect()
            })
            .collect();

        let mut back2: Vec<Vec<Vec<usize>>> = vec![vec![vec![0; ks[1]]; ks[0]]];

        for t in 2..n {
            let (k_pp, k_p, k_c) = (ks[t - 2], ks[t - 1], ks[t]);
            let (off_pp, off_p, off_c) = (
                &offsets_by_t[t - 2],
                &offsets_by_t[t - 1],
                &offsets_by_t[t],
            );
            let rewards: Vec<f64> = (0..k_c)
                .map(|k| reward(t, &prepared[t].candidates[k]))
                .collect();

            let mut new_cost = vec![vec![f64::INFINITY; k_c]; k_p];
            let mut new_back = vec![vec![0usize; k_c]; k_p];

            for j in 0..k_p {
                for k in 0..k_c {
                    let delta = off_c[k] - off_p[j];
                    let base = lambda_jump * delta.abs() + rewards[k];
                    let mut best_total = f64::INFINITY;
                    let mut best_i = 0usize;
                    for i in 0..k_pp {
                        let prev_d = off_p[j] - off_pp[i];
                        let total = pair_cost[i][j] + base + lambda_curve * (delta - prev_d).abs();
                        if total < best_total {
                            best_total = total;
                            best_i = i;
                        }
                    }
                    new_cost[j][k] = best_total;
                    new_back[j][k] = best_i;
                }
            }
            pair_cost = new_cost;
            back2.append(&mut vec![new_back]);
        }

        let mut best_j = 0;
        let mut best_k = 0;
        let mut min_c = f64::INFINITY;
        for (j, row) in pair_cost.iter().enumerate() {
            for (k, &c) in row.iter().enumerate() {
                if c < min_c {
                    min_c = c;
                    best_j = j;
                    best_k = k;
                }
            }
        }

        let mut indices = vec![0usize; n];
        indices[n - 1] = best_k;
        indices[n - 2] = best_j;
        for t in (2..n).rev() {
            indices[t - 2] = back2[t - 1][indices[t - 1]][indices[t]];
        }
        (indices, min_c)
    };

    // Spur suppression:
    // Pass 1: runs up to 6 windows jumping > 2.0s away from flanks agreeing within <= 0.5s
    // Pass 2: short 1..=3 window micro-blips jumping > 0.15s away from flanks agreeing within <= 0.08s
    let mut path_offsets: Vec<f64> = (0..n)
        .map(|t| prepared[t].candidates[path_indices[t]].offset_sec)
        .collect();
    let mut spur = vec![false; n];
    let spur_flank = 5usize;

    for &(max_spur_run, jump_thresh, flank_tol) in &[(6usize, 2.0_f64, 0.5_f64), (3usize, 0.15_f64, 0.08_f64)] {
        let mut t = 1usize;
        while t + 1 < n {
            let mut left_slice: Vec<f64> = path_offsets[t.saturating_sub(spur_flank)..t].to_vec();
            left_slice.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let left_flank = left_slice[left_slice.len() / 2];

            let mut run_end = t;
            while run_end < n
                && (run_end - t) < max_spur_run
                && (path_offsets[run_end] - left_flank).abs() > jump_thresh
            {
                run_end += 1;
            }
            if run_end > t && run_end < n {
                let mut right_slice: Vec<f64> =
                    path_offsets[run_end..(run_end + spur_flank).min(n)].to_vec();
                right_slice.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let right_flank = right_slice[right_slice.len() / 2];
                if (right_flank - left_flank).abs() <= flank_tol {
                    let fill = 0.5 * (left_flank + right_flank);
                    for i in t..run_end {
                        path_offsets[i] = fill;
                        spur[i] = true;
                    }
                    t = run_end;
                }
            }
            t += 1;
        }
    }

    let points: Vec<WarpPoint> = (0..n)
        .map(|i| {
            let w = &prepared[i];
            let cand = &w.candidates[path_indices[i]];
            let conf = if spur[i] { 0.05 } else { cand.score };
            WarpPoint {
                source_time: w.source_center,
                target_time: w.source_center + path_offsets[i],
                confidence: conf,
                is_anchor: false,
            }
        })
        .collect();

    (points, total_cost)
}

fn prepare_lattice(
    lattice: &[CandidateWindow],
    offset_hint: f64,
    fp: Option<&FingerprintResult>,
) -> Vec<CandidateWindow> {
    let mut all_offs: Vec<f64> = lattice
        .iter()
        .flat_map(|w| w.candidates.iter().map(|c| c.offset_sec))
        .collect();
    let fallback = if all_offs.is_empty() {
        offset_hint
    } else {
        all_offs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        all_offs[all_offs.len() / 2]
    };

    let n = lattice.len();
    let mut fwd = vec![fallback; n];
    let mut last = fallback;
    for (i, w) in lattice.iter().enumerate() {
        fwd[i] = last;
        if let Some(c) = w.candidates.first() {
            last = c.offset_sec;
        }
    }

    let mut bwd = vec![fallback; n];
    let mut nxt = fallback;
    for i in (0..n).rev() {
        bwd[i] = nxt;
        if let Some(c) = lattice[i].candidates.first() {
            nxt = c.offset_sec;
        }
    }

    let weak_evidence = 0.45_f64;
    let hint_contra = 3.0_f64;
    let hood = 7usize;

    let best_offs: Vec<Option<f64>> = lattice
        .iter()
        .map(|w| w.candidates.first().map(|c| c.offset_sec))
        .collect();

    let side_medians = |idx: usize| -> Vec<f64> {
        let mut meds = Vec::new();
        for (lo, hi) in [
            (idx.saturating_sub(hood), idx),
            (idx + 1, (idx + 1 + hood).min(n)),
        ] {
            let mut vals: Vec<f64> = best_offs[lo..hi].iter().filter_map(|&v| v).collect();
            if !vals.is_empty() {
                vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                meds.push(vals[vals.len() / 2]);
            }
        }
        meds
    };

    let mut prepared = Vec::with_capacity(n);
    for (i, w) in lattice.iter().enumerate() {
        let strong = w
            .candidates
            .first()
            .map(|c| c.score >= weak_evidence)
            .unwrap_or(false);
        let mut contradicted = false;
        if strong {
            let strong_offs: Vec<f64> = w
                .candidates
                .iter()
                .filter(|c| c.score >= weak_evidence)
                .map(|c| c.offset_sec)
                .collect();
            if let Some(f) = fp {
                if let Some(h) = f.offset_at(w.source_center) {
                    contradicted = strong_offs.iter().all(|&o| (o - h).abs() > hint_contra);
                }
            } else {
                let meds = side_medians(i);
                if !meds.is_empty() {
                    contradicted = meds
                        .iter()
                        .all(|&m| strong_offs.iter().all(|&o| (o - m).abs() > hint_contra));
                }
            }
        }
        if strong && !contradicted {
            prepared.push(w.clone());
            continue;
        }

        let mut synth_offs = vec![fwd[i], bwd[i]];
        if let Some(f) = fp {
            if let Some(h) = f.offset_at(w.source_center) {
                synth_offs.push(h);
            }
        } else {
            synth_offs.extend(side_medians(i));
        }
        let mut cands = w.candidates.clone();
        for o in synth_offs {
            if cands.iter().all(|c| (c.offset_sec - o).abs() > 0.05) {
                cands.push(OffsetCandidate {
                    offset_sec: o,
                    score: 0.1,
                    peak_sharpness: 1.0,
                    peak_ratio: 1.0,
                });
            }
        }
        prepared.push(CandidateWindow {
            source_center: w.source_center,
            candidates: cands,
            speech_score: w.speech_score,
            energy: w.energy,
        });
    }
    prepared
}

/// Fits monotone PCHIP splines across contiguous segments, vets out non-monotone excursions,
/// pinpoints acoustic cut boundaries against reference audio, and nudges cut points into
/// sustained narrator silence breaks without shifting into pre/post-cut dialogue.
#[allow(clippy::too_many_arguments)]
pub fn fit_and_refine_warp(
    path: Vec<WarpPoint>,
    ad_duration: f64,
    video_duration: f64,
    y_vid_8k: &[f32],
    y_ad_8k: &[f32],
    sr_8k: u32,
    discontinuity_threshold: f64,
    anchor_fraction: f64,
) -> WarpPlan {
    if path.is_empty() {
        let sp = PchipSpline::new(vec![0.0, ad_duration], vec![0.0, ad_duration]);
        return WarpPlan {
            splines: vec![sp],
            segment_ranges: vec![(0.0, ad_duration)],
            points: Vec::new(),
            anchor_points: Vec::new(),
            cuts: Vec::new(),
            explicit_gaps: Vec::new(),
            insertions: Vec::new(),
            confidence: 0.0,
            global_offset: 0.0,
        };
    }

    // --- AD-only insertions (recaps) -----------------------------------------------------------
    // A "previously on..." recap in the AD correlates strongly with the earlier scene it recaps,
    // so the decoded path jumps back in video time and the overlapping matches can disqualify a
    // whole real scene. `locate_insertions` re-checks every candidate against the raw waveforms
    // (see dsp/insertions.rs) and only returns spans confirmed on both sides of the join.
    //
    // The threshold is never allowed below 2.0 s: that is the value the detector was tuned with
    // upstream, while the user's discontinuity setting (default 0.8 s) is meant for ordinary cuts
    // and a smaller value here would only make false insertions more likely.
    //
    // Each confirmed span is rewritten in the path as two points pinned to the SAME video instant
    // (`ad_start` and `ad_end` both map to `video_time`). The offset jump splits the spline there,
    // and since the span has zero video duration it renders as nothing.
    let insertions = locate_insertions(
        &path,
        y_vid_8k,
        y_ad_8k,
        sr_8k,
        discontinuity_threshold.max(2.0),
    );
    let mut path = path;
    for edit in &insertions {
        // Drop every path point inside the span (they are the false matches against the earlier
        // scene); the 50 ms margins keep points that genuinely belong to the neighbouring audio.
        // The path stays sorted by AD time: before-points < ad_start < ad_end < after-points.
        let mut rebuilt: Vec<WarpPoint> = path
            .iter()
            .copied()
            .filter(|p| p.source_time < edit.ad_start - 0.05)
            .collect();
        for t in [edit.ad_start, edit.ad_end] {
            rebuilt.push(WarpPoint {
                source_time: t,
                target_time: edit.video_time,
                confidence: edit.score,
                is_anchor: false,
            });
        }
        rebuilt.extend(
            path.iter()
                .copied()
                .filter(|p| p.source_time > edit.ad_end + 0.05),
        );
        path = rebuilt;
    }

    let raw_segs = split_at_discontinuities(&path, discontinuity_threshold);
    let vetted_path = vet_and_bridge(raw_segs);
    let segments = split_at_discontinuities(&vetted_path, discontinuity_threshold);

    let mut splines = Vec::with_capacity(segments.len());
    let mut segment_ranges = Vec::with_capacity(segments.len());
    let mut all_anchors = Vec::new();
    let n_segs = segments.len();

    for (seg_idx, seg_pts) in segments.into_iter().enumerate() {
        if seg_pts.len() < 2 {
            let p = seg_pts[0];
            let off = p.target_time - p.source_time;
            let s0 = (p.source_time - 5.0).max(0.0);
            let s1 = (p.source_time + 5.0).min(ad_duration);
            splines.push(PchipSpline::new(vec![s0, s1], vec![s0 + off, s1 + off]));
            segment_ranges.push((s0, s1));
            all_anchors.push(WarpPoint {
                is_anchor: true,
                ..p
            });
            continue;
        }

        let mut anchors = select_anchors(&seg_pts, anchor_fraction);
        anchors = enforce_monotonicity(anchors);
        if anchors.len() < 2 {
            anchors = enforce_monotonicity(vec![seg_pts[0], *seg_pts.last().unwrap()]);
        }
        anchors = add_virtual_boundaries(anchors, seg_idx, n_segs, ad_duration);

        let xs: Vec<f64> = anchors.iter().map(|a| a.source_time).collect();
        let ys: Vec<f64> = anchors.iter().map(|a| a.target_time).collect();
        let s_lo = xs[0];
        let s_hi = *xs.last().unwrap();
        splines.push(PchipSpline::new(xs, ys));
        segment_ranges.push((s_lo, s_hi));
        all_anchors.extend(anchors);
    }

    if !segment_ranges.is_empty() {
        segment_ranges[0].0 = 0.0;
        let last_idx = segment_ranges.len() - 1;
        segment_ranges[last_idx].1 = ad_duration;
        for i in 0..last_idx {
            let a_end = segment_ranges[i].1;
            let b_start = segment_ranges[i + 1].0;
            // An insertion is the one place where a gap in AD time is intentional: the AD span
            // between the two segments must stay unassigned (not be split at the midpoint) so the
            // recap is dropped rather than played on one side of the cut. The 0.5 s tolerance
            // absorbs anchor selection moving a segment end slightly.
            let is_insertion = insertions
                .iter()
                .any(|e| (a_end - e.ad_start).abs() < 0.5 && (b_start - e.ad_end).abs() < 0.5);
            if b_start > a_end && !is_insertion {
                let mid = 0.5 * (a_end + b_start);
                segment_ranges[i].1 = mid;
                segment_ranges[i + 1].0 = mid;
            }
        }
    }

    // Refine structural cut boundaries: pinpoint the true acoustic transition against y_vid_8k
    // first, then nudge into a sustained narrator silence pause inside the acoustically-safe zone.
    refine_boundaries_to_silence(&mut splines, &mut segment_ranges, y_vid_8k, y_ad_8k, sr_8k);

    let cuts = extract_cuts_from_points(&vetted_path, 0.20);
    // Compute genuine excised-scene gaps from the ACTUAL rendered spline endpoints (not window centers!)
    // so a 0s-offset movie never falsely triggers a 4-second intro/outro gap overwrite.
    let mut explicit_gaps = Vec::new();
    let mut rendered_spans: Vec<(f64, f64)> = Vec::new();
    for (sp, &seg_range) in splines.iter().zip(segment_ranges.iter()) {
        let vs = sp.eval(seg_range.0).clamp(0.0, video_duration);
        let ve = sp.eval(seg_range.1).clamp(0.0, video_duration);
        if ve > vs {
            rendered_spans.push((vs, ve));
        }
    }
    if let Some(&(first_vs, _)) = rendered_spans.first() {
        if first_vs >= 0.35 {
            explicit_gaps.push((0.0, first_vs, first_vs));
        }
        for i in 0..rendered_spans.len().saturating_sub(1) {
            let g_start = rendered_spans[i].1;
            let g_end = rendered_spans[i + 1].0;
            if g_end - g_start >= 0.50 {
                explicit_gaps.push((g_start, g_end, g_end - g_start));
            }
        }
        if let Some(&(_, last_ve)) = rendered_spans.last() {
            if video_duration - last_ve >= 0.50 {
                explicit_gaps.push((last_ve, video_duration, video_duration - last_ve));
            }
        }
    }

    let calibrated_conf = compute_calibrated_warp_confidence(
        &vetted_path,
        &cuts,
        &explicit_gaps,
        video_duration,
    );

    let mut offsets: Vec<f64> = vetted_path
        .iter()
        .map(|p| p.target_time - p.source_time)
        .collect();
    let global_offset = if offsets.is_empty() {
        0.0
    } else {
        offsets.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        offsets[offsets.len() / 2]
    };

    WarpPlan {
        splines,
        segment_ranges,
        points: vetted_path,
        anchor_points: all_anchors,
        cuts,
        explicit_gaps,
        insertions,
        confidence: calibrated_conf,
        global_offset,
    }
}

/// Computes a calibrated 0.0..=0.99 match confidence score for Time-Warp alignment by combining:
/// 1. Coverage: fraction of active windows with genuine acoustic locks (> 0.18 raw score).
/// 2. Signal quality: calibrated from median + 75th-percentile raw correlation of locked windows
///    (accounting for narrator voiceover energy capping raw Pearson r around ~0.35-0.55).
/// 3. Path stability: fraction of consecutive windows without erratic jumps, penalized for
///    excessive cut fragmentation or large excised-scene gaps.
fn compute_calibrated_warp_confidence(
    vetted_path: &[WarpPoint],
    cuts: &[WarpCut],
    explicit_gaps: &[(f64, f64, f64)],
    video_duration: f64,
) -> f64 {
    if vetted_path.is_empty() {
        return 0.0;
    }
    let n = vetted_path.len();
    let mut locked_scores: Vec<f64> = vetted_path
        .iter()
        .filter(|p| p.confidence > 0.18)
        .map(|p| p.confidence)
        .collect();
    let coverage = (locked_scores.len() as f64) / (n as f64);
    if locked_scores.is_empty() {
        let raw_mean = vetted_path.iter().map(|p| p.confidence).sum::<f64>() / (n as f64);
        return raw_mean.clamp(0.0, 0.25);
    }

    locked_scores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p50 = locked_scores[locked_scores.len() / 2];
    let p75 = locked_scores[(locked_scores.len() * 3) / 4];
    let rep_r = 0.60 * p50 + 0.40 * p75;
    let signal_quality = ((rep_r - 0.14) / (0.48 - 0.14)).clamp(0.0, 1.0).powf(0.75);

    let stable_steps = vetted_path
        .windows(2)
        .filter(|w| {
            let o0 = w[0].target_time - w[0].source_time;
            let o1 = w[1].target_time - w[1].source_time;
            (o1 - o0).abs() <= 0.15
        })
        .count();
    let stability = if n > 1 {
        (stable_steps as f64) / ((n - 1) as f64)
    } else {
        1.0
    };

    let total_gap: f64 = explicit_gaps.iter().map(|g| g.2).sum();
    let gap_frac = (total_gap / video_duration.max(1.0)).clamp(0.0, 1.0);
    let gap_penalty = (gap_frac * 0.60).clamp(0.0, 0.35);

    let n_cuts = cuts.len().saturating_sub(1);
    let cut_penalty = ((n_cuts.saturating_sub(12) as f64) * 0.015).clamp(0.0, 0.25);

    let raw_cal = (0.40 * coverage + 0.40 * signal_quality + 0.20 * stability)
        * (1.0 - gap_penalty)
        * (1.0 - cut_penalty);

    let final_conf = if coverage < 0.25 {
        raw_cal.min(coverage * 1.6)
    } else {
        raw_cal
    };
    final_conf.clamp(0.0, 0.99)
}

fn split_at_discontinuities(path: &[WarpPoint], threshold: f64) -> Vec<Vec<WarpPoint>> {
    if path.len() <= 1 {
        return vec![path.to_vec()];
    }
    let synth_conf = 0.12_f64;
    let bridge_conf = 0.06_f64;
    let mut segments: Vec<Vec<WarpPoint>> = vec![vec![path[0]]];
    for i in 1..path.len() {
        // Never shatter a contiguous vet_and_bridge synthetic ramp (conf == 0.05) into 1-point
        // micro-segments, while still splitting real cuts that occur across lattice edges (conf == 0.10).
        if path[i - 1].confidence <= bridge_conf
            && path[i].confidence <= bridge_conf
            && path[i].target_time >= path[i - 1].target_time
        {
            segments.last_mut().unwrap().push(path[i]);
            continue;
        }
        let prev_off = path[i - 1].target_time - path[i - 1].source_time;
        let cur_off = path[i].target_time - path[i].source_time;
        let jump = (cur_off - prev_off).abs();
        let mut small_cut = false;
        if jump > 0.25 && jump <= threshold && i >= 3 && i + 3 <= path.len() {
            let left = &path[i - 3..i];
            let right = &path[i..i + 3];
            if left.iter().chain(right.iter()).all(|p| p.confidence > synth_conf) {
                let l_offs: Vec<f64> = left.iter().map(|p| p.target_time - p.source_time).collect();
                let r_offs: Vec<f64> =
                    right.iter().map(|p| p.target_time - p.source_time).collect();
                let l_ptp = l_offs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - l_offs.iter().copied().fold(f64::INFINITY, f64::min);
                let r_ptp = r_offs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - r_offs.iter().copied().fold(f64::INFINITY, f64::min);
                small_cut = l_ptp <= 0.10 && r_ptp <= 0.10;
            }
        }
        if jump > threshold || small_cut {
            segments.push(Vec::new());
        }
        segments.last_mut().unwrap().push(path[i]);
    }
    segments.into_iter().filter(|s| !s.is_empty()).collect()
}

fn strip_synthetic_edges(segments: Vec<Vec<WarpPoint>>, synth_conf: f64) -> Vec<Vec<WarpPoint>> {
    let mut out = Vec::with_capacity(segments.len());
    for seg in segments {
        let mut head = 0usize;
        while head < seg.len() && seg[head].confidence <= synth_conf {
            head += 1;
        }
        let mut tail = seg.len();
        while tail > head && seg[tail - 1].confidence <= synth_conf {
            tail -= 1;
        }
        if head > 0 {
            out.push(seg[..head].to_vec());
        }
        if tail > head {
            out.push(seg[head..tail].to_vec());
        }
        if tail < seg.len() {
            out.push(seg[tail..].to_vec());
        }
    }
    out
}

fn vet_and_bridge(segments: Vec<Vec<WarpPoint>>) -> Vec<WarpPoint> {
    let synth_conf = 0.12_f64;
    let segments = strip_synthetic_edges(segments, synth_conf);
    if segments.len() <= 1 {
        return segments.into_iter().flatten().collect();
    }
    let reals: Vec<Vec<WarpPoint>> = segments
        .iter()
        .map(|s| s.iter().copied().filter(|p| p.confidence > synth_conf).collect())
        .collect();
    let masses: Vec<f64> = reals
        .iter()
        .map(|r| r.iter().map(|p| p.confidence).sum())
        .collect();

    let mut eligible: Vec<usize> = (0..segments.len())
        .filter(|&i| {
            reals[i].len() >= 3
                && (reals[i].last().unwrap().source_time - reals[i][0].source_time) >= 8.0
        })
        .collect();
    if eligible.is_empty() {
        if let Some((best_i, _)) = masses
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        {
            eligible.push(best_i);
        }
    }

    let solve_monotone_dp = |cand_eligible: &[usize]| -> Vec<usize> {
        let m = cand_eligible.len();
        if m == 0 {
            return Vec::new();
        }
        let vid_lo: Vec<f64> = cand_eligible
            .iter()
            .map(|&i| {
                reals[i]
                    .first()
                    .unwrap_or(&segments[i][0])
                    .target_time
            })
            .collect();
        let vid_hi: Vec<f64> = cand_eligible
            .iter()
            .map(|&i| {
                reals[i]
                    .last()
                    .unwrap_or(segments[i].last().unwrap())
                    .target_time
            })
            .collect();

        let mut best = vec![0.0_f64; m];
        let mut prev = vec![None; m];
        for a in 0..m {
            best[a] = masses[cand_eligible[a]];
            for b in 0..a {
                if vid_lo[a] >= vid_hi[b] - 1.0 && best[b] + masses[cand_eligible[a]] > best[a] {
                    best[a] = best[b] + masses[cand_eligible[a]];
                    prev[a] = Some(b);
                }
            }
        }

        let mut out = Vec::new();
        if let Some((mut cur, _)) = best
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        {
            loop {
                out.push(cand_eligible[cur]);
                if let Some(p) = prev[cur] {
                    cur = p;
                } else {
                    break;
                }
            }
        }
        out.sort_unstable();
        out
    };

    let seg_median_offset = |seg_idx: usize| -> f64 {
        let src = if !reals[seg_idx].is_empty() {
            &reals[seg_idx]
        } else {
            &segments[seg_idx]
        };
        let mut offs: Vec<f64> = src.iter().map(|p| p.target_time - p.source_time).collect();
        offs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        offs[offs.len() / 2]
    };

    // Iteratively solve monotone chain DP and prune brief isolated false-match excursions
    // (e.g. a 10-35s repeated music/ambience match jumping > 4s away from flanking segments
    // that agree within <= 2.5s), then re-solve so any valid segment previously blocked by
    // the excursion is restored cleanly!
    let mut kept_sorted = solve_monotone_dp(&eligible);
    loop {
        let mut pruned_ids: Vec<usize> = Vec::new();
        for pos in 1..kept_sorted.len().saturating_sub(1) {
            let prev_idx = kept_sorted[pos - 1];
            let cur_idx = kept_sorted[pos];
            let next_idx = kept_sorted[pos + 1];

            let cur_reals = &reals[cur_idx];
            let cur_dur = if cur_reals.len() >= 2 {
                cur_reals.last().unwrap().source_time - cur_reals[0].source_time
            } else {
                0.0
            };
            let prev_off = seg_median_offset(prev_idx);
            let cur_off = seg_median_offset(cur_idx);
            let next_off = seg_median_offset(next_idx);

            let flanks_agree = (next_off - prev_off).abs() <= 2.5;
            let jumps_away =
                (cur_off - prev_off).abs() > 4.0 && (cur_off - next_off).abs() > 4.0;
            let short_island = cur_dur < 45.0 || cur_reals.len() < 22;

            let ad_gap_after = reals[next_idx]
                .first()
                .zip(cur_reals.last())
                .map(|(n0, cl)| n0.source_time - cl.source_time)
                .unwrap_or(0.0);
            let vid_gap_after = reals[next_idx]
                .first()
                .zip(cur_reals.last())
                .map(|(n0, cl)| n0.target_time - cl.target_time)
                .unwrap_or(0.0);
            let forces_compression = ad_gap_after > 6.0 && vid_gap_after < 0.65 * ad_gap_after;
            let tiny_mass = masses[cur_idx] < 0.25 * (masses[prev_idx] + masses[next_idx]);

            if flanks_agree && jumps_away && short_island && (forces_compression || tiny_mass) {
                pruned_ids.push(cur_idx);
            }
        }
        if pruned_ids.is_empty() {
            break;
        }
        eligible.retain(|id| !pruned_ids.contains(id));
        kept_sorted = solve_monotone_dp(&eligible);
    }

    let keep: std::collections::HashSet<usize> = kept_sorted.iter().copied().collect();
    if keep.len() == segments.len() {
        return segments.into_iter().flatten().collect();
    }

    let mut new_points = Vec::new();
    for (idx, seg) in segments.iter().enumerate() {
        if keep.contains(&idx) {
            new_points.extend_from_slice(seg);
            continue;
        }
        let left = kept_sorted.iter().rev().copied().find(|&j| j < idx);
        let right = kept_sorted.iter().copied().find(|&j| j > idx);
        let left_p = left.and_then(|l| reals[l].last().copied());
        let right_p = right.and_then(|r| reals[r].first().copied());

        match (left_p, right_p) {
            (Some(lp), Some(rp)) => {
                let ad_span = rp.source_time - lp.source_time;
                let video_room = rp.target_time - lp.target_time;
                if video_room >= ad_span - 0.5 {
                    // Preserves our custom ADSync fix: keep previous-scene audio with left_off
                    // so pre-cut audio never bleeds into the start of the next scene!
                    let left_off = lp.target_time - lp.source_time;
                    let right_off = rp.target_time - rp.source_time;
                    for p in seg {
                        let off = if p.source_time < rp.source_time {
                            left_off
                        } else {
                            right_off
                        };
                        new_points.push(WarpPoint {
                            source_time: p.source_time,
                            target_time: p.source_time + off,
                            confidence: 0.05,
                            is_anchor: false,
                        });
                    }
                } else {
                    let rise = video_room.max(0.0);
                    for p in seg {
                        let frac =
                            ((p.source_time - lp.source_time) / ad_span.max(1e-9)).clamp(0.0, 1.0);
                        new_points.push(WarpPoint {
                            source_time: p.source_time,
                            target_time: lp.target_time + frac * rise,
                            confidence: 0.05,
                            is_anchor: false,
                        });
                    }
                }
            }
            (Some(flank), None) | (None, Some(flank)) => {
                let off = flank.target_time - flank.source_time;
                for p in seg {
                    new_points.push(WarpPoint {
                        source_time: p.source_time,
                        target_time: p.source_time + off,
                        confidence: 0.05,
                        is_anchor: false,
                    });
                }
            }
            (None, None) => {
                new_points.extend_from_slice(seg);
            }
        }
    }

    new_points
}

fn select_anchors(points: &[WarpPoint], fraction: f64) -> Vec<WarpPoint> {
    let n = points.len();
    if n <= 2 {
        return points.to_vec();
    }
    let dur = points.last().unwrap().source_time - points[0].source_time;
    let min_cnt = ((dur / 30.0) as usize).max(2);
    let target_cnt = ((n as f64 * fraction) as usize).max(min_cnt).min(n);

    let mut ranked: Vec<usize> = (0..n).collect();
    ranked.sort_by(|&a, &b| {
        points[b]
            .confidence
            .partial_cmp(&points[a].confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut selected = std::collections::BTreeSet::new();
    selected.insert(0);
    selected.insert(n - 1);
    for idx in ranked {
        if selected.len() >= target_cnt {
            break;
        }
        selected.insert(idx);
    }

    selected
        .into_iter()
        .map(|i| WarpPoint {
            is_anchor: true,
            ..points[i]
        })
        .collect()
}

fn enforce_monotonicity(mut anchors: Vec<WarpPoint>) -> Vec<WarpPoint> {
    if anchors.len() <= 1 {
        return anchors;
    }
    anchors.sort_by(|a, b| {
        a.source_time
            .partial_cmp(&b.source_time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let n = anchors.len();
    let mut dp: Vec<f64> = anchors.iter().map(|a| a.confidence).collect();
    let mut prev = vec![None; n];

    for i in 1..n {
        for j in 0..i {
            if anchors[j].target_time < anchors[i].target_time
                && dp[j] + anchors[i].confidence > dp[i]
            {
                dp[i] = dp[j] + anchors[i].confidence;
                prev[i] = Some(j);
            }
        }
    }

    let (mut cur, _) = dp
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();
    let mut lis = Vec::new();
    loop {
        lis.push(anchors[cur]);
        if let Some(p) = prev[cur] {
            cur = p;
        } else {
            break;
        }
    }
    lis.reverse();
    lis
}

fn add_virtual_boundaries(
    mut anchors: Vec<WarpPoint>,
    seg_idx: usize,
    n_segments: usize,
    ad_duration: f64,
) -> Vec<WarpPoint> {
    if anchors.len() < 2 {
        return anchors;
    }
    if seg_idx == 0 && anchors[0].source_time > 0.1 {
        let first = anchors[0];
        let second = anchors[1];
        let slope = (second.target_time - first.target_time)
            / (second.source_time - first.source_time).max(1e-6);
        let t0_target = first.target_time - first.source_time * slope;
        anchors.insert(
            0,
            WarpPoint {
                source_time: 0.0,
                target_time: t0_target,
                confidence: first.confidence * 0.8,
                is_anchor: true,
            },
        );
    }
    if seg_idx + 1 == n_segments && anchors.last().unwrap().source_time < ad_duration - 0.1 {
        let last = *anchors.last().unwrap();
        let prev = anchors[anchors.len() - 2];
        let slope =
            (last.target_time - prev.target_time) / (last.source_time - prev.source_time).max(1e-6);
        let tend_target = last.target_time + (ad_duration - last.source_time) * slope;
        anchors.push(WarpPoint {
            source_time: ad_duration,
            target_time: tend_target,
            confidence: last.confidence * 0.8,
            is_anchor: true,
        });
    }
    anchors
}

/// Pinpoints the acoustically-safe cut zone `[safe_lo, safe_hi]` and optimal acoustic cut
/// `exact_cut` around `boundary` by comparing local `|corr(ad, vid_pre)|` vs `|corr(ad, vid_post)|`
/// in 100ms steps. Prevents silence nudging from sliding into pre-cut dialogue (which doubles audio!)
/// while allowing full flexibility across quiet/narrator-only stretches.
#[allow(clippy::too_many_arguments)]
fn pinpoint_acoustic_cut_zone(
    y_vid: &[f32],
    y_ad: &[f32],
    sr: u32,
    boundary: f64,
    off_pre: f64,
    off_post: f64,
    left_start: f64,
    right_end: f64,
) -> (f64, f64, f64) {
    let default_lo = (boundary - 3.5).max(left_start + 0.5);
    let default_hi = (boundary + 3.5).min(right_end - 0.5);
    if y_vid.is_empty() || y_ad.is_empty() || sr == 0 {
        return (boundary, default_lo, default_hi);
    }

    let sr_f = sr as f64;
    let step_sec = 0.15_f64;
    let win_samples = ((0.50 * sr_f) as usize).max(64);
    // Scan up to +/- 45s around the coarse Viterbi boundary so cuts inside long quiet scenes
    // (where Viterbi's jump penalty can delay a transition by 15-35s) still snap to the true cut!
    let scan_lo = (boundary - 45.0).max(left_start + 0.5);
    let scan_hi = (boundary + 45.0).min(right_end - 0.5);
    if scan_hi <= scan_lo + 1.0 {
        return (boundary, default_lo, default_hi);
    }

    let n_steps = ((scan_hi - scan_lo) / step_sec).floor() as usize + 1;
    let mut times = Vec::with_capacity(n_steps);
    let mut diffs = Vec::with_capacity(n_steps);

    let abs_norm_corr = |a_idx: usize, v_idx: isize| -> f64 {
        if v_idx < 0 {
            return 0.0;
        }
        let vi = v_idx as usize;
        if a_idx + win_samples > y_ad.len() || vi + win_samples > y_vid.len() {
            return 0.0;
        }
        let a_seg = &y_ad[a_idx..a_idx + win_samples];
        let v_seg = &y_vid[vi..vi + win_samples];
        let a_mean = a_seg.iter().map(|&x| x as f64).sum::<f64>() / (win_samples as f64);
        let v_mean = v_seg.iter().map(|&x| x as f64).sum::<f64>() / (win_samples as f64);
        let mut dot = 0.0_f64;
        let mut a_sq = 0.0_f64;
        let mut v_sq = 0.0_f64;
        for (&a, &v) in a_seg.iter().zip(v_seg.iter()) {
            let da = (a as f64) - a_mean;
            let dv = (v as f64) - v_mean;
            dot += da * dv;
            a_sq += da * da;
            v_sq += dv * dv;
        }
        let denom = (a_sq * v_sq).sqrt();
        if denom > 1e-6 {
            (dot / denom).abs()
        } else {
            0.0
        }
    };

    for k in 0..n_steps {
        let t_ad = scan_lo + (k as f64) * step_sec;
        let a_idx = (t_ad * sr_f) as usize;
        let vp_idx = ((t_ad + off_pre) * sr_f).round() as isize;
        let vq_idx = ((t_ad + off_post) * sr_f).round() as isize;
        let rp = abs_norm_corr(a_idx, vp_idx);
        let rq = abs_norm_corr(a_idx, vq_idx);
        // Zero out weak/silent windows so narrator-only quiet passages remain neutral
        let d = if rp.max(rq) >= 0.14 { rp - rq } else { 0.0 };
        times.push(t_ad);
        diffs.push(d);
    }

    let total_sum: f64 = diffs.iter().sum();
    let mut prefix = 0.0_f64;
    let mut scores = Vec::with_capacity(n_steps + 1);
    for &d in &diffs {
        scores.push(2.0 * prefix - total_sum);
        prefix += d;
    }
    scores.push(2.0 * prefix - total_sum);

    let max_score = scores
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let min_score = scores
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    // If there is almost no acoustic contrast around this cut (quiet scene), keep a clean local zone
    if max_score - min_score < 0.25 {
        return (boundary, default_lo, default_hi);
    }

    // Collect the plateau of cut indices within 0.20 of max_score (the exact acoustically-safe zone)
    let tol = 0.20_f64;
    let mut plat_lo_idx = n_steps;
    let mut plat_hi_idx = 0usize;
    for (idx, &sc) in scores.iter().enumerate() {
        if sc >= max_score - tol {
            plat_lo_idx = plat_lo_idx.min(idx);
            plat_hi_idx = plat_hi_idx.max(idx);
        }
    }
    let idx_to_t = |idx: usize| -> f64 {
        if idx >= times.len() {
            *times.last().unwrap_or(&boundary)
        } else {
            times[idx]
        }
    };
    let safe_lo = (idx_to_t(plat_lo_idx) - 0.35).max(scan_lo);
    let safe_hi = (idx_to_t(plat_hi_idx) + 0.35).min(scan_hi);
    let exact_cut = 0.5 * (idx_to_t(plat_lo_idx) + idx_to_t(plat_hi_idx));
    (exact_cut, safe_lo, safe_hi)
}

/// Refines structural cut boundaries by first pinpointing the true acoustic cut against `y_vid`,
/// then nudging within the acoustically-safe zone into a sustained narrator silence pause.
fn refine_boundaries_to_silence(
    splines: &mut [PchipSpline],
    segment_ranges: &mut [(f64, f64)],
    y_vid: &[f32],
    y_ad: &[f32],
    sr: u32,
) {
    if y_ad.is_empty() || sr == 0 || segment_ranges.len() < 2 {
        return;
    }
    for idx in 0..segment_ranges.len() - 1 {
        let (left_start, boundary) = segment_ranges[idx];
        let (right_start, right_end) = segment_ranges[idx + 1];
        if (right_start - boundary).abs() > 1e-4 {
            continue;
        }
        let vid_left = splines[idx].eval(boundary);
        let vid_right = splines[idx + 1].eval(boundary);
        let jump = vid_right - vid_left;
        if jump.abs() < 0.25 {
            continue;
        }
        let off_pre = vid_left - boundary;
        let off_post = vid_right - boundary;

        let (exact_cut, safe_lo, safe_hi) = pinpoint_acoustic_cut_zone(
            y_vid,
            y_ad,
            sr,
            boundary,
            off_pre,
            off_post,
            left_start,
            right_end,
        );

        let silence_b = nudge_to_silence_in_zone(
            y_ad,
            sr,
            exact_cut,
            safe_lo.max(left_start + 0.25),
            safe_hi.min(right_end - 0.25),
            0.008,
        );
        if silence_b > left_start + 0.1
            && silence_b < right_end - 0.1
            && (silence_b - boundary).abs() > 0.05
        {
            let mut new_left = splines[idx].clone();
            let mut new_right = splines[idx + 1].clone();

            if silence_b > *new_left.x.last().unwrap() + 1e-4 {
                let edge = *new_left.x.last().unwrap();
                let slope = new_left.derivative(edge).clamp(0.95, 1.05);
                let target = new_left.eval(edge) + (silence_b - edge) * slope;
                let mut xs = new_left.x.clone();
                let mut ys = new_left.y.clone();
                xs.push(silence_b);
                ys.push(target);
                new_left = PchipSpline::new(xs, ys);
            }
            if silence_b < new_right.x[0] - 1e-4 {
                let edge = new_right.x[0];
                let slope = new_right.derivative(edge).clamp(0.95, 1.05);
                let target = new_right.eval(edge) + (silence_b - edge) * slope;
                let mut xs = vec![silence_b];
                let mut ys = vec![target];
                xs.extend_from_slice(&new_right.x);
                ys.extend_from_slice(&new_right.y);
                new_right = PchipSpline::new(xs, ys);
            }

            splines[idx] = new_left;
            splines[idx + 1] = new_right;
            segment_ranges[idx].1 = silence_b;
            segment_ranges[idx + 1].0 = silence_b;
        }
    }
}

/// Finds the cleanest sustained narrator silence pause inside `[zone_lo, zone_hi]` closest to
/// `target_cut`, preferring full sentence pauses (>= 0.40s) over short consonant dips and capping
/// the silence threshold at 0.018 RMS so active speech (~0.03+) is never mistaken for silence.
fn nudge_to_silence_in_zone(
    y_ad: &[f32],
    sr: u32,
    target_cut: f64,
    zone_lo: f64,
    zone_hi: f64,
    threshold: f64,
) -> f64 {
    let ad_len = y_ad.len();
    let sr_f = sr as f64;
    if ad_len == 0 || zone_hi <= zone_lo + 0.15 {
        return target_cut;
    }
    let win = ((0.05 * sr_f) as usize).max(1);
    let lo = ((zone_lo * sr_f) as usize).min(ad_len.saturating_sub(win));
    let hi = ((zone_hi * sr_f) as usize).min(ad_len);
    if hi <= lo + 2 * win {
        return target_cut;
    }

    let n_wins = (hi - lo) / win;
    let rms_arr: Vec<f64> = (0..n_wins)
        .map(|w| {
            let chunk = &y_ad[lo + w * win..lo + (w + 1) * win];
            let sum_sq: f64 = chunk.iter().map(|&x| (x as f64) * (x as f64)).sum();
            (sum_sq / (win as f64)).sqrt()
        })
        .collect();
    let mut sorted_rms = rms_arr.clone();
    sorted_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let local_floor = sorted_rms[(sorted_rms.len() * 15) / 100];
    // Strict ceiling (0.018) guarantees active narrator speech (~0.03+) is never treated as silence
    let eff_thresh = threshold.max((local_floor * 1.6).min(0.018));

    let find_runs = |min_wins: usize| -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        let mut in_run = false;
        let mut run_start = lo;
        for (i, &r) in rms_arr.iter().enumerate() {
            let p = lo + i * win;
            if r < eff_thresh {
                if !in_run {
                    in_run = true;
                    run_start = p;
                }
            } else if in_run {
                in_run = false;
                if p - run_start >= min_wins * win {
                    runs.push((run_start, p));
                }
            }
        }
        if in_run && (lo + n_wins * win) - run_start >= min_wins * win {
            runs.push((run_start, lo + n_wins * win));
        }
        runs
    };

    // Prefer genuine sentence pauses (>= 0.40s = 8 windows), then >= 0.25s (5), then >= 0.15s (3)
    let mut silent_runs = find_runs(8);
    if silent_runs.is_empty() {
        silent_runs = find_runs(5);
    }
    if silent_runs.is_empty() {
        silent_runs = find_runs(3);
    }
    if silent_runs.is_empty() {
        return target_cut;
    }

    let origin = (target_cut * sr_f) as usize;
    let best_run = *silent_runs
        .iter()
        .min_by_key(|&&(a, b)| ((a + b) / 2).abs_diff(origin))
        .unwrap();

    (0.5 * ((best_run.0 + best_run.1) as f64)) / sr_f
}

pub fn extract_cuts_from_points(pts: &[WarpPoint], jump_threshold: f64) -> Vec<WarpCut> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let bridge_conf = 0.06_f64;
    let offsets: Vec<f64> = pts.iter().map(|p| p.target_time - p.source_time).collect();
    let mut runs: Vec<(f64, f64, f64)> = Vec::new();
    let mut start = 0usize;
    for i in 1..=pts.len() {
        let is_end = i == pts.len();
        let is_bridge_ramp = !is_end
            && pts[i - 1].confidence <= bridge_conf
            && pts[i].confidence <= bridge_conf
            && pts[i].target_time >= pts[i - 1].target_time;
        if is_end || (!is_bridge_ramp && (offsets[i] - offsets[i - 1]).abs() > jump_threshold) {
            let mut seg_offs = offsets[start..i].to_vec();
            seg_offs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mid_off = seg_offs[seg_offs.len() / 2];
            runs.push((pts[start].target_time, pts[i - 1].target_time, mid_off));
            start = i;
        }
    }

    let mut cuts = Vec::with_capacity(runs.len());
    for (idx, &(vs, ve, off)) in runs.iter().enumerate() {
        if idx == 0 {
            cuts.push(WarpCut {
                index: 1,
                vid_start: vs.max(0.0),
                vid_end: ve,
                offset: off,
                jump: 0.0,
                is_initial: true,
            });
        } else {
            let prev_off = runs[idx - 1].2;
            cuts.push(WarpCut {
                index: idx + 1,
                vid_start: vs,
                vid_end: ve,
                offset: off,
                jump: off - prev_off,
                is_initial: false,
            });
        }
    }
    cuts
}

/// Renders a warped 48kHz stereo WAV from `hq_ad_wav_path` into `output_wav_path` using streaming
/// 30-second blocks and zero-allocation Catmull-Rom cubic interpolation + equal-power crossfades!
/// Peak memory is < 35 MB regardless of movie duration (vs. ~12 GB in Python/NumPy).
#[allow(clippy::too_many_arguments)]
pub fn render_warped_wav_streaming<F>(
    hq_ad_wav_path: &Path,
    output_wav_path: &Path,
    plan: &WarpPlan,
    video_duration: f64,
    crossfade_ms: u32,
    cancel_flag: &std::sync::atomic::AtomicBool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f64),
{
    let mut reader = WavStreamReader::open(hq_ad_wav_path)?;
    let sr = reader.layout.sample_rate;
    let sr_f = sr as f64;
    let total_ad_frames = reader.layout.total_frames;
    let total_out_frames = (video_duration * sr_f).round() as u64;

    let mut writer = WavStreamWriter::create(output_wav_path, sr, 2, total_out_frames)?;

    // Precompute inverse PCHIP splines and output video frame intervals for each segment
    struct SegmentRenderSpec {
        inv_spline: PchipSpline,
        out_start: u64,
        out_end: u64,
    }

    let mut specs = Vec::new();
    for (sp, &seg_range) in plan.splines.iter().zip(plan.segment_ranges.iter()) {
        let vid_start = sp.eval(seg_range.0).clamp(0.0, video_duration);
        let vid_end = sp.eval(seg_range.1).clamp(0.0, video_duration);
        if vid_end <= vid_start {
            continue;
        }
        let out_s = ((vid_start * sr_f).ceil() as u64).min(total_out_frames);
        // Exclusive end of this span's output samples. The old `floor(..) + 1` also claimed one
        // extra sample whenever the end fell exactly on a sample boundary, so two touching ranges
        // (e.g. either side of a dropped recap) both wrote that sample, letting one sample of the
        // excluded audio leak into the neighbour. `ceil` ends the range exactly at the boundary.
        let out_e = ((vid_end * sr_f).ceil() as u64).min(total_out_frames);
        if out_e > out_s {
            specs.push(SegmentRenderSpec {
                inv_spline: sp.invert(seg_range),
                out_start: out_s,
                out_end: out_e,
            });
        }
    }

    let block_frames = (sr as usize) * 30; // 30-second streaming output block
    let xf_frames = ((sr as u64) * (crossfade_ms as u64)) / 1000;
    let mut out_block = vec![0.0_f32; block_frames * 2];
    let mut src_cache_buf = Vec::new();

    let mut cur_out_frame = 0u64;
    while cur_out_frame < total_out_frames {
        if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
            drop(writer);
            let _ = std::fs::remove_file(output_wav_path);
            return Err("Cancelled".to_string());
        }
        let take = ((total_out_frames - cur_out_frame) as usize).min(block_frames);
        let block_end_frame = cur_out_frame + (take as u64);
        let slice = &mut out_block[..take * 2];
        slice.fill(0.0);

        for (seg_idx, spec) in specs.iter().enumerate() {
            // Check if this segment overlaps [cur_out_frame, block_end_frame)
            let ov_start = cur_out_frame.max(spec.out_start);
            let ov_end = block_end_frame.min(spec.out_end);
            if ov_end <= ov_start {
                continue;
            }

            // Determine source AD frame range needed for [ov_start, ov_end)
            let t0 = (ov_start as f64) / sr_f;
            let t1 = ((ov_end - 1) as f64) / sr_f;
            let ad_f0 = (spec.inv_spline.eval(t0) * sr_f).floor() as i64;
            let ad_f1 = (spec.inv_spline.eval(t1) * sr_f).ceil() as i64;

            let read_lo = (ad_f0.min(ad_f1) - 4).max(0) as u64;
            let read_hi = ((ad_f0.max(ad_f1) + 6).max(0) as u64).min(total_ad_frames);
            if read_hi <= read_lo + 1 {
                continue;
            }
            let read_count = (read_hi - read_lo) as usize;
            let actual_read =
                reader.read_frames_stereo_f32(read_lo, read_count, &mut src_cache_buf)?;
            if actual_read < 2 {
                continue;
            }

            let max_local_idx = (actual_read - 1) as isize;
            let prev_end = if seg_idx > 0 {
                Some(specs[seg_idx - 1].out_end)
            } else {
                None
            };
            let next_start = if seg_idx + 1 < specs.len() {
                Some(specs[seg_idx + 1].out_start)
            } else {
                None
            };

            for out_f in ov_start..ov_end {
                let t = (out_f as f64) / sr_f;
                let src_pos = (spec.inv_spline.eval(t) * sr_f) - (read_lo as f64);
                let idx = (src_pos.floor() as isize).clamp(0, max_local_idx - 1);
                let u = (src_pos - (idx as f64)).clamp(0.0, 1.0) as f32;
                let u2 = u * u;
                let u3 = u2 * u;

                let i0 = (idx - 1).clamp(0, max_local_idx) as usize;
                let i1 = idx as usize;
                let i2 = (idx + 1).clamp(0, max_local_idx) as usize;
                let i3 = (idx + 2).clamp(0, max_local_idx) as usize;

                // Fused Catmull-Rom cubic interpolation for Left and Right channels
                let mut sample_l = {
                    let p0 = src_cache_buf[i0 * 2];
                    let p1 = src_cache_buf[i1 * 2];
                    let p2 = src_cache_buf[i2 * 2];
                    let p3 = src_cache_buf[i3 * 2];
                    0.5 * (2.0 * p1
                        + (p2 - p0) * u
                        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2
                        + (3.0 * (p1 - p2) + (p3 - p0)) * u3)
                };
                let mut sample_r = {
                    let p0 = src_cache_buf[i0 * 2 + 1];
                    let p1 = src_cache_buf[i1 * 2 + 1];
                    let p2 = src_cache_buf[i2 * 2 + 1];
                    let p3 = src_cache_buf[i3 * 2 + 1];
                    0.5 * (2.0 * p1
                        + (p2 - p0) * u
                        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2
                        + (3.0 * (p1 - p2) + (p3 - p0)) * u3)
                };

                // Apply inter-segment equal-power fade-in / fade-out or 15ms silence edge fades
                let edge_fade = ((sr as u64) * 15 / 1000).max(1);
                let mut gain = 1.0_f32;
                if let Some(pe) = prev_end {
                    if pe > spec.out_start {
                        let overlap = (pe - spec.out_start).min(xf_frames);
                        if overlap > 0 && out_f < spec.out_start + overlap {
                            let phase = ((out_f - spec.out_start) as f32) / (overlap as f32);
                            gain *= (phase * std::f32::consts::FRAC_PI_2).sin();
                        }
                    } else if spec.out_start > 0 && out_f < spec.out_start + edge_fade {
                        let phase = ((out_f - spec.out_start) as f32) / (edge_fade as f32);
                        gain *= phase;
                    }
                } else if spec.out_start > 0 && out_f < spec.out_start + edge_fade {
                    let phase = ((out_f - spec.out_start) as f32) / (edge_fade as f32);
                    gain *= phase;
                }
                if let Some(ns) = next_start {
                    if spec.out_end > ns {
                        let overlap = (spec.out_end - ns).min(xf_frames);
                        if overlap > 0 && out_f >= ns && out_f < ns + overlap {
                            let phase = ((out_f - ns) as f32) / (overlap as f32);
                            gain *= (phase * std::f32::consts::FRAC_PI_2).cos();
                        } else if out_f >= ns + overlap {
                            gain = 0.0;
                        }
                    } else if spec.out_end < total_out_frames
                        && out_f + edge_fade >= spec.out_end
                    {
                        let rem = spec.out_end.saturating_sub(out_f) as f32;
                        gain *= (rem / (edge_fade as f32)).clamp(0.0, 1.0);
                    }
                } else if spec.out_end < total_out_frames && out_f + edge_fade >= spec.out_end {
                    let rem = spec.out_end.saturating_sub(out_f) as f32;
                    gain *= (rem / (edge_fade as f32)).clamp(0.0, 1.0);
                }

                sample_l *= gain;
                sample_r *= gain;

                let local_out = (out_f - cur_out_frame) as usize;
                slice[local_out * 2] += sample_l;
                slice[local_out * 2 + 1] += sample_r;
            }
        }

        writer.write_interleaved_f32(slice)?;
        cur_out_frame = block_end_frame;
        if total_out_frames > 0 {
            on_progress((cur_out_frame as f64) / (total_out_frames as f64));
        }
    }

    writer.finalize()?;
    on_progress(1.0);
    Ok(())
}
