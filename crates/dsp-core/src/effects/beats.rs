//! Beat-synced slicer: shuffle, reverse, stutter and half-speed on the beat grid.
//!
//! Every slice keeps its exact destination length, so the track's duration and
//! grid never drift. Each output segment is rendered with a short overlapping
//! handle read from the source, and neighbours are joined with complementary
//! raised-cosine fades (untouched neighbours reconstruct the source exactly).
//! Decisions are made once and applied to both channels.

use crate::audio::{hermite, raised_cosine, Rng, Stereo};
use crate::config::BeatsConfig;
use crate::pipeline::Timeline;

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Keep,
    Reverse,
    Stutter(usize),
    Half,
}

struct Segment {
    dst: usize,
    len: usize,
    src: usize,
    op: Op,
}

fn render(ch: &[f32], seg: &Segment, extra: usize, sr: u32) -> Vec<f32> {
    let n = seg.len + extra;
    let get = |i: isize| if i >= 0 && (i as usize) < ch.len() { ch[i as usize] } else { 0.0 };
    let src = seg.src as isize;
    match seg.op {
        Op::Keep => (0..n).map(|i| get(src + i as isize)).collect(),
        Op::Reverse => {
            // Play the slice backwards; the handle keeps reading backwards past its start.
            let last = src + seg.len as isize - 1;
            (0..n).map(|i| get(last - i as isize)).collect()
        }
        Op::Half => (0..n).map(|i| hermite(ch, seg.src as f64 + i as f64 * 0.5)).collect(),
        Op::Stutter(repeats) => {
            let piece = (seg.len / repeats).max(1);
            let fade = ((sr as f32 * 0.0015) as usize).min(piece / 4).max(1);
            (0..n)
                .map(|i| {
                    let k = i / piece;
                    let j = i % piece;
                    let gain = 0.92f32.powi(k as i32);
                    let edge = if j < fade {
                        raised_cosine(j as f32 / fade as f32)
                    } else if piece - j <= fade {
                        raised_cosine((piece - j) as f32 / fade as f32)
                    } else {
                        1.0
                    };
                    get(src + j as isize) * gain * if k == 0 && j < fade { 1.0 } else { edge }
                })
                .collect()
        }
    }
}

pub fn process(st: &Stereo, sr: u32, cfg: &BeatsConfig, tl: &Timeline) -> Stereo {
    let n = st.len();
    if tl.beats.len() < 2 || tl.bpm <= 0.0 {
        return st.clone();
    }
    let parts = (1.0 / cfg.division.clamp(0.125, 2.0)).round().max(1.0) as usize;
    // Boundaries sit slightly before the detected beat so attacks stay inside their slice.
    let pre = (sr as f32 * 0.004) as usize;
    let edge = |b: usize| b.saturating_sub(pre);

    // The last beat lasts a beat too, so the grid gets a closing edge one
    // period after it. A clip that ends within that beat (a loop cut on the
    // bar) closes at the end of the audio instead.
    let period = (60.0 * sr as f64 / tl.bpm as f64) as usize;
    let last_beat = tl.beats[tl.beats.len() - 1];
    let closes_clip = last_beat + period >= n.saturating_sub(period / 8);
    let mut edges: Vec<usize> = tl.beats.iter().map(|&b| edge(b)).collect();
    edges.push(edge(last_beat + period));

    let mut bounds: Vec<(usize, usize)> = Vec::new(); // (sample, beat index)
    for (bi, pair) in edges.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        for p in 0..parts {
            let at = a + (b - a) * p / parts;
            if at < n {
                bounds.push((at, bi));
            }
        }
    }
    let close = if closes_clip { n } else { edges[edges.len() - 1] };
    bounds.push((close, tl.beats.len() - 1));
    bounds.dedup_by_key(|b| b.0);

    let mut rng = Rng::new(cfg.seed as u64);
    let mut segments: Vec<Segment> = Vec::new();
    let first = bounds[0].0;
    if first > 0 {
        segments.push(Segment { dst: 0, len: first, src: 0, op: Op::Keep });
    }

    let slices: Vec<(usize, usize, usize)> =
        bounds.windows(2).map(|w| (w[0].0, w[1].0 - w[0].0, w[0].1)).collect();
    let bar_of = |beat: usize| (beat as isize - tl.downbeat as isize).div_euclid(4);

    for (idx, &(dst, len, beat)) in slices.iter().enumerate() {
        let on_downbeat = (beat as isize - tl.downbeat as isize).rem_euclid(4) == 0 && dst == tl.beats[beat].saturating_sub(pre);
        // Downbeats anchor the groove, so they are edited half as often.
        let weight = if on_downbeat { 0.5 } else { 1.0 };
        let mut src = dst;
        if rng.next_f32() < cfg.shuffle * weight {
            // Swap in another slice from the same bar.
            let bar = bar_of(beat);
            let candidates: Vec<usize> = slices
                .iter()
                .enumerate()
                .filter(|(j, s)| *j != idx && bar_of(s.2) == bar)
                .map(|(_, s)| s.0)
                .collect();
            if !candidates.is_empty() {
                src = candidates[rng.below(candidates.len())];
            }
        }
        let roll = rng.next_f32();
        let op = if roll < cfg.stutter * weight {
            Op::Stutter([2, 4, 4, 8][rng.below(4)])
        } else if roll < (cfg.stutter + cfg.reverse) * weight {
            Op::Reverse
        } else if roll < (cfg.stutter + cfg.reverse + cfg.half) * weight {
            Op::Half
        } else {
            Op::Keep
        };
        segments.push(Segment { dst, len, src, op });
    }
    let last = bounds[bounds.len() - 1].0;
    if last < n {
        segments.push(Segment { dst: last, len: n - last, src: last, op: Op::Keep });
    }

    let xf = ((sr as f32 * 0.004) as usize).max(8);
    let mut out = Stereo::zeros(n + xf);
    for (si, seg) in segments.iter().enumerate() {
        let fade_in = si > 0;
        let fade_out = si + 1 < segments.len();
        let extra = if fade_out { xf } else { 0 };
        for (c, ch) in [&st.l, &st.r].into_iter().enumerate() {
            let rendered = render(ch, seg, extra, sr);
            let dst = if c == 0 { &mut out.l } else { &mut out.r };
            for (i, &v) in rendered.iter().enumerate() {
                let mut g = 1.0;
                if fade_in && i < xf {
                    g *= raised_cosine(i as f32 / xf as f32);
                }
                if fade_out && i >= seg.len {
                    g *= 1.0 - raised_cosine((i - seg.len) as f32 / xf as f32);
                }
                dst[seg.dst + i] += v * g;
            }
        }
    }
    out.resize(n);
    out
}
