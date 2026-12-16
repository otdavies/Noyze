//! Wire types shared with the web layer.
//!
//! The TypeScript effect registry (`web/src/dsp/effectRegistry.ts`) owns every
//! parameter's name, range and default and always sends complete configs, so
//! effect structs here have no defaults of their own. JSON keys are camelCase
//! on both sides; serde renames them, there is no conversion layer.
//!
//! An effect is enabled when its field is an object and disabled when it is
//! `null` (or absent).

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ChainConfig {
    pub tempo: Option<TempoConfig>,
    pub pitch: Option<PitchConfig>,
    pub beats: Option<BeatsConfig>,
    #[serde(rename = "loop")]
    pub looper: Option<LoopConfig>,
    #[serde(rename = "match")]
    pub match_eq: Option<MatchConfig>,
    pub eq: Option<EqConfig>,
    pub sub: Option<SubConfig>,
    pub punch: Option<PunchConfig>,
    pub saturate: Option<SaturateConfig>,
    pub air: Option<AirConfig>,
    pub glue: Option<GlueConfig>,
    pub tape: Option<TapeConfig>,
    pub delay: Option<DelayConfig>,
    pub reverb: Option<ReverbConfig>,
    pub width: Option<WidthConfig>,
    pub master: Option<MasterConfig>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TempoMode {
    /// Phase-vocoder time stretch: tempo changes, pitch stays.
    Stretch,
    /// Varispeed: tempo and pitch move together, like a turntable.
    Tape,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TempoConfig {
    /// Playback speed relative to the source (target BPM / source BPM).
    pub ratio: f32,
    pub mode: TempoMode,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PitchConfig {
    pub semitones: f32,
    pub cents: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BeatsConfig {
    /// Slice length in beats (1, 0.5, 0.25).
    pub division: f32,
    pub shuffle: f32,
    pub reverse: f32,
    pub stutter: f32,
    pub half: f32,
    pub seed: u32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoopConfig {
    /// Loop length in bars; 0 loops the whole track.
    pub bars: f32,
    pub start_bar: f32,
    pub crossfade_ms: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MatchConfig {
    pub amount: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EqConfig {
    pub low_cut: f32,
    pub low_freq: f32,
    pub low_gain: f32,
    pub mid_freq: f32,
    pub mid_gain: f32,
    pub mid_q: f32,
    pub high_freq: f32,
    pub high_gain: f32,
    pub high_cut: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SubConfig {
    pub amount: f32,
    pub freq: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PunchConfig {
    pub attack: f32,
    pub sustain: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SaturationCharacter {
    Tape,
    Tube,
    Clip,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SaturateConfig {
    pub drive: f32,
    pub character: SaturationCharacter,
    pub tone: f32,
    pub mix: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AirConfig {
    pub freq: f32,
    pub amount: f32,
    pub color: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GlueConfig {
    pub threshold: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub mix: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TapeConfig {
    pub wow: f32,
    pub flutter: f32,
    pub age: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DelayConfig {
    /// Delay time in beats.
    pub division: f32,
    pub feedback: f32,
    pub mix: f32,
    pub tone: f32,
    pub pingpong: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReverbConfig {
    pub size: f32,
    pub decay: f32,
    pub damping: f32,
    pub predelay: f32,
    pub mix: f32,
    pub width: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WidthConfig {
    pub width: f32,
    pub bass_mono: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MasterConfig {
    /// Keep the source's integrated loudness instead of `target`.
    pub match_source: bool,
    /// Integrated loudness target in LUFS.
    pub target: f32,
    /// True-peak ceiling in dBTP.
    pub ceiling: f32,
}

/// Result of `analyze`: the source's musical timeline and level.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub bpm: f32,
    /// 0..1, how periodic the onset envelope is at `bpm`.
    pub confidence: f32,
    /// Beat positions in samples.
    pub beats: Vec<u32>,
    /// Index into `beats` of the first downbeat (bar start).
    pub downbeat: u32,
    pub lufs: f32,
    pub true_peak_db: f32,
    pub duration: f32,
}

/// Measurements of a rendered result.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub lufs: f32,
    pub true_peak_db: f32,
    /// Largest limiter gain reduction in dB (0 or negative).
    pub gain_reduction_db: f32,
    pub bpm: f32,
    pub beats: Vec<u32>,
    pub downbeat: u32,
    pub length: u32,
}
