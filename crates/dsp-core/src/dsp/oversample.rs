//! Zero-phase 2x halfband up/downsampling for nonlinear stages.
//! Offline full-buffer processing lets the FIR be symmetric with no latency.
//!
//! `Halfband::Steep` guards the audio band (first 2x stage); `Halfband::Wide`
//! is enough for a second stage, whose images sit far above the audio band.

use super::dot;
use super::resample::kaiser;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub enum Halfband {
    Steep,
    Wide,
}

impl Halfband {
    fn taps(self) -> &'static [f32] {
        static STEEP: OnceLock<Vec<f32>> = OnceLock::new();
        static WIDE: OnceLock<Vec<f32>> = OnceLock::new();
        match self {
            Halfband::Steep => STEEP.get_or_init(|| design(24)),
            Halfband::Wide => WIDE.get_or_init(|| design(6)),
        }
    }

    /// The same taps in reverse order, for forward-running dot products.
    fn reversed(self) -> &'static [f32] {
        static STEEP: OnceLock<Vec<f32>> = OnceLock::new();
        static WIDE: OnceLock<Vec<f32>> = OnceLock::new();
        let rev = |b: Halfband| b.taps().iter().rev().copied().collect();
        match self {
            Halfband::Steep => STEEP.get_or_init(|| rev(Halfband::Steep)),
            Halfband::Wide => WIDE.get_or_init(|| rev(Halfband::Wide)),
        }
    }
}

/// Odd-offset taps of a Kaiser halfband lowpass: h(±1), h(±3), ... h(±(2*taps-1)).
fn design(taps: usize) -> Vec<f32> {
    let span = (2 * taps) as f64;
    let mut h = vec![0.0f32; taps];
    let mut sum = 0.0;
    for (k, tap) in h.iter_mut().enumerate() {
        let d = (2 * k + 1) as f64;
        let x = std::f64::consts::FRAC_PI_2 * d;
        let v = 0.5 * x.sin() / x * kaiser(d / span, 8.0);
        *tap = v as f32;
        sum += v;
    }
    // Halfband DC condition: centre 0.5 + 2 * sum(odd taps) = 1.
    let fix = 0.25 / sum;
    for tap in h.iter_mut() {
        *tap = (*tap as f64 * fix) as f32;
    }
    h
}

#[inline]
fn at(x: &[f32], i: isize) -> f32 {
    if i >= 0 && (i as usize) < x.len() {
        x[i as usize]
    } else {
        0.0
    }
}

/// Returns 2 * x.len() samples; even outputs are the input, odd outputs interpolate.
pub fn up2(x: &[f32], band: Halfband) -> Vec<f32> {
    let h = band.taps();
    let hr = band.reversed();
    let taps = h.len();
    let n = x.len();
    let mut y = vec![0.0f32; 2 * n];
    for i in 0..n {
        y[2 * i] = x[i];
        let mut acc = 0.0f32;
        let ii = i as isize;
        if i + 1 >= taps && i + taps < n {
            // sum_k h[k] * x[i-k]  +  sum_k h[k] * x[i+1+k]
            acc = dot(hr, &x[i + 1 - taps..=i]) + dot(h, &x[i + 1..i + 1 + taps]);
        } else {
            for (k, &c) in h.iter().enumerate() {
                acc += c * (at(x, ii - k as isize) + at(x, ii + 1 + k as isize));
            }
        }
        y[2 * i + 1] = 2.0 * acc;
    }
    y
}

/// Lowpasses at the original Nyquist and keeps even samples: returns y.len() / 2 samples.
pub fn down2(y: &[f32], band: Halfband) -> Vec<f32> {
    let h = band.taps();
    let hr = band.reversed();
    let taps = h.len();
    let n = y.len() / 2;
    // Odd samples o[m] = y[2m + 1]: y[2i - (2k+1)] = o[i-1-k] and y[2i + (2k+1)] = o[i+k].
    let odd: Vec<f32> = (0..n).map(|m| y.get(2 * m + 1).copied().unwrap_or(0.0)).collect();
    let mut x = vec![0.0f32; n];
    for i in 0..n {
        let mut acc = 0.5 * y[2 * i];
        if i >= taps && i + taps <= n {
            acc += dot(hr, &odd[i - taps..i]) + dot(h, &odd[i..i + taps]);
        } else {
            for (k, &t) in h.iter().enumerate() {
                let a = if i >= k + 1 { odd[i - 1 - k] } else { 0.0 };
                let b = odd.get(i + k).copied().unwrap_or(0.0);
                acc += t * (a + b);
            }
        }
        x[i] = acc;
    }
    x
}
