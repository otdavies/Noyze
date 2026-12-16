//! Reference match: moves the source's long-term tonal balance toward a reference track.
//!
//! Both average spectra are measured (Welch, mid signal), their ratio is smoothed
//! to 1/3 octave, level-neutralised, limited to ±9 dB and applied with a
//! linear-phase FIR, identically on both channels.

use crate::audio::Stereo;
use crate::config::MatchConfig;
use crate::dsp::fft::{convolve_aligned, hann, RealFft, C32};

const N: usize = 8192;

fn average_power(x: &[f32]) -> Vec<f64> {
    let bins = N / 2 + 1;
    let win = hann(N);
    let mut fft = RealFft::new(N);
    let mut buf = vec![0.0f32; N];
    let mut spec = vec![C32::new(0.0, 0.0); bins];
    let mut acc = vec![0.0f64; bins];
    let hop = N / 2;
    let mut frames = 0;
    let mut s = 0;
    while s + N <= x.len() {
        for i in 0..N {
            buf[i] = x[s + i] * win[i];
        }
        fft.forward(&mut buf, &mut spec);
        for (a, c) in acc.iter_mut().zip(&spec) {
            *a += c.norm_sqr() as f64;
        }
        frames += 1;
        s += hop;
    }
    if frames > 0 {
        acc.iter_mut().for_each(|a| *a /= frames as f64);
    }
    acc
}

fn third_octave_smooth(p: &[f64]) -> Vec<f64> {
    let mut prefix = vec![0.0f64; p.len() + 1];
    for i in 0..p.len() {
        prefix[i + 1] = prefix[i] + p[i];
    }
    let k = 2f64.powf(1.0 / 6.0);
    (0..p.len())
        .map(|i| {
            let lo = ((i as f64 / k).floor() as usize).min(i);
            let hi = ((i as f64 * k).ceil() as usize + 1).clamp(i + 1, p.len());
            (prefix[hi] - prefix[lo]) / (hi - lo) as f64
        })
        .collect()
}

/// Correction curve in dB per bin (before `amount`).
fn correction_db(src: &[f32], reference: &[f32], sr: u32) -> Option<Vec<f64>> {
    if src.len() < N || reference.len() < N {
        return None;
    }
    let ps = third_octave_smooth(&average_power(src));
    let pr = third_octave_smooth(&average_power(reference));
    let bin_hz = sr as f64 / N as f64;
    let mut db: Vec<f64> = ps
        .iter()
        .zip(&pr)
        .map(|(&s, &r)| 10.0 * ((r + 1e-18) / (s + 1e-18)).log10())
        .collect();

    // Neutralise the overall level difference (weighted over the musical range).
    let (mut sum, mut wsum) = (0.0, 0.0);
    for (i, &d) in db.iter().enumerate() {
        let f = i as f64 * bin_hz;
        if (60.0..12_000.0).contains(&f) {
            let w = 1.0 / (f / 1000.0).max(0.1).sqrt();
            sum += d * w;
            wsum += w;
        }
    }
    let mean = if wsum > 0.0 { sum / wsum } else { 0.0 };
    for (i, d) in db.iter_mut().enumerate() {
        let f = i as f64 * bin_hz;
        // Never chase rumble or the ultrasonic band.
        let fade = if f < 25.0 {
            0.0
        } else if f < 40.0 {
            (f - 25.0) / 15.0
        } else if f > 18_000.0 {
            0.0
        } else if f > 15_000.0 {
            (18_000.0 - f) / 3000.0
        } else {
            1.0
        };
        *d = ((*d - mean) * fade).clamp(-9.0, 9.0);
    }
    Some(db)
}

pub fn process(st: &Stereo, reference: &Stereo, sr: u32, cfg: &MatchConfig) -> Stereo {
    let amount = cfg.amount.clamp(0.0, 1.0) as f64;
    let Some(db) = correction_db(&st.mid(), &reference.mid(), sr) else {
        return st.clone();
    };
    if amount < 1e-3 {
        return st.clone();
    }

    // Zero-phase magnitude response -> centred, windowed linear-phase FIR.
    let bins = N / 2 + 1;
    let mut spec: Vec<C32> = db
        .iter()
        .map(|d| C32::new(10f64.powf(d * amount / 20.0) as f32, 0.0))
        .collect();
    spec.resize(bins, C32::new(1.0, 0.0));
    let mut fft = RealFft::new(N);
    let mut impulse = vec![0.0f32; N];
    fft.inverse(&mut spec, &mut impulse);
    let win = hann(N);
    let half = N / 2;
    let h: Vec<f32> = (0..N).map(|i| impulse[(i + half) % N] / N as f32 * win[i]).collect();

    Stereo { l: convolve_aligned(&st.l, &h, half), r: convolve_aligned(&st.r, &h, half) }
}
