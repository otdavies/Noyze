//! The processing chain. This file owns the order of stages, the musical
//! timeline they share, tail rendering and the final level stage.
//!
//!   TIME    beats → tempo/pitch                                  (cached)
//!   TONE    match → eq → sub → punch → saturate → air → glue → tape  (cached)
//!   SPACE   delay → reverb → width
//!   OUTPUT  loop → master (or clip safety)
//!
//! Structure comes before tone so edits are made on the clean source; dynamics
//! follow EQ; space follows color; level is set exactly once, at the end.

use crate::audio::{db_to_gain, Stereo};
use crate::config::{Analysis, ChainConfig, Report};
use crate::effects::{self, timepitch::Plan};

/// The beat grid as the audio currently stands; stages that move time update it.
#[derive(Clone, Debug)]
pub struct Timeline {
    pub bpm: f32,
    pub beats: Vec<usize>,
    pub downbeat: usize,
}

impl Timeline {
    pub fn from_analysis(a: &Analysis) -> Self {
        Self {
            bpm: if a.bpm > 0.0 { a.bpm } else { 120.0 },
            beats: a.beats.iter().map(|&b| b as usize).collect(),
            downbeat: a.downbeat as usize,
        }
    }

    /// Time scaled by `factor` (output/input length) at tempo ratio `tempo`.
    fn retimed(&self, factor: f64, tempo: f64, len: usize) -> Self {
        Self {
            bpm: (self.bpm as f64 * tempo) as f32,
            beats: self
                .beats
                .iter()
                .map(|&b| ((b as f64) * factor).round() as usize)
                .filter(|&b| b < len)
                .collect(),
            downbeat: self.downbeat,
        }
    }

    /// The grid of a looped render: beats inside the loop, shifted to start at 0.
    fn cropped(&self, start: usize, end: usize) -> Self {
        let first = self.beats.iter().position(|&b| b >= start).unwrap_or(0);
        Self {
            bpm: self.bpm,
            beats: self.beats.iter().filter(|&&b| b >= start && b < end).map(|&b| b - start).collect(),
            downbeat: (self.downbeat + 4 - first % 4) % 4,
        }
    }
}

/// Stage names reported to the progress callback, in order.
pub const STAGES: [&str; 16] = [
    "beats", "tempo", "match", "eq", "sub", "punch", "saturate", "air", "glue", "tape", "delay",
    "reverb", "width", "loop", "master", "done",
];

/// Config keys (wire names) that feed each cached segment.
const TIME_KEYS: [&str; 3] = ["beats", "tempo", "pitch"];
const TONE_KEYS: [&str; 8] = ["match", "eq", "sub", "punch", "saturate", "air", "glue", "tape"];

/// Audio and grid after a segment, tagged with everything that produced it.
pub struct Checkpoint {
    key: String,
    audio: Stereo,
    timeline: Timeline,
}

/// Snapshots after the TIME and TONE segments. A render whose upstream inputs
/// are unchanged resumes from the latest valid snapshot, so tweaking reverb or
/// master does not re-run the time stretch.
#[derive(Default)]
pub struct StageCache {
    time: Option<Checkpoint>,
    tone: Option<Checkpoint>,
}

pub struct CacheKeys {
    time: String,
    tone: String,
}

impl CacheKeys {
    /// `inputs` identifies the source, reference and analysis; `cfg` is the raw config JSON.
    pub fn new(inputs: &str, cfg: &serde_json::Value) -> Self {
        let part = |keys: &[&str]| keys.iter().map(|k| cfg.get(*k).map(|v| v.to_string()).unwrap_or_default()).collect::<Vec<_>>().join("|");
        let time = format!("{inputs}#{}", part(&TIME_KEYS));
        let tone = format!("{time}#{}", part(&TONE_KEYS));
        Self { time, tone }
    }
}

fn restore(slot: &Option<Checkpoint>, key: &str) -> Option<(Stereo, Timeline)> {
    slot.as_ref().filter(|c| c.key == key).map(|c| (c.audio.clone(), c.timeline.clone()))
}

fn store(slot: &mut Option<Checkpoint>, key: &str, st: &Stereo, tl: &Timeline) {
    *slot = Some(Checkpoint { key: key.to_string(), audio: st.clone(), timeline: tl.clone() });
}

pub fn run(
    input: Stereo,
    reference: Option<&Stereo>,
    sr: u32,
    cfg: &ChainConfig,
    analysis: &Analysis,
    progress: &mut dyn FnMut(&str, f32),
) -> (Stereo, Report) {
    run_cached(input, reference, sr, cfg, analysis, None, progress)
}

pub fn run_cached(
    input: Stereo,
    reference: Option<&Stereo>,
    sr: u32,
    cfg: &ChainConfig,
    analysis: &Analysis,
    mut cache: Option<(&mut StageCache, &CacheKeys)>,
    progress: &mut dyn FnMut(&str, f32),
) -> (Stereo, Report) {
    let total = (STAGES.len() - 1) as f32;
    let mut step = |name: &str| {
        let i = STAGES.iter().position(|s| *s == name).unwrap_or(0) as f32;
        progress(name, i / total);
    };

    let tone_hit = cache.as_ref().and_then(|(c, k)| restore(&c.tone, &k.tone));
    let (mut st, tl) = match tone_hit {
        Some(hit) => hit,
        None => {
            let time_hit = cache.as_ref().and_then(|(c, k)| restore(&c.time, &k.time));
            let (mut st, tl) = match time_hit {
                Some(hit) => hit,
                None => {
                    let (st, tl) = time_segment(input, sr, cfg, analysis, &mut step);
                    if let Some((c, k)) = cache.as_mut() {
                        store(&mut c.time, &k.time, &st, &tl);
                    }
                    (st, tl)
                }
            };
            tone_segment(&mut st, reference, sr, cfg, &mut step);
            if let Some((c, k)) = cache.as_mut() {
                store(&mut c.tone, &k.tone, &st, &tl);
            }
            (st, tl)
        }
    };
    let mut tl = tl;

    // ---- SPACE ----
    // Render echo and reverb tails past the end instead of cutting them off.
    let content_len = st.len();
    let tail = [
        cfg.delay.as_ref().map(|c| effects::delay::tail_seconds(c, tl.bpm)),
        cfg.reverb.as_ref().map(effects::reverb::tail_seconds),
    ]
    .into_iter()
    .flatten()
    .fold(0.0f32, f32::max);
    if tail > 0.0 {
        st.resize(content_len + (tail * sr as f32) as usize);
    }
    if let Some(c) = &cfg.delay {
        step("delay");
        effects::delay::process(&mut st, sr, c, tl.bpm);
    }
    if let Some(c) = &cfg.reverb {
        step("reverb");
        effects::reverb::process(&mut st, sr, c);
    }
    if let Some(c) = &cfg.width {
        step("width");
        effects::width::process(&mut st, sr, c);
    }

    // ---- OUTPUT ----
    if let Some(c) = &cfg.looper {
        step("loop");
        let (looped, start) = effects::looper::process(&st, sr, c, &tl, content_len);
        tl = tl.cropped(start, start + looped.len());
        st = looped;
    } else if tail > 0.0 {
        trim_tail(&mut st, content_len, sr);
    }

    step("master");
    let level = match &cfg.master {
        Some(c) => effects::master::process(&mut st, sr, c, analysis.lufs),
        // Never hand the browser a clipping buffer; otherwise leave level alone.
        None => effects::master::protect(&mut st, sr, db_to_gain(-0.3)),
    };
    let report = Report {
        lufs: level.lufs,
        true_peak_db: level.true_peak_db,
        gain_reduction_db: level.gain_reduction_db,
        bpm: tl.bpm,
        beats: tl.beats.iter().map(|&b| b as u32).collect(),
        downbeat: tl.downbeat as u32,
        length: st.len() as u32,
    };
    step("done");
    (st, report)
}

fn time_segment(
    input: Stereo,
    sr: u32,
    cfg: &ChainConfig,
    analysis: &Analysis,
    step: &mut dyn FnMut(&str),
) -> (Stereo, Timeline) {
    let mut st = input;
    let mut tl = Timeline::from_analysis(analysis);
    if let Some(c) = &cfg.beats {
        step("beats");
        st = effects::beats::process(&st, sr, c, &tl);
    }
    let plan = Plan::new(cfg.tempo.as_ref(), cfg.pitch.as_ref());
    if !plan.is_identity() {
        step("tempo");
        let before = st.len();
        st = effects::timepitch::process(&st, sr, &plan);
        tl = tl.retimed(st.len() as f64 / before.max(1) as f64, plan.tempo, st.len());
    }
    (st, tl)
}

fn tone_segment(st: &mut Stereo, reference: Option<&Stereo>, sr: u32, cfg: &ChainConfig, step: &mut dyn FnMut(&str)) {
    if let (Some(c), Some(r)) = (&cfg.match_eq, reference) {
        step("match");
        *st = effects::match_eq::process(st, r, sr, c);
    }
    if let Some(c) = &cfg.eq {
        step("eq");
        effects::eq::process(st, sr, c);
    }
    if let Some(c) = &cfg.sub {
        step("sub");
        effects::sub::process(st, sr, c);
    }
    if let Some(c) = &cfg.punch {
        step("punch");
        effects::punch::process(st, sr, c);
    }
    if let Some(c) = &cfg.saturate {
        step("saturate");
        effects::saturate::process(st, sr, c);
    }
    if let Some(c) = &cfg.air {
        step("air");
        effects::air::process(st, sr, c);
    }
    if let Some(c) = &cfg.glue {
        step("glue");
        effects::glue::process(st, sr, c);
    }
    if let Some(c) = &cfg.tape {
        step("tape");
        effects::tape::process(st, sr, c);
    }
}

/// Drops the silent part of a rendered tail and fades the last 50 ms.
fn trim_tail(st: &mut Stereo, content_len: usize, sr: u32) {
    let floor = db_to_gain(-80.0);
    let mut end = st.len();
    while end > content_len && st.l[end - 1].abs() < floor && st.r[end - 1].abs() < floor {
        end -= 1;
    }
    st.resize(end);
    if end > content_len {
        let fade = ((sr as f32 * 0.05) as usize).min(end - content_len);
        for k in 0..fade {
            let g = k as f32 / fade as f32;
            let i = end - 1 - k;
            st.l[i] *= g;
            st.r[i] *= g;
        }
    }
}
