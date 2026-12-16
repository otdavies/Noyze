//! Sub: synthesises an octave-down sub-bass that follows the bass line.
//!
//! The bass band (LR4 lowpass) drives a flip-flop that toggles on every
//! positive-going zero crossing (with hysteresis), giving a square wave one
//! octave down. Shaped by the bass envelope and lowpassed, it becomes a clean
//! sine-like sub. It is generated from the mid, so the sub is mono.

use crate::audio::{one_pole_coeff, Stereo};
use crate::config::SubConfig;
use crate::dsp::biquad::{Biquad, Chain};

pub fn process(st: &mut Stereo, sr: u32, cfg: &SubConfig) {
    let amount = cfg.amount.clamp(0.0, 1.0);
    if amount < 1e-3 {
        return;
    }
    let freq = cfg.freq.clamp(40.0, 250.0) as f64;
    let mut band = Chain::lr4_lowpass(sr, freq);
    let mut smooth = Chain::lr4_lowpass(sr, freq * 0.5);
    smooth.push(Biquad::highpass(sr, 22.0, 0.7071));
    let att = one_pole_coeff(4.0, sr);
    let rel = one_pole_coeff(80.0, sr);

    let mut env = 0.0f32;
    let mut state = 1.0f32;
    let mut armed = true;
    let mut prev = 0.0f32;
    let gain = amount * 1.6;
    for i in 0..st.len() {
        let x = 0.5 * (st.l[i] + st.r[i]);
        let b = band.tick(x);
        let a = b.abs();
        env = if a > env { att * env + (1.0 - att) * a } else { rel * env + (1.0 - rel) * a };
        let hyst = env * 0.1;
        if armed && prev <= 0.0 && b > hyst {
            state = -state;
            armed = false;
        } else if b < -hyst {
            armed = true;
        }
        prev = b;
        let sub = smooth.tick(state * env) * gain;
        st.l[i] += sub;
        st.r[i] += sub;
    }
}
