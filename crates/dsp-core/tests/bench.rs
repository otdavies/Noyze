//! Timing of each stage on a 3-minute stereo track. Run with:
//! cargo test --release --test bench -- --ignored --nocapture

use noyze_dsp::analysis::analyze;
use noyze_dsp::audio::{Rng, Stereo};
use noyze_dsp::config::ChainConfig;
use noyze_dsp::pipeline::run;
use serde_json::json;
use std::time::Instant;

#[test]
#[ignore]
fn three_minute_track() {
    let sr = 44_100;
    let n = sr as usize * 180;
    let mut rng = Rng::new(3);
    let l: Vec<f32> = (0..n).map(|i| 0.3 * (i as f32 * 0.03).sin() + 0.1 * (rng.next_f32() - 0.5) * if (i / 11025) % 2 == 0 { 1.0 } else { 0.1 }).collect();
    let r: Vec<f32> = l.iter().map(|x| x * 0.9).collect();
    let st = Stereo::new(l, r);
    let t = Instant::now();
    let a = analyze(&st, sr, None);
    println!("analyze: {:?}", t.elapsed());
    let all = json!({
        "beats": { "division": 0.5, "shuffle": 0.3, "reverse": 0.2, "stutter": 0.1, "half": 0.1, "seed": 4 },
        "tempo": { "ratio": 0.9, "mode": "stretch" },
        "pitch": { "semitones": 1, "cents": 0 },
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
        "master": { "matchSource": false, "target": -14, "ceiling": -1 }
    });
    let cfg: ChainConfig = serde_json::from_value(all).unwrap();
    let mut last = Instant::now();
    let mut prev = String::from("start");
    let t = Instant::now();
    run(st, None, sr, &cfg, &a, &mut |s, _| {
        println!("  {prev:>9}: {:?}", last.elapsed());
        last = Instant::now();
        prev = s.to_string();
    });
    println!("total: {:?}", t.elapsed());
}
