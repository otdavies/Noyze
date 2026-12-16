//! Glue: a stereo-linked bus compressor.
//!
//! Soft-knee gain computer, attack/release smoothing in the dB domain, a
//! 90 Hz sidechain highpass so the kick does not pump the mix, automatic
//! energy-matched makeup and a parallel mix.

use crate::audio::{energy_match_gain, fast_db_to_gain, fast_gain_to_db, one_pole_coeff, Stereo};
use crate::config::GlueConfig;
use crate::dsp::biquad::{Biquad, BUTTERWORTH_Q};

pub fn process(st: &mut Stereo, sr: u32, cfg: &GlueConfig) {
    let mix = cfg.mix.clamp(0.0, 1.0);
    let ratio = cfg.ratio.clamp(1.0, 20.0);
    if mix < 1e-3 || ratio <= 1.001 {
        return;
    }
    let threshold = cfg.threshold.clamp(-60.0, 0.0);
    let knee = 6.0f32;
    let att = one_pole_coeff(cfg.attack.clamp(0.05, 200.0), sr);
    let rel = one_pole_coeff(cfg.release.clamp(5.0, 3000.0), sr);
    let mut hp_l = Biquad::highpass(sr, 90.0, BUTTERWORTH_Q);
    let mut hp_r = Biquad::highpass(sr, 90.0, BUTTERWORTH_Q);

    let n = st.len();
    let mut wet = Stereo::zeros(n);
    let mut gr = 0.0f32;
    for i in 0..n {
        let level = fast_gain_to_db(hp_l.tick(st.l[i]).abs().max(hp_r.tick(st.r[i]).abs()));
        let over = level - threshold;
        let target = if over <= -knee / 2.0 {
            0.0
        } else if over >= knee / 2.0 {
            over * (1.0 / ratio - 1.0)
        } else {
            let k = over + knee / 2.0;
            (1.0 / ratio - 1.0) * k * k / (2.0 * knee)
        };
        // target is <= 0; falling faster than current = attack.
        let c = if target < gr { att } else { rel };
        gr = c * gr + (1.0 - c) * target;
        let g = fast_db_to_gain(gr);
        wet.l[i] = st.l[i] * g;
        wet.r[i] = st.r[i] * g;
    }
    wet.scale(energy_match_gain(st.mean_square(), wet.mean_square()));
    for i in 0..n {
        st.l[i] += (wet.l[i] - st.l[i]) * mix;
        st.r[i] += (wet.r[i] - st.r[i]) * mix;
    }
}
