//! Master: loudness normalisation (BS.1770) into a lookahead true-peak limiter.
//!
//! Limiter: per-sample gain targets from the 4x true-peak envelope, a sliding
//! minimum over the lookahead window, a release stage, then a box filter of
//! the same length. Every gain value is therefore at or below the target for
//! the whole window around it, so peaks never pass the ceiling.

use crate::audio::{db_to_gain, gain_to_db, one_pole_coeff, Stereo};
use crate::config::MasterConfig;
use crate::dsp::loudness::{integrated_lufs, true_peak_db, true_peak_envelope, SILENCE_LUFS};
use std::collections::VecDeque;

/// Final level stage outcome, measured on the delivered audio.
pub struct MasterResult {
    pub gain_reduction_db: f32,
    pub lufs: f32,
    pub true_peak_db: f32,
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &MasterConfig, source_lufs: f32) -> MasterResult {
    let ceiling = db_to_gain(cfg.ceiling.clamp(-12.0, 0.0));
    let target = if cfg.match_source { source_lufs } else { cfg.target.clamp(-30.0, -4.0) };
    let lufs = integrated_lufs(st, sr);
    if lufs <= SILENCE_LUFS + 1.0 || target <= SILENCE_LUFS + 1.0 {
        return protect(st, sr, ceiling);
    }
    // Limiting lowers loudness, so the drive into the limiter is refined until the
    // limited result lands on target (converges in 2-4 passes).
    let mut drive_db = (target - lufs).clamp(-30.0, 30.0);
    let mut best: Option<(Stereo, MasterResult)> = None;
    for _ in 0..5 {
        let mut pass = st.clone();
        pass.scale(db_to_gain(drive_db));
        let (gr, tp) = limit(&mut pass, sr, ceiling);
        let out_lufs = integrated_lufs(&pass, sr);
        let err = target - out_lufs;
        best = Some((pass, MasterResult { gain_reduction_db: gr, lufs: out_lufs, true_peak_db: tp }));
        if err.abs() < 0.1 || drive_db >= 30.0 {
            break;
        }
        drive_db = (drive_db + err).min(30.0);
    }
    let (out, result) = best.expect("at least one pass");
    *st = out;
    result
}

/// Leaves level alone but guarantees nothing exceeds `ceiling` (used when Master is off).
pub fn protect(st: &mut Stereo, sr: u32, ceiling: f32) -> MasterResult {
    let (gr, tp) = limit(st, sr, ceiling);
    MasterResult { gain_reduction_db: gr, lufs: integrated_lufs(st, sr), true_peak_db: tp }
}

/// Lookahead true-peak limiter; returns (largest gain reduction, resulting true peak) in dB.
fn limit(st: &mut Stereo, sr: u32, ceiling: f32) -> (f32, f32) {
    let n = st.len();
    if n == 0 {
        return (0.0, SILENCE_LUFS);
    }
    let env = true_peak_envelope(st);
    let peak = env.iter().fold(0.0f32, |m, &p| m.max(p));
    if peak <= ceiling {
        return (0.0, gain_to_db(peak));
    }
    let look = ((sr as f32 * 0.003) as usize).max(4);
    let target: Vec<f32> = env.iter().map(|&p| if p > ceiling { ceiling / p } else { 1.0 }).collect();

    // Sliding minimum over [i, i + look).
    let mut held = vec![1.0f32; n];
    let mut dq: VecDeque<usize> = VecDeque::new();
    for j in (0..n).rev() {
        while let Some(&b) = dq.back() {
            if target[b] >= target[j] {
                dq.pop_back();
            } else {
                break;
            }
        }
        dq.push_back(j);
        while let Some(&f) = dq.front() {
            if f >= j + look {
                dq.pop_front();
            } else {
                break;
            }
        }
        held[j] = target[*dq.front().unwrap()];
    }

    // Release: fall instantly, recover smoothly (program-dependent: slower after deep GR).
    let fast = one_pole_coeff(60.0, sr);
    let slow = one_pole_coeff(400.0, sr);
    let mut g = 1.0f32;
    let mut avg = 1.0f32;
    for h in held.iter_mut() {
        if *h < g {
            g = *h;
        } else {
            let c = if avg < 0.7 { slow } else { fast };
            g = (*h + (g - *h) * c).min(*h);
        }
        avg = 0.9995 * avg + 0.0005 * g;
        *h = g;
    }

    // Box filter of the lookahead length: mean of the last `look` held values.
    // Each of those values covers sample i in its window, so the mean stays <= target[i].
    // History before the start is padded with held[0], which covers the first window.
    let pad = held[0] as f64;
    let mut sum = pad * look as f64;
    let mut min_g = 1.0f32;
    let mut smoothed = vec![1.0f32; n];
    for i in 0..n {
        sum += held[i] as f64 - if i >= look { held[i - look] as f64 } else { pad };
        let v = (sum / look as f64) as f32;
        smoothed[i] = v;
        min_g = min_g.min(v);
    }
    for i in 0..n {
        st.l[i] *= smoothed[i];
        st.r[i] *= smoothed[i];
    }

    // Safety trim for any residual overshoot from interpolation error.
    let mut tp = db_to_gain(true_peak_db(st));
    if tp > ceiling {
        st.scale(ceiling / tp);
        min_g *= ceiling / tp;
        tp = ceiling;
    }
    (gain_to_db(min_g), gain_to_db(tp))
}
