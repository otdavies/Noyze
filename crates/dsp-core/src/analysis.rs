//! Musical analysis of the source: tempo, beat grid, downbeat and loudness.
//!
//! Onset strength: multiband log-spectral flux on the stereo mid.
//! Tempo: onset autocorrelation with a log-normal prior around 120 BPM and an
//! octave-aware period score, refined to a fractional lag.
//! Beats: Ellis-style dynamic programming, then snapped to the attack and
//! fitted to a constant-tempo line for a precise BPM.

use crate::audio::Stereo;
use crate::config::Analysis;
use crate::dsp::fft::{hann, RealFft, C32};
use crate::dsp::loudness::{integrated_lufs, true_peak_db};

pub struct OnsetEnvelope {
    /// Broadband onset strength per frame (normalized).
    pub strength: Vec<f32>,
    /// Low-band (< 150 Hz) flux per frame, for downbeat estimation.
    pub low: Vec<f32>,
    pub hop: usize,
}

impl OnsetEnvelope {
    /// Sample position of the onset that frame `t` responds to. The signal has
    /// one frame of lead-in, so frame `t` ends at sample `t * hop`, and
    /// log-spectral flux peaks as an attack enters the window's newest hop.
    pub fn sample(&self, t: usize) -> usize {
        (t * self.hop).saturating_sub(self.hop / 2)
    }

    pub fn frame_at(&self, sample: usize) -> usize {
        ((sample + self.hop / 2) / self.hop).min(self.strength.len().saturating_sub(1))
    }
}

const MIN_BPM: f32 = 55.0;
const MAX_BPM: f32 = 215.0;

pub fn onset_envelope(mono: &[f32], sr: u32) -> OnsetEnvelope {
    let frame = if sr > 64_000 { 4096 } else { 2048 };
    let hop = ((sr as f32 * 512.0 / 44_100.0).round() as usize).max(64);
    let bins = frame / 2 + 1;
    // One frame of lead-in lets an attack on the very first sample register.
    // Short clips are usually loops, so the lead-in is the clip's own ending:
    // the first beat then reads exactly as it sounds when the clip repeats.
    let mut padded = vec![0.0f32; frame + mono.len()];
    if mono.len() >= frame {
        padded[..frame].copy_from_slice(&mono[mono.len() - frame..]);
    }
    padded[frame..].copy_from_slice(mono);
    let mono = &padded[..];
    if mono.len() < frame + hop {
        return OnsetEnvelope { strength: vec![], low: vec![], hop };
    }
    let frames = (mono.len() - frame) / hop + 1;

    // Log-spaced bands 40 Hz .. 16 kHz.
    let nb = 40;
    let bin_hz = sr as f32 / frame as f32;
    let f_lo = 40.0f32;
    let f_hi = (sr as f32 * 0.45).min(16_000.0);
    let edges: Vec<usize> = (0..=nb)
        .map(|b| {
            let f = f_lo * (f_hi / f_lo).powf(b as f32 / nb as f32);
            ((f / bin_hz).round() as usize).clamp(1, bins - 1)
        })
        .collect();
    let low_bands = edges.iter().take_while(|&&e| (e as f32) * bin_hz < 150.0).count().max(1);

    let win = hann(frame);
    let mut fft = RealFft::new(frame);
    let mut buf = vec![0.0f32; frame];
    let mut spec = vec![C32::new(0.0, 0.0); bins];
    let mut prev = vec![0.0f32; nb];
    let mut cur = vec![0.0f32; nb];
    let mut flux = vec![0.0f32; frames];
    let mut low = vec![0.0f32; frames];
    // (first frame whose window holds audio after digital silence, frame of that audio's first sample)
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut prev_silent = false; // frame 0 has no predecessor and no flux

    for t in 0..frames {
        let s = t * hop;
        let audible = mono[s..s + frame].iter().position(|x| x.abs() >= 1e-5);
        for i in 0..frame {
            buf[i] = mono[s + i] * win[i];
        }
        fft.forward(&mut buf, &mut spec);
        for b in 0..nb {
            let (a, z) = (edges[b], edges[b + 1].max(edges[b] + 1));
            let e: f32 = spec[a..z].iter().map(|c| c.norm_sqr()).sum::<f32>() / (z - a) as f32;
            cur[b] = 10.0 * (e + 1e-10).log10();
        }
        if t > 0 {
            let mut f = 0.0;
            let mut lf = 0.0;
            for b in 0..nb {
                let d = (cur[b] - prev[b]).max(0.0);
                f += d;
                if b < low_bands {
                    lf += d;
                }
            }
            flux[t] = f / nb as f32;
            low[t] = lf / low_bands as f32;
        }
        if let (true, Some(i)) = (prev_silent, audible) {
            let first_sample = (s + i).saturating_sub(frame);
            starts.push((t, (first_sample + hop / 2) / hop));
        }
        prev_silent = audible.is_none();
        std::mem::swap(&mut prev, &mut cur);
    }

    // While the window fills with audio after digital silence (the clip start,
    // or a gap), flux measures the noise floor, not an attack: a clip cut
    // mid-note would show its strongest onset at 0:00 and drag the grid there.
    // Those frames become one ordinary onset where the audio begins, so a start
    // on the beat still counts and one off the beat is outvoted by the grid.
    let filling = |t: usize| starts.iter().any(|&(t0, _)| t >= t0 && t < t0 + frame / hop);
    if !starts.is_empty() {
        for series in [&mut flux, &mut low] {
            for (t, v) in series.iter_mut().enumerate() {
                if filling(t) {
                    *v = 0.0;
                }
            }
            let ordinary = median_peak(series);
            for &(_, at) in &starts {
                series[at] = series[at].max(ordinary);
            }
        }
    }

    // Remove slow trends (crescendos) with a ~1 s moving average, rectify, normalize.
    let w = ((sr as f32 / hop as f32) * 0.5) as usize;
    let mut prefix = vec![0.0f64; frames + 1];
    for i in 0..frames {
        prefix[i + 1] = prefix[i] + flux[i] as f64;
    }
    let mut strength: Vec<f32> = (0..frames)
        .map(|i| {
            let a = i.saturating_sub(w);
            let b = (i + w + 1).min(frames);
            let mean = ((prefix[b] - prefix[a]) / (b - a) as f64) as f32;
            (flux[i] - mean).max(0.0)
        })
        .collect();
    let sd = (strength.iter().map(|x| x * x).sum::<f32>() / frames as f32).sqrt();
    if sd > 1e-9 {
        strength.iter_mut().for_each(|x| *x /= sd);
    }
    OnsetEnvelope { strength, low, hop }
}

/// The median height of the local maxima that rise above the mean: the size
/// of an ordinary onset in this material.
fn median_peak(x: &[f32]) -> f32 {
    let mean = x.iter().sum::<f32>() / x.len().max(1) as f32;
    let mut peaks: Vec<f32> = (1..x.len().saturating_sub(1))
        .filter(|&t| x[t] > mean && x[t] > x[t - 1] && x[t] >= x[t + 1])
        .map(|t| x[t])
        .collect();
    if peaks.is_empty() {
        return mean;
    }
    peaks.sort_by(|a, b| a.partial_cmp(b).unwrap());
    peaks[peaks.len() / 2]
}

fn autocorrelation(o: &[f32], max_lag: usize) -> Vec<f32> {
    let n = o.len();
    (0..=max_lag)
        .map(|lag| {
            if lag >= n {
                return 0.0;
            }
            let mut s = 0.0f32;
            for i in 0..n - lag {
                s += o[i] * o[i + lag];
            }
            s / (n - lag) as f32
        })
        .collect()
}

/// Returns (period in frames, confidence 0..1), or None when the clip is too
/// short to hold two beats at any tempo in range.
fn estimate_period(o: &[f32], frames_per_sec: f32) -> Option<(f32, f32)> {
    let lag_of = |bpm: f32| 60.0 * frames_per_sec / bpm;
    let min_lag = lag_of(MAX_BPM).floor().max(1.0) as usize;
    // A period is only evidenced if it repeats at least once inside the clip.
    let max_lag = (lag_of(MIN_BPM).ceil() as usize).min(o.len() / 2);
    if max_lag <= min_lag {
        return None;
    }
    let ac = autocorrelation(o, 2 * max_lag + 2);
    let at = |l: f32| -> f32 {
        let i = l.floor() as usize;
        if i + 1 >= ac.len() {
            return 0.0;
        }
        let f = l - i as f32;
        ac[i] * (1.0 - f) + ac[i + 1] * f
    };
    let center = lag_of(120.0);
    let mut best = (min_lag as f32, f32::MIN);
    for lag in min_lag..=max_lag {
        let l = lag as f32;
        let prior = (-0.5 * ((l / center).log2() / 0.9).powi(2)).exp();
        let score = prior * (at(l) + 0.5 * at(2.0 * l) + 0.25 * at(2.0 * l - 1.0) + 0.25 * at(2.0 * l + 1.0));
        if score > best.1 {
            best = (l, score);
        }
    }
    // Parabolic refinement on the raw autocorrelation.
    let l = best.0 as usize;
    let mut period = best.0;
    if l > 1 && l + 1 < ac.len() {
        let (a, b, c) = (ac[l - 1], ac[l], ac[l + 1]);
        let denom = a - 2.0 * b + c;
        if denom.abs() > 1e-9 {
            period += (0.5 * (a - c) / denom).clamp(-0.5, 0.5);
        }
    }
    let mut window: Vec<f32> = ac[min_lag..=max_lag.min(ac.len() - 1)].to_vec();
    window.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = window[window.len() / 2];
    let confidence = if ac[0] > median {
        ((at(period) - median) / (ac[0] - median)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some((period, (confidence * 2.5).min(1.0)))
}

/// Ellis (2007) dynamic-programming beat tracker. Returns beat frame indices.
fn track_beats(o: &[f32], period: f32) -> Vec<usize> {
    let n = o.len();
    if n < 4 || period < 2.0 {
        return vec![];
    }
    let tightness = 100.0f32;
    let mut score = vec![0.0f32; n];
    let mut back = vec![usize::MAX; n];
    let lo = (period * 0.5).round() as usize;
    let hi = (period * 2.0).round() as usize;
    for t in 0..n {
        let mut best = 0.0f32;
        let mut arg = usize::MAX;
        if t > lo {
            let start = t.saturating_sub(hi);
            for tau in start..=t - lo {
                let ratio = (t - tau) as f32 / period;
                let s = score[tau] - tightness * ratio.ln().powi(2);
                if arg == usize::MAX || s > best {
                    best = s;
                    arg = tau;
                }
            }
        }
        if arg != usize::MAX && best > 0.0 {
            score[t] = o[t] + best;
            back[t] = arg;
        } else {
            score[t] = o[t];
        }
    }
    // Start from the best-scoring frame within the last period.
    let tail = (n as f32 - period).max(0.0) as usize;
    let mut t = (tail..n).max_by(|&a, &b| score[a].partial_cmp(&score[b]).unwrap()).unwrap_or(n - 1);
    let mut beats = vec![t];
    while back[t] != usize::MAX {
        t = back[t];
        beats.push(t);
    }
    beats.reverse();
    // The path extends past the music at either end through frames with no
    // onset: an empty frame one period after the last beat scores almost as
    // well as the beat itself. Drop such end beats (as librosa does); on a
    // short loop a phantom beat at the very end would also skew the tempo.
    let weak = 0.5 * (o.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
    while beats.len() > 2 && o[beats[beats.len() - 1]] < weak {
        beats.pop();
    }
    while beats.len() > 2 && o[beats[0]] < weak {
        beats.remove(0);
    }
    beats
}

/// Moves each beat onto the steepest energy rise within ±`radius` samples,
/// so slices start right before the attack instead of mid-transient.
fn snap_to_attacks(mono: &[f32], beats: &mut [usize], radius: usize, sr: u32) {
    let win = ((sr as f32) * 0.003) as usize + 1;
    for b in beats.iter_mut() {
        let lo = b.saturating_sub(radius + win);
        let hi = (*b + radius + win).min(mono.len());
        if hi <= lo + 2 * win {
            continue;
        }
        let mut energy = Vec::with_capacity(hi - lo);
        let mut acc = 0.0f32;
        for i in lo..hi {
            acc += mono[i] * mono[i];
            if i >= lo + win {
                acc -= mono[i - win] * mono[i - win];
            }
            energy.push(acc.max(0.0));
        }
        let mut best = *b;
        let mut best_rise = 0.0f32;
        for k in win..energy.len() {
            let i = lo + k;
            if i + radius < *b || i > *b + radius {
                continue;
            }
            let rise = energy[k] - energy[k - win];
            if rise > best_rise {
                best_rise = rise;
                best = i.saturating_sub(win);
            }
        }
        *b = best;
    }
}

fn least_squares_period(beats: &[usize]) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let n = beats.len() as f64;
    let mx = (n - 1.0) / 2.0;
    let my = beats.iter().map(|&b| b as f64).sum::<f64>() / n;
    let mut num = 0.0;
    let mut den = 0.0;
    for (i, &b) in beats.iter().enumerate() {
        let dx = i as f64 - mx;
        num += dx * (b as f64 - my);
        den += dx * dx;
    }
    if den > 0.0 {
        Some(num / den)
    } else {
        None
    }
}

pub fn analyze(st: &Stereo, sr: u32, bpm_hint: Option<f32>) -> Analysis {
    let duration = st.len() as f32 / sr as f32;
    let lufs = integrated_lufs(st, sr);
    let tp = true_peak_db(st);
    let mono = st.mid();
    let env = onset_envelope(&mono, sr);
    let fps = sr as f32 / env.hop as f32;

    let mut out = Analysis {
        bpm: bpm_hint.unwrap_or(120.0),
        confidence: 0.0,
        beats: vec![],
        downbeat: 0,
        lufs,
        true_peak_db: tp,
        duration,
    };
    let estimate = match bpm_hint {
        Some(bpm) if bpm > 20.0 => Some((60.0 * fps / bpm, 1.0)),
        _ => estimate_period(&env.strength, fps),
    };
    let Some((period, confidence)) = estimate else {
        return out;
    };
    let frames = track_beats(&env.strength, period);
    if frames.len() < 2 {
        out.bpm = 60.0 * fps / period;
        out.confidence = confidence;
        return out;
    }

    let mut beats: Vec<usize> = frames
        .iter()
        .map(|&t| env.sample(t).min(st.len().saturating_sub(1)))
        .collect();
    snap_to_attacks(&mono, &mut beats, env.hop, sr);
    beats.dedup();

    // Drop beats in leading/trailing silence.
    let floor = 1e-4f32;
    let loud = |b: usize| {
        let a = b.saturating_sub(env.hop * 4);
        let z = (b + env.hop * 4).min(mono.len());
        mono[a..z].iter().any(|x| x.abs() > floor)
    };
    while beats.len() > 2 && !loud(beats[0]) {
        beats.remove(0);
    }
    while beats.len() > 2 && !loud(*beats.last().unwrap()) {
        beats.pop();
    }

    let bpm = match bpm_hint {
        Some(b) if b > 20.0 => b,
        _ => least_squares_period(&beats)
            .map(|p| (60.0 * sr as f64 / p) as f32)
            .unwrap_or(60.0 * fps / period),
    };

    // Downbeat: the beat phase (mod 4) with the most low-band onset energy.
    let mut phase_score = [0.0f32; 4];
    for (i, &b) in beats.iter().enumerate() {
        let t = env.frame_at(b);
        let a = t.saturating_sub(2);
        let z = (t + 3).min(env.low.len());
        let e = env.low[a..z].iter().cloned().fold(0.0f32, f32::max);
        phase_score[i % 4] += e;
    }
    let downbeat = (0..4)
        .max_by(|&a, &b| phase_score[a].partial_cmp(&phase_score[b]).unwrap())
        .unwrap_or(0);

    out.bpm = bpm;
    out.confidence = confidence;
    out.beats = beats.into_iter().map(|b| b as u32).collect();
    out.downbeat = downbeat as u32;
    out
}
