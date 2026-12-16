//! Seamless loop: cuts a bar-aligned region (or the whole track) and folds what
//! plays after the loop end — including reverb and delay tails — into the loop
//! start, so playback wraps without a gap or click.

use crate::audio::Stereo;
use crate::config::LoopConfig;
use crate::pipeline::Timeline;

/// Returns (start, end) of the loop region in samples.
fn region(cfg: &LoopConfig, tl: &Timeline, content_len: usize) -> (usize, usize) {
    let bars = cfg.bars.max(0.0).round() as usize;
    if bars > 0 && tl.beats.len() > 4 {
        let total_bars = (tl.beats.len().saturating_sub(tl.downbeat + 1)) / 4;
        if total_bars >= 1 {
            let len = bars.min(total_bars);
            let start_bar = (cfg.start_bar.max(0.0).round() as usize).min(total_bars - len);
            let a = tl.downbeat + 4 * start_bar;
            let b = a + 4 * len;
            if b < tl.beats.len() {
                return (tl.beats[a], tl.beats[b]);
            }
        }
    }
    (0, content_len)
}

/// Returns the loop and the sample position in `st` where it starts.
pub fn process(st: &Stereo, sr: u32, cfg: &LoopConfig, tl: &Timeline, content_len: usize) -> (Stereo, usize) {
    let (start, end) = region(cfg, tl, content_len.min(st.len()));
    if end <= start + 16 {
        return (st.clone(), 0);
    }
    let len = end - start;
    let xf = ((cfg.crossfade_ms.clamp(1.0, 2000.0) * 0.001 * sr as f32) as usize).min(len / 2).max(1);
    let whole = start == 0 && end == content_len.min(st.len());
    let mut out = st.slice(start, end);
    for i in 0..xf {
        let t = i as f32 / xf as f32;
        // Bar loops wrap onto related material (equal-gain); whole-track loops
        // join unrelated material (equal-power).
        let (fade_in, fade_out) = if whole {
            ((t * std::f32::consts::FRAC_PI_2).sin(), (t * std::f32::consts::FRAC_PI_2).cos())
        } else {
            let g = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
            (g, 1.0 - g)
        };
        let k = end + i;
        let (tl_, tr_) = if k < st.len() { (st.l[k], st.r[k]) } else { (0.0, 0.0) };
        out.l[i] = out.l[i] * fade_in + tl_ * fade_out;
        out.r[i] = out.r[i] * fade_in + tr_ * fade_out;
    }
    (out, start)
}
