//! Tempo-synced delay with filtered, softly saturating feedback and optional ping-pong.
//! The dry signal is untouched; `mix` sets the echo level (a send, not a crossfade).

use crate::audio::Stereo;
use crate::config::DelayConfig;
use crate::dsp::biquad::{Biquad, BUTTERWORTH_Q};

/// Seconds until the echoes decay below -60 dB.
pub fn tail_seconds(cfg: &DelayConfig, bpm: f32) -> f32 {
    let time = cfg.division.max(0.0625) * 60.0 / bpm.max(20.0);
    let fb = cfg.feedback.clamp(0.0, 0.95).max(0.01);
    let repeats = (-3.0 / fb.log10()).ceil().max(1.0);
    (time * (repeats + 1.0)).min(12.0)
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &DelayConfig, bpm: f32) {
    let mix = cfg.mix.clamp(0.0, 1.0);
    if mix < 1e-3 {
        return;
    }
    let delay = ((cfg.division.clamp(0.0625, 4.0) * 60.0 / bpm.max(20.0)) * sr as f32).round().max(1.0) as usize;
    let fb = cfg.feedback.clamp(0.0, 0.95);
    let tone = cfg.tone.clamp(500.0, 20_000.0) as f64;
    let mut line_l = vec![0.0f32; delay];
    let mut line_r = vec![0.0f32; delay];
    let mut filt = [
        (Biquad::highpass(sr, 160.0, BUTTERWORTH_Q), Biquad::lowpass(sr, tone, BUTTERWORTH_Q)),
        (Biquad::highpass(sr, 160.0, BUTTERWORTH_Q), Biquad::lowpass(sr, tone, BUTTERWORTH_Q)),
    ];
    let mut pos = 0usize;
    for i in 0..st.len() {
        let (dl, dr) = (line_l[pos], line_r[pos]);
        let (in_l, in_r) = if cfg.pingpong {
            // Mono input enters the left line; each line feeds the other.
            (0.5 * (st.l[i] + st.r[i]) + dr * fb, dl * fb)
        } else {
            (st.l[i] + dl * fb, st.r[i] + dr * fb)
        };
        let mut shape = |x: f32, k: usize| -> f32 {
            let (hp, lp) = &mut filt[k];
            let y = lp.tick(hp.tick(x));
            // Gentle saturation keeps runaway feedback musical.
            y.tanh()
        };
        line_l[pos] = shape(in_l, 0);
        line_r[pos] = shape(in_r, 1);
        pos = (pos + 1) % delay;
        st.l[i] += dl * mix;
        st.r[i] += dr * mix;
    }
}
