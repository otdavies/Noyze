//! Tempo and pitch: a stereo-linked, phase-locked vocoder plus band-limited resampling.
//!
//! Time stretch (Laroche-Dolson identity phase locking):
//! - phases propagate only at spectral peaks; every other bin keeps its phase
//!   offset relative to its peak, which removes most "phasiness";
//! - the phase rotation is computed once from the mid signal and applied to
//!   both channels, so the stereo image (inter-channel phase) is preserved;
//! - on percussive frames, phases above ~150 Hz are reset to the analysis
//!   phases so drums stay sharp instead of smeared.
//!
//! Pitch is stretch-then-resample, done as a single stretch pass and a single
//! resample pass whatever combination of tempo and pitch is requested.

use crate::audio::Stereo;
use crate::config::{PitchConfig, TempoConfig, TempoMode};
use crate::dsp::fft::{hann, RealFft, C32};
use crate::dsp::resample::resample_pair;
use std::f32::consts::PI;

/// How the requested tempo/pitch maps onto the two engines.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// Vocoder time factor (output / input length).
    pub stretch: f64,
    /// Resampler read speed (> 1 raises pitch and shortens).
    pub speed: f64,
    /// Overall tempo ratio (target / source).
    pub tempo: f64,
}

impl Plan {
    pub fn new(tempo: Option<&TempoConfig>, pitch: Option<&PitchConfig>) -> Self {
        let ratio = tempo.map(|t| t.ratio.clamp(0.25, 4.0) as f64).unwrap_or(1.0);
        let tape = tempo.map(|t| t.mode == TempoMode::Tape).unwrap_or(false);
        let semis = pitch.map(|p| p.semitones as f64 + p.cents as f64 / 100.0).unwrap_or(0.0);
        let p = 2f64.powf(semis.clamp(-24.0, 24.0) / 12.0);
        if tape {
            // Varispeed carries the tempo; the vocoder only handles extra pitch.
            Self { stretch: p, speed: ratio * p, tempo: ratio }
        } else {
            Self { stretch: p / ratio, speed: p, tempo: ratio }
        }
    }

    pub fn is_identity(&self) -> bool {
        (self.stretch - 1.0).abs() < 1e-6 && (self.speed - 1.0).abs() < 1e-9
    }

    /// Output length for an input of `n` samples.
    pub fn output_len(&self, n: usize) -> usize {
        ((n as f64) / self.tempo).round() as usize
    }
}

pub fn process(st: &Stereo, sr: u32, plan: &Plan) -> Stereo {
    if plan.is_identity() || st.is_empty() {
        return st.clone();
    }
    let target = plan.output_len(st.len());
    let stretched = if (plan.stretch - 1.0).abs() < 1e-6 { st.clone() } else { stretch(st, sr, plan.stretch) };
    if (plan.speed - 1.0).abs() < 1e-9 {
        let mut out = stretched;
        out.resize(target);
        return out;
    }
    let (l, r) = resample_pair(&stretched.l, &stretched.r, plan.speed, target);
    Stereo { l, r }
}

#[inline]
fn wrap(x: f32) -> f32 {
    let two_pi = 2.0 * PI;
    x - two_pi * ((x + PI) / two_pi).floor()
}

#[inline]
fn unit(c: C32) -> C32 {
    let m = c.norm();
    if m > 1e-12 {
        c / m
    } else {
        C32::new(1.0, 0.0)
    }
}

fn stretch(st: &Stereo, sr: u32, factor: f64) -> Stereo {
    let n = if sr > 64_000 { 8192 } else { 4096 };
    let hs = n / 4;
    let half = n / 2;
    let bins = n / 2 + 1;
    let in_len = st.len();
    let out_len = (in_len as f64 * factor).round() as usize;
    let win = hann(n);
    let reset_bin = ((150.0 * n as f32 / sr as f32) as usize).max(1);

    let mut fft = RealFft::new(n);
    let mut tl = vec![0.0f32; n];
    let mut tr = vec![0.0f32; n];
    let mut xl = vec![C32::new(0.0, 0.0); bins];
    let mut xr = vec![C32::new(0.0, 0.0); bins];
    let mut mag = vec![0.0f32; bins];
    let mut prev_mag = vec![0.0f32; bins];
    // Unit phasors of the mid spectrum (analysis) and of the synthesised spectrum.
    let mut u = vec![C32::new(1.0, 0.0); bins];
    let mut prev_u = vec![C32::new(1.0, 0.0); bins];
    let mut z = vec![C32::new(1.0, 0.0); bins];
    let mut rot = vec![C32::new(1.0, 0.0); bins];
    let mut peaks: Vec<usize> = Vec::with_capacity(bins / 4);
    let omega: Vec<f32> = (0..bins).map(|k| 2.0 * PI * k as f32 / n as f32).collect();

    // Output is accumulated with a half-frame offset: frame t is centred at t*hs.
    let mut acc_l = vec![0.0f32; out_len + n + hs];
    let mut acc_r = vec![0.0f32; out_len + n + hs];
    let mut norm = vec![0.0f32; out_len + n + hs];
    let frames = (out_len + half) / hs + 2;
    let scale = 1.0 / n as f32;
    let mut prev_center: isize = 0;
    let mut was_transient = false;

    for t in 0..frames {
        let center = ((t * hs) as f64 / factor).round() as isize;
        let start = center - half as isize;
        for i in 0..n {
            let p = start + i as isize;
            let (a, b) = if p >= 0 && (p as usize) < in_len {
                (st.l[p as usize], st.r[p as usize])
            } else {
                (0.0, 0.0)
            };
            tl[i] = a * win[i];
            tr[i] = b * win[i];
        }
        fft.forward(&mut tl, &mut xl);
        fft.forward(&mut tr, &mut xr);

        let mut max_mag = 0.0f32;
        for k in 0..bins {
            let m = xl[k] + xr[k];
            let mm = m.norm();
            mag[k] = mm;
            // Fully anti-phase bins have no mid; follow the left channel there.
            u[k] = if mm > 1e-9 { m / mm } else { unit(xl[k]) };
            max_mag = max_mag.max(mm);
        }

        // Percussive frame: many bins jumped by more than 3 dB.
        let floor = max_mag * 1e-3;
        let mut rising = 0usize;
        let mut counted = 0usize;
        for k in reset_bin..bins {
            if mag[k] > floor {
                counted += 1;
                if mag[k] * mag[k] > 2.0 * prev_mag[k] * prev_mag[k] {
                    rising += 1;
                }
            }
        }
        let transient = t > 0 && counted > 8 && (rising as f32) > 0.4 * counted as f32 && !was_transient;
        was_transient = transient;

        if t == 0 {
            rot.iter_mut().for_each(|r| *r = C32::new(1.0, 0.0));
        } else {
            let ha = (center - prev_center) as f32;
            peaks.clear();
            for k in 2..bins - 2 {
                let m = mag[k];
                if m > floor && m > mag[k - 1] && m >= mag[k + 1] && m > mag[k - 2] && m >= mag[k + 2] {
                    peaks.push(k);
                }
            }
            // Peaks: propagate the synthesis phase at the measured instantaneous frequency.
            // Every other bin takes its peak's rotation (identity phase locking).
            let peak_rot = |p: usize| -> C32 {
                let d = u[p] * prev_u[p].conj();
                let dphi = wrap(d.im.atan2(d.re) - omega[p] * ha);
                let inst = if ha > 0.0 { omega[p] + dphi / ha } else { omega[p] };
                let (s, c) = (inst * hs as f32).sin_cos();
                let zp = unit(z[p] * C32::new(c, s));
                zp * u[p].conj()
            };
            if peaks.is_empty() {
                // Nothing tonal (silence): restart phases from the analysis.
                rot.iter_mut().for_each(|r| *r = C32::new(1.0, 0.0));
            } else {
                let rots: Vec<C32> = peaks.iter().map(|&p| peak_rot(p)).collect();
                let mut pi = 0;
                for k in 0..bins {
                    while pi + 1 < peaks.len() && k > (peaks[pi] + peaks[pi + 1]) / 2 {
                        pi += 1;
                    }
                    rot[k] = rots[pi];
                }
            }
            if transient {
                // Phase reset keeps drum attacks sharp; the bass keeps its continuity.
                rot[reset_bin..].iter_mut().for_each(|r| *r = C32::new(1.0, 0.0));
            }
        }

        for k in 0..bins {
            let r = rot[k];
            xl[k] *= r;
            xr[k] *= r;
            z[k] = r * u[k];
        }
        fft.inverse(&mut xl, &mut tl);
        fft.inverse(&mut xr, &mut tr);

        let out_start = t * hs; // in the half-frame-offset accumulator
        for i in 0..n {
            let o = out_start + i;
            if o >= acc_l.len() {
                break;
            }
            let w = win[i];
            acc_l[o] += tl[i] * w * scale;
            acc_r[o] += tr[i] * w * scale;
            norm[o] += w * w;
        }

        std::mem::swap(&mut prev_u, &mut u);
        std::mem::swap(&mut prev_mag, &mut mag);
        prev_center = center;
    }

    let steady = 1.5f32; // sum of hann^2 at 75% overlap
    let mut out = Stereo::zeros(out_len);
    for i in 0..out_len {
        let o = i + half;
        let g = 1.0 / norm[o].max(steady * 0.1);
        out.l[i] = acc_l[o] * g;
        out.r[i] = acc_r[o] * g;
    }
    out
}
