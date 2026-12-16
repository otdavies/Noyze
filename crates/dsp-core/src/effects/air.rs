//! Air: a harmonic exciter that adds only new harmonics above a corner.
//!
//! The band above `freq` is normalised by its own envelope, then Chebyshev
//! polynomials synthesise exact 2nd (T2, even/sweet) and 3rd (T3, odd/bright)
//! harmonics for each partial. The result is re-scaled by the envelope,
//! highpassed again and added; the dry band itself is never boosted.

use crate::audio::{one_pole_coeff, Stereo};
use crate::config::AirConfig;
use crate::dsp::biquad::Chain;

pub fn process(st: &mut Stereo, sr: u32, cfg: &AirConfig) {
    let amount = cfg.amount.clamp(0.0, 1.0);
    if amount < 1e-3 {
        return;
    }
    let freq = (cfg.freq as f64).clamp(800.0, sr as f64 * 0.4);
    let color = cfg.color.clamp(0.0, 1.0);
    let att = one_pole_coeff(0.5, sr);
    let rel = one_pole_coeff(40.0, sr);
    let gain = amount * 0.6;
    for ch in st.channels_mut() {
        let mut band = Chain::lr4_highpass(sr, freq);
        let mut post = Chain::lr4_highpass(sr, freq);
        let mut env = 0.0f32;
        for x in ch.iter_mut() {
            let b = band.tick(*x);
            let a = b.abs();
            env = if a > env { att * env + (1.0 - att) * a } else { rel * env + (1.0 - rel) * a };
            let n = (b / (env + 1e-9)).clamp(-1.0, 1.0);
            let t2 = 2.0 * n * n - 1.0;
            let t3 = (4.0 * n * n - 3.0) * n;
            let harmonics = ((1.0 - color) * t2 + color * t3) * env;
            *x += post.tick(harmonics) * gain;
        }
    }
}
