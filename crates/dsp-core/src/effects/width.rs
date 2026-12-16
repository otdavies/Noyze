//! Stereo width in mid/side, with the low end optionally folded to mono
//! (an LR4 highpass on the side channel) to keep bass solid and mono-safe.

use crate::audio::Stereo;
use crate::config::WidthConfig;
use crate::dsp::biquad::Chain;

pub fn process(st: &mut Stereo, sr: u32, cfg: &WidthConfig) {
    let width = cfg.width.clamp(0.0, 2.0);
    let mut side_hp = if cfg.bass_mono > 20.5 { Some(Chain::lr4_highpass(sr, cfg.bass_mono as f64)) } else { None };
    for i in 0..st.len() {
        let m = 0.5 * (st.l[i] + st.r[i]);
        let mut s = 0.5 * (st.l[i] - st.r[i]) * width;
        if let Some(hp) = side_hp.as_mut() {
            s = hp.tick(s);
        }
        st.l[i] = m + s;
        st.r[i] = m - s;
    }
}
