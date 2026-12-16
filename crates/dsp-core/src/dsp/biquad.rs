//! RBJ-cookbook biquads with f64 coefficients and state, so low corner
//! frequencies (20 Hz at 96 kHz) stay quiet and exact at any sample rate.

use std::f64::consts::PI;

pub const BUTTERWORTH_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

struct Params {
    cos: f64,
    alpha: f64,
}

fn params(sr: u32, freq: f64, q: f64) -> Params {
    let nyq = sr as f64 * 0.5;
    let f = freq.clamp(1.0, nyq * 0.98);
    let w0 = 2.0 * PI * f / sr as f64;
    Params { cos: w0.cos(), alpha: w0.sin() / (2.0 * q.max(0.05)) }
}

impl Biquad {
    fn normalized(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }

    /// From normalized coefficients (a0 = 1).
    pub fn from_coeffs(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Self { b0, b1, b2, a1, a2, z1: 0.0, z2: 0.0 }
    }

    pub fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    pub fn lowpass(sr: u32, freq: f64, q: f64) -> Self {
        let p = params(sr, freq, q);
        let b = (1.0 - p.cos) * 0.5;
        Self::normalized(b, 2.0 * b, b, 1.0 + p.alpha, -2.0 * p.cos, 1.0 - p.alpha)
    }

    pub fn highpass(sr: u32, freq: f64, q: f64) -> Self {
        let p = params(sr, freq, q);
        let b = (1.0 + p.cos) * 0.5;
        Self::normalized(b, -2.0 * b, b, 1.0 + p.alpha, -2.0 * p.cos, 1.0 - p.alpha)
    }

    pub fn peak(sr: u32, freq: f64, q: f64, gain_db: f64) -> Self {
        let p = params(sr, freq, q);
        let a = 10f64.powf(gain_db / 40.0);
        Self::normalized(
            1.0 + p.alpha * a,
            -2.0 * p.cos,
            1.0 - p.alpha * a,
            1.0 + p.alpha / a,
            -2.0 * p.cos,
            1.0 - p.alpha / a,
        )
    }

    pub fn low_shelf(sr: u32, freq: f64, q: f64, gain_db: f64) -> Self {
        let p = params(sr, freq, q);
        let a = 10f64.powf(gain_db / 40.0);
        let s = 2.0 * a.sqrt() * p.alpha;
        Self::normalized(
            a * ((a + 1.0) - (a - 1.0) * p.cos + s),
            2.0 * a * ((a - 1.0) - (a + 1.0) * p.cos),
            a * ((a + 1.0) - (a - 1.0) * p.cos - s),
            (a + 1.0) + (a - 1.0) * p.cos + s,
            -2.0 * ((a - 1.0) + (a + 1.0) * p.cos),
            (a + 1.0) + (a - 1.0) * p.cos - s,
        )
    }

    pub fn high_shelf(sr: u32, freq: f64, q: f64, gain_db: f64) -> Self {
        let p = params(sr, freq, q);
        let a = 10f64.powf(gain_db / 40.0);
        let s = 2.0 * a.sqrt() * p.alpha;
        Self::normalized(
            a * ((a + 1.0) + (a - 1.0) * p.cos + s),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * p.cos),
            a * ((a + 1.0) + (a - 1.0) * p.cos - s),
            (a + 1.0) - (a - 1.0) * p.cos + s,
            2.0 * ((a - 1.0) - (a + 1.0) * p.cos),
            (a + 1.0) - (a - 1.0) * p.cos - s,
        )
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y as f32
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// A series of biquads run as one filter.
#[derive(Clone, Debug, Default)]
pub struct Chain(pub Vec<Biquad>);

impl Chain {
    pub fn push(&mut self, b: Biquad) {
        self.0.push(b);
    }

    /// 4th-order Linkwitz-Riley lowpass (two Butterworth sections).
    pub fn lr4_lowpass(sr: u32, freq: f64) -> Self {
        Self(vec![Biquad::lowpass(sr, freq, BUTTERWORTH_Q), Biquad::lowpass(sr, freq, BUTTERWORTH_Q)])
    }

    /// 4th-order Linkwitz-Riley highpass (two Butterworth sections).
    pub fn lr4_highpass(sr: u32, freq: f64) -> Self {
        Self(vec![Biquad::highpass(sr, freq, BUTTERWORTH_Q), Biquad::highpass(sr, freq, BUTTERWORTH_Q)])
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.0.iter_mut().fold(x, |acc, f| f.tick(acc))
    }

    pub fn run(&mut self, buf: &mut [f32]) {
        if self.0.is_empty() {
            return;
        }
        for x in buf.iter_mut() {
            *x = self.tick(*x);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
