//! Tape: wow and flutter as a smoothly modulated read position, plus age
//! (high-frequency loss and a low head bump). The same modulation is applied
//! to both channels, as on a real transport, so the image stays put.

use crate::audio::{hermite, Rng, Stereo};
use crate::config::TapeConfig;
use crate::dsp::biquad::{Biquad, Chain, BUTTERWORTH_Q};
use std::f64::consts::TAU;

pub fn process(st: &mut Stereo, sr: u32, cfg: &TapeConfig) {
    let wow = cfg.wow.clamp(0.0, 1.0) as f64;
    let flutter = cfg.flutter.clamp(0.0, 1.0) as f64;
    let age = cfg.age.clamp(0.0, 1.0);
    let srf = sr as f64;

    if wow > 1e-4 || flutter > 1e-4 {
        // Wow: three slow, incommensurate partials with random phases (max ±2.5 ms).
        // Flutter: two fast partials (max ±0.12 ms).
        let mut rng = Rng::new(7);
        let mut ph = || rng.next_f32() as f64 * TAU;
        let wow_parts = [(0.31, 0.5, ph()), (0.53, 0.3, ph()), (0.87, 0.2, ph())];
        let flut_parts = [(6.1, 0.65, ph()), (9.7, 0.35, ph())];
        let wow_depth = wow * 0.0025 * srf;
        let flut_depth = flutter * 0.00012 * srf;
        let n = st.len();
        let (src_l, src_r) = (st.l.clone(), st.r.clone());
        // Offsets are evaluated every 32 samples and interpolated (fastest partial is < 10 Hz).
        const CTRL: usize = 32;
        let offset_at = |i: usize| -> f64 {
            let t = i as f64 / srf;
            let w: f64 = wow_parts.iter().map(|(f, a, p)| a * (TAU * f * t + p).sin()).sum();
            let fl: f64 = flut_parts.iter().map(|(f, a, p)| a * (TAU * f * t + p).sin()).sum();
            w * wow_depth + fl * flut_depth
        };
        let (mut o0, mut o1) = (offset_at(0), offset_at(CTRL));
        for i in 0..n {
            if i % CTRL == 0 && i > 0 {
                o0 = o1;
                o1 = offset_at(i + CTRL);
            }
            let off = o0 + (o1 - o0) * ((i % CTRL) as f64 / CTRL as f64);
            let pos = (i as f64 + off).clamp(0.0, (n - 1) as f64);
            st.l[i] = hermite(&src_l, pos);
            st.r[i] = hermite(&src_r, pos);
        }
    }

    if age > 1e-3 {
        let cutoff = 20_000.0 * (1.0 - age as f64 * 0.7);
        let mut proto = Chain::default();
        proto.push(Biquad::peak(sr, 90.0, 0.9, age as f64 * 2.5));
        if cutoff < srf * 0.45 {
            proto.push(Biquad::lowpass(sr, cutoff, BUTTERWORTH_Q));
        }
        for ch in st.channels_mut() {
            proto.clone().run(ch);
        }
    }
}
