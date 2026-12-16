//! ITU-R BS.1770 integrated loudness (gated, K-weighted) and 4x true peak.

use super::biquad::Biquad;
use super::resample::kaiser;
use crate::audio::{gain_to_db, Stereo};
use std::sync::OnceLock;

pub const SILENCE_LUFS: f32 = -100.0;

/// K-weighting: the BS.1770 head shelf + RLB highpass, re-derived for any
/// sample rate with the bilinear-transform formulas used by libebur128
/// (they reproduce the standard's published 48 kHz coefficients).
fn k_weighting(sr: u32) -> [Biquad; 2] {
    let pi = std::f64::consts::PI;
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (pi * f0 / sr as f64).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad::from_coeffs(
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    );
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (pi * f0 / sr as f64).tan();
    let a0 = 1.0 + k / q + k * k;
    let highpass = Biquad::from_coeffs(1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0);
    [shelf, highpass]
}

/// Integrated loudness in LUFS, with the absolute (-70) and relative (-10 LU) gates.
pub fn integrated_lufs(st: &Stereo, sr: u32) -> f32 {
    let n = st.len();
    let block = (0.4 * sr as f64) as usize;
    let step = (0.1 * sr as f64) as usize;
    if n < block || block == 0 {
        return SILENCE_LUFS;
    }

    // K-weighted squared samples, summed over channels, as a prefix sum.
    let mut prefix = vec![0.0f64; n + 1];
    let mut filters = [k_weighting(sr), k_weighting(sr)];
    let chans = [&st.l, &st.r];
    let mut sq = vec![0.0f64; n];
    for (c, ch) in chans.iter().enumerate() {
        let [a, b] = &mut filters[c];
        for (i, &x) in ch.iter().enumerate() {
            let y = b.tick(a.tick(x)) as f64;
            sq[i] += y * y;
        }
    }
    for i in 0..n {
        prefix[i + 1] = prefix[i] + sq[i];
    }

    let mut blocks = Vec::new();
    let mut s = 0;
    while s + block <= n {
        let z = (prefix[s + block] - prefix[s]) / block as f64;
        blocks.push(z);
        s += step;
    }

    let to_lufs = |z: f64| -0.691 + 10.0 * z.max(1e-30).log10();
    let abs_gated: Vec<f64> = blocks.into_iter().filter(|&z| to_lufs(z) > -70.0).collect();
    if abs_gated.is_empty() {
        return SILENCE_LUFS;
    }
    let mean_abs = abs_gated.iter().sum::<f64>() / abs_gated.len() as f64;
    let rel_threshold = to_lufs(mean_abs) - 10.0;
    let rel: Vec<f64> = abs_gated.into_iter().filter(|&z| to_lufs(z) > rel_threshold).collect();
    if rel.is_empty() {
        return SILENCE_LUFS;
    }
    to_lufs(rel.iter().sum::<f64>() / rel.len() as f64) as f32
}

const TP_PHASES: usize = 4;
const TP_HALF: usize = 8;

/// Polyphase interpolation filters for the 3 inter-sample positions (1/4, 2/4, 3/4).
fn tp_filters() -> &'static [[f32; 2 * TP_HALF]; TP_PHASES - 1] {
    static F: OnceLock<[[f32; 2 * TP_HALF]; TP_PHASES - 1]> = OnceLock::new();
    F.get_or_init(|| {
        let mut f = [[0.0f32; 2 * TP_HALF]; TP_PHASES - 1];
        for (p, taps) in f.iter_mut().enumerate() {
            let frac = (p + 1) as f64 / TP_PHASES as f64;
            for (k, t) in taps.iter_mut().enumerate() {
                // tap k multiplies x[i + k - TP_HALF + 1]
                let d = (k as f64 - TP_HALF as f64 + 1.0) - frac;
                let sinc = (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d);
                *t = (sinc * kaiser(d / (TP_HALF as f64 + 1.0), 6.0)) as f32;
            }
        }
        f
    })
}

/// Per-sample true-peak envelope: the max of |x[i]| and the interpolated
/// values between i and i+1, over both channels.
pub fn true_peak_envelope(st: &Stereo) -> Vec<f32> {
    let n = st.len();
    let f = tp_filters();
    let mut env = vec![0.0f32; n];
    for ch in [&st.l, &st.r] {
        for i in 0..n {
            let mut m = ch[i].abs();
            if i + TP_HALF < n && i + 1 >= TP_HALF {
                let base = i + 1 - TP_HALF;
                let window = &ch[base..base + 2 * TP_HALF];
                for taps in f.iter() {
                    m = m.max(super::dot(taps, window).abs());
                }
            }
            if m > env[i] {
                env[i] = m;
            }
        }
    }
    env
}

pub fn true_peak_db(st: &Stereo) -> f32 {
    let peak = true_peak_envelope(st).into_iter().fold(0.0f32, f32::max);
    gain_to_db(peak)
}
