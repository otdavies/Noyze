//! Tone EQ: low cut, low shelf, mid bell, high shelf, high cut.

use crate::audio::Stereo;
use crate::config::EqConfig;
use crate::dsp::biquad::{Biquad, Chain, BUTTERWORTH_Q};

fn chain(sr: u32, c: &EqConfig) -> Chain {
    let mut ch = Chain::default();
    let nyq = sr as f32 * 0.5;
    if c.low_cut > 20.5 {
        ch.push(Biquad::highpass(sr, c.low_cut as f64, BUTTERWORTH_Q));
    }
    if c.low_gain.abs() > 0.05 {
        ch.push(Biquad::low_shelf(sr, c.low_freq as f64, BUTTERWORTH_Q, c.low_gain as f64));
    }
    if c.mid_gain.abs() > 0.05 {
        ch.push(Biquad::peak(sr, c.mid_freq as f64, c.mid_q as f64, c.mid_gain as f64));
    }
    if c.high_gain.abs() > 0.05 && c.high_freq < nyq * 0.95 {
        ch.push(Biquad::high_shelf(sr, c.high_freq as f64, BUTTERWORTH_Q, c.high_gain as f64));
    }
    if c.high_cut < 19_900.0 && c.high_cut < nyq * 0.95 {
        ch.push(Biquad::lowpass(sr, c.high_cut as f64, BUTTERWORTH_Q));
    }
    ch
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &EqConfig) {
    let proto = chain(sr, cfg);
    if proto.is_empty() {
        return;
    }
    for ch in st.channels_mut() {
        proto.clone().run(ch);
    }
}
