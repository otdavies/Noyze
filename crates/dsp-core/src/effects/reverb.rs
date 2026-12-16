//! True-stereo FDN reverb.
//!
//! Input (highpassed, predelayed) is spread over 8 channels, diffused by four
//! Hadamard steps of short random delays, then fed into an 8-line feedback
//! delay network with a Householder matrix, per-line RT60 gains, in-loop
//! damping and slow delay modulation (no metallic ringing). The wet signal is
//! energy-calibrated against the dry so `mix` means the same at every size.

use crate::audio::{energy_match_gain, Rng, Stereo};
use crate::config::ReverbConfig;
use crate::dsp::biquad::{Biquad, BUTTERWORTH_Q};
use std::f32::consts::{FRAC_PI_2, TAU};

const CH: usize = 8;

/// Seconds of tail to render after the input ends.
pub fn tail_seconds(cfg: &ReverbConfig) -> f32 {
    (cfg.decay.clamp(0.1, 20.0) * 1.1 + cfg.predelay.max(0.0) / 1000.0).min(15.0)
}

fn hadamard(x: &mut [f32; CH]) {
    let mut h = 1;
    while h < CH {
        for i in (0..CH).step_by(h * 2) {
            for j in i..i + h {
                let (a, b) = (x[j], x[j + h]);
                x[j] = a + b;
                x[j + h] = a - b;
            }
        }
        h *= 2;
    }
    let s = 1.0 / (CH as f32).sqrt();
    x.iter_mut().for_each(|v| *v *= s);
}

fn householder(x: &mut [f32; CH]) {
    let s = x.iter().sum::<f32>() * (2.0 / CH as f32);
    x.iter_mut().for_each(|v| *v -= s);
}

/// Power-of-two circular delay line (index wrap is a mask, not a division).
struct Line {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        let size = (len + 4).next_power_of_two();
        Self { buf: vec![0.0; size], mask: size - 1, pos: 0 }
    }

    #[inline]
    fn read_int(&self, delay: usize) -> f32 {
        self.buf[(self.pos.wrapping_sub(delay)) & self.mask]
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let i = delay as usize;
        let f = delay - i as f32;
        let a = self.read_int(i);
        let b = self.read_int(i + 1);
        a + (b - a) * f
    }

    #[inline]
    fn write(&mut self, x: f32) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x;
    }
}

struct Diffuser {
    lines: Vec<Line>,
    delays: [usize; CH],
    flips: [f32; CH],
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &ReverbConfig) {
    let mix = cfg.mix.clamp(0.0, 1.0);
    if mix < 1e-3 {
        return;
    }
    let srf = sr as f32;
    let size = cfg.size.clamp(0.0, 1.0);
    let rt60 = cfg.decay.clamp(0.1, 20.0);
    let damping = cfg.damping.clamp(0.0, 1.0);
    let mut rng = Rng::new(0x5eed);

    // Diffusion: four steps, each half as long as the previous.
    let mut step_ms = 12.0 + 38.0 * size;
    let mut diffusers: Vec<Diffuser> = Vec::new();
    for _ in 0..4 {
        let range = step_ms * 0.001 * srf;
        let mut delays = [1usize; CH];
        let mut flips = [1.0f32; CH];
        for c in 0..CH {
            let lo = range * c as f32 / CH as f32;
            let hi = range * (c + 1) as f32 / CH as f32;
            delays[c] = ((lo + rng.next_f32() * (hi - lo)) as usize).max(1);
            flips[c] = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
        }
        diffusers.push(Diffuser { lines: delays.iter().map(|&d| Line::new(d)).collect(), delays, flips });
        step_ms *= 0.5;
    }

    // Feedback network: lengths spread over one octave above the room size.
    let room_ms = 35.0 + 95.0 * size;
    let mod_depth = 0.0006 * srf * (0.3 + size);
    let base: Vec<f32> = (0..CH)
        .map(|c| room_ms * 0.001 * srf * 2f32.powf(c as f32 / CH as f32) * (0.97 + 0.06 * rng.next_f32()))
        .collect();
    let mut lines: Vec<Line> = base.iter().map(|&d| Line::new((d + mod_depth) as usize + 4)).collect();
    let gains: Vec<f32> = base.iter().map(|&d| 10f32.powf(-3.0 * d / (rt60 * srf))).collect();
    let mod_rate: Vec<f32> = (0..CH).map(|_| (0.12 + 0.5 * rng.next_f32()) * TAU / srf).collect();
    let mut mod_phase: Vec<f32> = (0..CH).map(|_| rng.next_f32() * TAU).collect();
    let mut mod_now = [0.0f32; CH];
    let mut mod_next = [0.0f32; CH];
    let damp_hz = 18_000.0 * (1.0 - damping).powi(2) + 1_200.0;
    let damp_c = (-TAU * damp_hz / srf).exp();
    let mut damp_state = [0.0f32; CH];

    let predelay = (cfg.predelay.clamp(0.0, 500.0) * 0.001 * srf) as usize;
    let mut pre = Line::new(predelay + 2);
    let mut hp_l = Biquad::highpass(sr, 140.0, BUTTERWORTH_Q);
    let mut hp_r = Biquad::highpass(sr, 140.0, BUTTERWORTH_Q);
    let mut pre_r = Line::new(predelay + 2);

    let n = st.len();
    let mut wet = Stereo::zeros(n);
    let mut fb = [0.0f32; CH];
    for i in 0..n {
        let (il, ir) = (hp_l.tick(st.l[i]), hp_r.tick(st.r[i]));
        pre.write(il);
        pre_r.write(ir);
        let (pl, pr) = if predelay > 0 { (pre.read_int(predelay), pre_r.read_int(predelay)) } else { (il, ir) };

        let mut x = [0.0f32; CH];
        for c in 0..CH {
            let s = if c % 2 == 0 { pl } else { pr };
            x[c] = if c % 4 < 2 { s } else { -s };
        }
        for d in diffusers.iter_mut() {
            let mut y = [0.0f32; CH];
            for c in 0..CH {
                d.lines[c].write(x[c]);
                y[c] = d.lines[c].read_int(d.delays[c]) * d.flips[c];
            }
            hadamard(&mut y);
            x = y;
        }

        let mut out = [0.0f32; CH];
        for c in 0..CH {
            if i % 16 == 0 {
                mod_phase[c] += mod_rate[c] * 16.0;
                if mod_phase[c] > TAU {
                    mod_phase[c] -= TAU;
                }
                mod_now[c] = mod_next[c];
                mod_next[c] = mod_depth * mod_phase[c].sin();
            }
            let m = mod_now[c] + (mod_next[c] - mod_now[c]) * ((i % 16) as f32 / 16.0);
            let v = lines[c].read(base[c] + m);
            damp_state[c] = v + (damp_state[c] - v) * damp_c;
            out[c] = damp_state[c] * gains[c];
        }
        fb.copy_from_slice(&out);
        householder(&mut fb);
        for c in 0..CH {
            lines[c].write(fb[c] + x[c]);
        }

        let early = 0.35;
        let (mut wl, mut wr) = (0.0, 0.0);
        for c in 0..CH {
            let v = out[c] + early * x[c];
            if c % 2 == 0 {
                wl += v;
            } else {
                wr += v;
            }
        }
        wet.l[i] = wl;
        wet.r[i] = wr;
    }

    // Wet width in M/S, then calibrate wet energy to the dry.
    let width = cfg.width.clamp(0.0, 1.0);
    for i in 0..n {
        let m = 0.5 * (wet.l[i] + wet.r[i]);
        let s = 0.5 * (wet.l[i] - wet.r[i]) * width;
        wet.l[i] = m + s;
        wet.r[i] = m - s;
    }
    wet.scale(energy_match_gain(st.mean_square(), wet.mean_square()));

    // Equal-power blend.
    let (dry_g, wet_g) = ((mix * FRAC_PI_2).cos(), (mix * FRAC_PI_2).sin());
    for i in 0..n {
        st.l[i] = st.l[i] * dry_g + wet.l[i] * wet_g;
        st.r[i] = st.r[i] * dry_g + wet.r[i] * wet_g;
    }
}
