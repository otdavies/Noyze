//! Signal-level regression tests: null tests, tempo accuracy, loudness,
//! stereo coherence, aliasing and finite output for every stage.

use noyze_dsp::analysis::analyze;
use noyze_dsp::audio::{gain_to_db, Rng, Stereo};
use noyze_dsp::config::{Analysis, ChainConfig};
use noyze_dsp::dsp::fft::{hann, RealFft, C32};
use noyze_dsp::dsp::loudness::{integrated_lufs, true_peak_db};
use noyze_dsp::pipeline::run;
use serde_json::json;
use std::f32::consts::TAU;

const SR: u32 = 44_100;

/// A drum-and-chord loop at `bpm`: kick on 1 and 3, snare on 2 and 4, hats on 8ths, a pad.
fn groove(bpm: f32, seconds: f32, sr: u32) -> Stereo {
    let n = (seconds * sr as f32) as usize;
    let beat = 60.0 / bpm * sr as f32;
    let mut rng = Rng::new(1);
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    let eighth = (beat / 2.0) as usize;
    for k in 0..(n / eighth.max(1)) {
        let start = (k as f32 * beat / 2.0) as usize;
        let beat_idx = k / 2;
        let on_beat = k % 2 == 0;
        for i in 0..(sr as usize / 4) {
            let p = start + i;
            if p >= n {
                break;
            }
            let t = i as f32 / sr as f32;
            let mut v = 0.0;
            if on_beat && beat_idx % 2 == 0 {
                let f = 50.0 + 90.0 * (-t * 30.0).exp();
                v += 0.9 * (TAU * f * t).sin() * (-t * 9.0).exp();
            }
            if on_beat && beat_idx % 2 == 1 {
                v += 0.5 * (rng.next_f32() * 2.0 - 1.0) * (-t * 22.0).exp();
            }
            v += 0.15 * (rng.next_f32() * 2.0 - 1.0) * (-t * 90.0).exp();
            l[p] += v;
            r[p] += v * 0.9;
        }
    }
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let pad = 0.08 * ((TAU * 220.0 * t).sin() + (TAU * 277.18 * t).sin() + (TAU * 329.63 * t).sin());
        l[i] += pad;
        r[i] += pad * 0.8 + 0.02 * (TAU * 440.0 * t).sin();
    }
    Stereo::new(l, r)
}

fn sine(freq: f32, amp: f32, seconds: f32, sr: u32) -> Stereo {
    let n = (seconds * sr as f32) as usize;
    let l: Vec<f32> = (0..n).map(|i| amp * (TAU * freq * i as f32 / sr as f32).sin()).collect();
    Stereo::new(l.clone(), l)
}

fn config(v: serde_json::Value) -> ChainConfig {
    serde_json::from_value(v).expect("config parses")
}

fn render(st: &Stereo, cfg: &ChainConfig, a: &Analysis) -> (Stereo, noyze_dsp::config::Report) {
    run(st.clone(), None, SR, cfg, a, &mut |_, _| {})
}

/// Magnitude spectrum (dB) of the middle of a signal.
fn spectrum_db(x: &[f32]) -> Vec<f32> {
    let n = 16384;
    let start = (x.len() / 2).saturating_sub(n / 2);
    let w = hann(n);
    let mut buf: Vec<f32> = (0..n).map(|i| x[start + i] * w[i]).collect();
    let mut spec = vec![C32::new(0.0, 0.0); n / 2 + 1];
    RealFft::new(n).forward(&mut buf, &mut spec);
    spec.iter().map(|c| gain_to_db(c.norm() / (n as f32 / 4.0))).collect()
}

fn peak_hz(x: &[f32]) -> f32 {
    let s = spectrum_db(x);
    let (k, _) = s.iter().enumerate().skip(2).fold((0, f32::MIN), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
    k as f32 * SR as f32 / 16384.0
}

fn band_db(x: &[f32], hz: f32) -> f32 {
    let s = spectrum_db(x);
    let k = (hz / SR as f32 * 16384.0).round() as usize;
    s[k.saturating_sub(3)..=k + 3].iter().cloned().fold(f32::MIN, f32::max)
}

#[test]
fn bypass_is_bit_exact() {
    let st = groove(120.0, 6.0, SR);
    let mut quiet = st.clone();
    quiet.scale(0.5 / st.peak());
    let a = analyze(&quiet, SR, None);
    let (out, _) = render(&quiet, &ChainConfig::default(), &a);
    assert_eq!(out.l, quiet.l);
    assert_eq!(out.r, quiet.r);
}

#[test]
fn detects_tempo() {
    for bpm in [96.0f32, 120.0, 128.0, 140.0] {
        let a = analyze(&groove(bpm, 20.0, SR), SR, None);
        let err = (a.bpm - bpm).abs().min((a.bpm * 2.0 - bpm).abs()).min((a.bpm / 2.0 - bpm).abs());
        println!("{bpm} bpm -> {:.2} (conf {:.2}, {} beats, downbeat {})", a.bpm, a.confidence, a.beats.len(), a.downbeat);
        assert!(err < 0.6, "expected {bpm}, got {}", a.bpm);
        assert!(a.beats.len() > 20);
    }
}

#[test]
fn bpm_hint_forces_tempo() {
    let a = analyze(&groove(128.0, 12.0, SR), SR, Some(64.0));
    assert_eq!(a.bpm, 64.0);
    let gaps: Vec<u32> = a.beats.windows(2).map(|w| w[1] - w[0]).collect();
    let median = { let mut g = gaps.clone(); g.sort(); g[g.len() / 2] as f32 };
    let expected = 60.0 / 64.0 * SR as f32;
    assert!((median - expected).abs() / expected < 0.05, "median gap {median}, expected {expected}");
}

#[test]
fn tempo_change_hits_target_bpm_and_length() {
    let st = groove(128.0, 20.0, SR);
    let a = analyze(&st, SR, None);
    for (mode, ratio) in [("stretch", 140.0 / 128.0), ("stretch", 100.0 / 128.0), ("tape", 0.85)] {
        let cfg = config(json!({ "tempo": { "ratio": ratio, "mode": mode } }));
        let (out, rep) = render(&st, &cfg, &a);
        let expected_len = (st.len() as f64 / ratio).round() as usize;
        assert_eq!(out.len(), expected_len, "{mode} {ratio}");
        let b = analyze(&out, SR, None);
        let target = a.bpm * ratio as f32;
        println!("{mode} x{ratio:.3}: {:.2} -> {:.2} (report {:.2})", a.bpm, b.bpm, rep.bpm);
        assert!((b.bpm - target).abs() < 1.0, "{mode}: expected {target}, got {}", b.bpm);
        assert!((rep.bpm - target).abs() < 0.01);
    }
}

#[test]
fn stretch_keeps_pitch_and_tape_moves_it() {
    let st = sine(440.0, 0.5, 4.0, SR);
    let a = Analysis { bpm: 120.0, ..Default::default() };
    let (s, _) = render(&st, &config(json!({ "tempo": { "ratio": 0.8, "mode": "stretch" } })), &a);
    assert!((peak_hz(&s.l) - 440.0).abs() < 4.0, "stretch moved pitch: {}", peak_hz(&s.l));
    let (t, _) = render(&st, &config(json!({ "tempo": { "ratio": 0.8, "mode": "tape" } })), &a);
    assert!((peak_hz(&t.l) - 352.0).abs() < 4.0, "tape pitch: {}", peak_hz(&t.l));
}

#[test]
fn pitch_shift_moves_pitch_keeps_length() {
    let st = sine(440.0, 0.5, 4.0, SR);
    let a = Analysis { bpm: 120.0, ..Default::default() };
    for (semis, hz) in [(12.0, 880.0), (-5.0, 329.63), (7.0, 659.26)] {
        let (out, _) = render(&st, &config(json!({ "pitch": { "semitones": semis, "cents": 0 } })), &a);
        assert_eq!(out.len(), st.len());
        let got = peak_hz(&out.l);
        assert!((got - hz).abs() < 5.0, "{semis} st: expected {hz}, got {got}");
        // A pure tone must stay a pure tone: nothing else within 40 dB.
        let s = spectrum_db(&out.l);
        let peak = s.iter().cloned().fold(f32::MIN, f32::max);
        let k = (got / SR as f32 * 16384.0) as usize;
        let spur = s.iter().enumerate().filter(|(i, _)| (*i as isize - k as isize).abs() > 12).map(|(_, &v)| v).fold(f32::MIN, f32::max);
        println!("{semis} st: spur {:.1} dB below peak", peak - spur);
        assert!(peak - spur > 40.0, "{semis} st: spurious content only {:.1} dB down", peak - spur);
    }
}

#[test]
fn time_edits_keep_channels_identical() {
    let mono = sine(330.0, 0.3, 1.0, SR).l;
    let g = groove(120.0, 10.0, SR);
    let l: Vec<f32> = g.l.iter().zip(mono.iter().cycle()).map(|(a, b)| a + b).collect();
    let st = Stereo::new(l.clone(), l);
    let a = analyze(&st, SR, None);
    let cfg = config(json!({
        "beats": { "division": 0.5, "shuffle": 0.5, "reverse": 0.3, "stutter": 0.2, "half": 0.2, "seed": 9 },
        "tempo": { "ratio": 1.1, "mode": "stretch" },
        "pitch": { "semitones": -2, "cents": 0 }
    }));
    let (out, _) = render(&st, &cfg, &a);
    assert_eq!(out.l, out.r);
}

#[test]
fn beats_with_nothing_enabled_is_exact() {
    let st = groove(120.0, 8.0, SR);
    let mut st = st;
    st.scale(0.5 / st.peak());
    let a = analyze(&st, SR, None);
    let cfg = config(json!({ "beats": { "division": 0.25, "shuffle": 0, "reverse": 0, "stutter": 0, "half": 0, "seed": 1 } }));
    let (out, _) = render(&st, &cfg, &a);
    assert_eq!(out.len(), st.len());
    let err = out.l.iter().zip(&st.l).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(err < 1e-5, "max error {err}");
}

#[test]
fn beats_preserve_length() {
    let st = groove(120.0, 8.0, SR);
    let a = analyze(&st, SR, None);
    let cfg = config(json!({ "beats": { "division": 0.5, "shuffle": 0.6, "reverse": 0.3, "stutter": 0.3, "half": 0.2, "seed": 3 } }));
    let (out, _) = render(&st, &cfg, &a);
    assert_eq!(out.len(), st.len());
}

/// Max distance (ms) from each beat to the nearest true beat, for a clip cut at `start`.
fn grid_error_ms(a: &Analysis, bpm: f32, start: usize) -> f32 {
    let period = 60.0 / bpm * SR as f32;
    a.beats
        .iter()
        .map(|&b| {
            let x = (b as usize + start) as f32;
            (x - (x / period).round() * period).abs() * 1000.0 / SR as f32
        })
        .fold(0.0, f32::max)
}

#[test]
fn short_loops_get_a_full_grid() {
    // Loops of half a bar to two bars: every beat from the first sample, at the right tempo.
    for bpm in [100.0f32, 128.0, 160.0] {
        for beats in [2usize, 4, 8] {
            let a = analyze(&groove(bpm, beats as f32 * 60.0 / bpm, SR), SR, None);
            println!("{bpm} bpm x {beats} beats -> {:.2} bpm, beats {:?}", a.bpm, a.beats);
            assert!((a.bpm - bpm).abs() < 0.5, "{bpm} bpm, {beats} beats: got {}", a.bpm);
            assert_eq!(a.beats.len(), beats, "{bpm} bpm, {beats} beats");
            assert!(a.beats[0] < SR / 500, "first beat at {}", a.beats[0]);
            assert!(grid_error_ms(&a, bpm, 0) < 2.0);
        }
    }
}

#[test]
fn clips_cut_off_the_beat_keep_their_grid() {
    // The clip start is not an attack, so it must not pull a beat to 0:00.
    let bpm = 128.0f32;
    let period = 60.0 / bpm * SR as f32;
    let source = groove(bpm, 8.0, SR);
    for frac in [0.25f32, 0.37, 0.6] {
        let start = ((1.0 + frac) * period) as usize;
        let a = analyze(&source.slice(start, start + (4.0 * period) as usize), SR, None);
        assert!((a.bpm - bpm).abs() < 0.5, "offset {frac}: got {}", a.bpm);
        assert_eq!(a.beats.len(), 4, "offset {frac}");
        assert!(grid_error_ms(&a, bpm, start) < 2.0, "offset {frac}: beats {:?}", a.beats);
    }
}

#[test]
fn leading_silence_is_not_a_beat() {
    let g = groove(120.0, 8.0, SR);
    let lead = SR as usize / 2;
    let pad = |c: &[f32]| [vec![0.0; lead], c.to_vec()].concat();
    let a = analyze(&Stereo::new(pad(&g.l), pad(&g.r)), SR, None);
    assert!((a.bpm - 120.0).abs() < 0.5);
    assert!((a.beats[0] as i64 - lead as i64).abs() < (SR / 500) as i64, "first beat {}", a.beats[0]);
}

#[test]
fn beats_edit_every_beat_of_a_one_bar_loop() {
    let bpm = 128.0f32;
    let mut st = groove(bpm, 4.0 * 60.0 / bpm, SR);
    st.scale(0.5 / st.peak());
    let a = analyze(&st, SR, None);
    let cfg = config(json!({ "beats": { "division": 1, "shuffle": 0, "reverse": 1, "stutter": 0, "half": 0, "seed": 2 } }));
    let (out, _) = render(&st, &cfg, &a);
    assert_eq!(out.len(), st.len());
    let period = (60.0 / bpm * SR as f32) as usize;
    // Beats 2-4 are never spared (only downbeats are), and the last one runs to the end of the clip.
    for beat in 1..4 {
        let (from, to) = (beat * period + period / 4, (beat + 1) * period - period / 4);
        let moved = (from..to).filter(|&i| (out.l[i] - st.l[i]).abs() > 1e-3).count();
        assert!(moved > (to - from) / 2, "beat {beat} untouched ({moved} of {} samples changed)", to - from);
    }
}

#[test]
fn loudness_reference() {
    // Full-scale 1 kHz sine in both channels reads ~0 LUFS (BS.1770: -3.01 per channel).
    let lufs = integrated_lufs(&sine(1000.0, 1.0, 5.0, 48_000), 48_000);
    assert!(lufs.abs() < 0.15, "got {lufs}");
    let lufs = integrated_lufs(&sine(1000.0, 0.1, 5.0, 44_100), 44_100);
    assert!((lufs + 20.0).abs() < 0.15, "got {lufs}");
}

#[test]
fn master_hits_loudness_and_ceiling() {
    let st = groove(124.0, 15.0, SR);
    let a = analyze(&st, SR, None);
    for target in [-14.0f32, -9.0] {
        let cfg = config(json!({ "master": { "matchSource": false, "target": target, "ceiling": -1.0 } }));
        let (out, rep) = render(&st, &cfg, &a);
        println!("target {target}: {:.2} LUFS, {:.2} dBTP, GR {:.1}", rep.lufs, rep.true_peak_db, rep.gain_reduction_db);
        assert!(rep.true_peak_db <= -0.95, "true peak {}", rep.true_peak_db);
        assert!((rep.lufs - target).abs() < 1.5, "lufs {}", rep.lufs);
        assert!((true_peak_db(&out) - rep.true_peak_db).abs() < 1e-3);
    }
    let cfg = config(json!({ "master": { "matchSource": true, "target": -14, "ceiling": -1.0 } }));
    let mut quiet = st.clone();
    quiet.scale(0.3);
    let qa = analyze(&quiet, SR, None);
    let (_, rep) = render(&quiet, &cfg, &qa);
    assert!((rep.lufs - qa.lufs).abs() < 0.3, "match source: {} vs {}", rep.lufs, qa.lufs);
}

#[test]
fn saturation_is_level_neutral_and_clean() {
    let st = sine(5000.0, 0.5, 2.0, SR);
    let a = Analysis { bpm: 120.0, ..Default::default() };
    for character in ["tape", "tube", "clip"] {
        let cfg = config(json!({ "saturate": { "drive": 18, "character": character, "tone": 0, "mix": 1 } }));
        let (out, _) = render(&st, &cfg, &a);
        let ratio = 10.0 * (out.mean_square() / st.mean_square()).log10();
        // 7th harmonic (35 kHz) would alias to 9.1 kHz; 5th (25 kHz) to 19.1 kHz.
        let fund = band_db(&out.l, 5000.0);
        let alias = band_db(&out.l, 9100.0).max(band_db(&out.l, 19100.0));
        println!("{character}: level {ratio:+.2} dB, alias {:.1} dB below fundamental", fund - alias);
        assert!(ratio.abs() < 0.2, "{character} level change {ratio}");
        assert!(fund - alias > 60.0, "{character} aliasing only {:.1} dB down", fund - alias);
    }
}

#[test]
fn every_effect_renders_finite_audio() {
    let st = groove(118.0, 10.0, SR);
    let reference = groove(90.0, 8.0, SR);
    let a = analyze(&st, SR, None);
    let all = json!({
        "beats": { "division": 0.5, "shuffle": 0.3, "reverse": 0.2, "stutter": 0.1, "half": 0.1, "seed": 4 },
        "tempo": { "ratio": 0.9, "mode": "stretch" },
        "pitch": { "semitones": 1, "cents": 20 },
        "match": { "amount": 0.6 },
        "eq": { "lowCut": 30, "lowFreq": 100, "lowGain": 2, "midFreq": 1000, "midGain": -2, "midQ": 0.8, "highFreq": 8000, "highGain": 2, "highCut": 18000 },
        "sub": { "amount": 0.4, "freq": 100 },
        "punch": { "attack": 0.4, "sustain": -0.2 },
        "saturate": { "drive": 8, "character": "tube", "tone": 0.1, "mix": 0.8 },
        "air": { "freq": 5000, "amount": 0.4, "color": 0.3 },
        "glue": { "threshold": -18, "ratio": 2, "attack": 10, "release": 150, "mix": 1 },
        "tape": { "wow": 0.3, "flutter": 0.3, "age": 0.3 },
        "delay": { "division": 0.75, "feedback": 0.4, "mix": 0.2, "tone": 6000, "pingpong": true },
        "reverb": { "size": 0.6, "decay": 2.0, "damping": 0.5, "predelay": 20, "mix": 0.25, "width": 1 },
        "width": { "width": 1.3, "bassMono": 120 },
        "loop": { "bars": 2, "startBar": 1, "crossfadeMs": 30 },
        "master": { "matchSource": false, "target": -14, "ceiling": -1 }
    });
    // Each effect alone, then everything together.
    for key in all.as_object().unwrap().keys() {
        let cfg = config(json!({ key.clone(): all[key].clone() }));
        let (out, rep) = run(st.clone(), Some(&reference), SR, &cfg, &a, &mut |_, _| {});
        assert!(out.is_finite() && out.len() > 0, "{key}");
        assert!(rep.true_peak_db <= 0.0, "{key} clips: {}", rep.true_peak_db);
        println!("{key:>9}: len {:>7}  {:6.1} LUFS  {:5.1} dBTP", out.len(), rep.lufs, rep.true_peak_db);
    }
    let mut seen = Vec::new();
    let (out, rep) = run(st.clone(), Some(&reference), SR, &config(all), &a, &mut |s, f| seen.push((s.to_string(), f)));
    assert!(out.is_finite());
    assert!((rep.lufs + 14.0).abs() < 1.5);
    assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1), "progress must be monotonic");
    // 2 bars at 118 * 0.9 BPM.
    let bar = 4.0 * 60.0 / (a.bpm * 0.9) * SR as f32;
    assert!((out.len() as f32 - 2.0 * bar).abs() < 0.02 * bar, "loop length {} vs {}", out.len(), 2.0 * bar);
}

#[test]
fn reverb_tail_is_rendered() {
    let st = groove(120.0, 4.0, SR);
    let a = analyze(&st, SR, None);
    let cfg = config(json!({ "reverb": { "size": 0.7, "decay": 3.0, "damping": 0.4, "predelay": 10, "mix": 0.4, "width": 1 } }));
    let (out, _) = render(&st, &cfg, &a);
    assert!(out.len() > st.len() + SR as usize, "tail {} samples", out.len() - st.len());
    let last = out.slice(out.len() - 256, out.len());
    assert!(last.peak() < 1e-3, "tail must decay to silence");
}

#[test]
fn cached_render_matches_fresh_render() {
    use noyze_dsp::pipeline::{run_cached, CacheKeys, StageCache};
    let st = groove(120.0, 8.0, SR);
    let a = analyze(&st, SR, None);
    let mut cache = StageCache::default();
    let render_with = |v: serde_json::Value, cache: &mut StageCache| {
        let keys = CacheKeys::new("src1", &v);
        let cfg = config(v);
        let mut stages = Vec::new();
        let (out, _) = run_cached(st.clone(), None, SR, &cfg, &a, Some((cache, &keys)), &mut |s, _| stages.push(s.to_string()));
        (out, stages)
    };
    let base = json!({
        "tempo": { "ratio": 1.1, "mode": "stretch" },
        "saturate": { "drive": 6, "character": "tape", "tone": 0, "mix": 1 },
        "reverb": { "size": 0.5, "decay": 1.5, "damping": 0.5, "predelay": 10, "mix": 0.2, "width": 1 }
    });
    let (_, first) = render_with(base.clone(), &mut cache);
    assert!(first.contains(&"tempo".to_string()));
    let mut tweaked = base.clone();
    tweaked["reverb"]["mix"] = json!(0.4);
    let (cached, stages) = render_with(tweaked.clone(), &mut cache);
    assert!(!stages.contains(&"tempo".to_string()) && !stages.contains(&"saturate".to_string()), "{stages:?}");
    let (fresh, _) = render(&st, &config(tweaked), &a);
    assert_eq!(cached.l, fresh.l);
    let mut retimed = base;
    retimed["tempo"]["ratio"] = json!(0.9);
    let (_, stages) = render_with(retimed, &mut cache);
    assert!(stages.contains(&"tempo".to_string()));
}

#[test]
fn fast_math_is_accurate() {
    use noyze_dsp::audio::{fast_db_to_gain, fast_gain_to_db};
    for i in 0..2000 {
        let g = 1e-6f32 * 1.01f32.powi(i);
        let err = (fast_gain_to_db(g) - gain_to_db(g)).abs();
        assert!(err < 0.002, "log at {g}: {err}");
    }
    for i in -1200..240 {
        let db = i as f32 * 0.1;
        let rel = (fast_db_to_gain(db) / 10f32.powf(db / 20.0) - 1.0).abs();
        assert!(rel < 1e-4, "exp at {db}: {rel}");
    }
}
