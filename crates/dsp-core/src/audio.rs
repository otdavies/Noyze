//! The buffer every stage reads and writes: two equal-length channels.
//! Mono sources enter as L == R, so all processing is stereo-native and every
//! timing decision (slices, grains, loop points) is made once for both sides.

#[derive(Clone, Debug, Default)]
pub struct Stereo {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl Stereo {
    pub fn new(l: Vec<f32>, r: Vec<f32>) -> Self {
        let n = l.len().min(r.len());
        let (mut l, mut r) = (l, r);
        l.truncate(n);
        r.truncate(n);
        Self { l, r }
    }

    /// Builds a stereo buffer from a host channel pair; an empty right channel means mono.
    pub fn from_channels(l: &[f32], r: &[f32]) -> Self {
        if r.len() == l.len() {
            Self::new(l.to_vec(), r.to_vec())
        } else {
            Self::new(l.to_vec(), l.to_vec())
        }
    }

    pub fn zeros(n: usize) -> Self {
        Self { l: vec![0.0; n], r: vec![0.0; n] }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.l.len()
    }

    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }

    pub fn mid(&self) -> Vec<f32> {
        self.l.iter().zip(&self.r).map(|(a, b)| 0.5 * (a + b)).collect()
    }

    pub fn channels_mut(&mut self) -> [&mut Vec<f32>; 2] {
        [&mut self.l, &mut self.r]
    }

    /// Mean-square energy over both channels.
    pub fn mean_square(&self) -> f64 {
        if self.is_empty() {
            return 0.0;
        }
        let s: f64 = self
            .l
            .iter()
            .chain(&self.r)
            .map(|&x| (x as f64) * (x as f64))
            .sum();
        s / (2 * self.len()) as f64
    }

    pub fn peak(&self) -> f32 {
        self.l.iter().chain(&self.r).fold(0.0f32, |m, &x| m.max(x.abs()))
    }

    pub fn scale(&mut self, g: f32) {
        for x in self.l.iter_mut().chain(self.r.iter_mut()) {
            *x *= g;
        }
    }

    pub fn resize(&mut self, n: usize) {
        self.l.resize(n, 0.0);
        self.r.resize(n, 0.0);
    }

    pub fn slice(&self, start: usize, end: usize) -> Stereo {
        let end = end.min(self.len());
        let start = start.min(end);
        Stereo { l: self.l[start..end].to_vec(), r: self.r[start..end].to_vec() }
    }

    pub fn interleave(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len() * 2);
        for (a, b) in self.l.iter().zip(&self.r) {
            out.push(*a);
            out.push(*b);
        }
        out
    }

    pub fn is_finite(&self) -> bool {
        self.l.iter().chain(&self.r).all(|x| x.is_finite())
    }
}

#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn gain_to_db(g: f32) -> f32 {
    20.0 * g.max(1e-12).log10()
}

/// log2 approximation (|error| < 2e-5), for per-sample gain computers.
/// Splits off the exponent, then ln(m) = 2 atanh(t), t = (m-1)/(m+1) in [0, 1/3).
#[inline]
pub fn fast_log2(x: f32) -> f32 {
    let x = x.max(1e-30);
    let bits = x.to_bits();
    let e = ((bits >> 23) & 0xff) as f32 - 127.0;
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000); // [1, 2)
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let ln_m = 2.0 * t * (1.0 + t2 * (1.0 / 3.0 + t2 * (0.2 + t2 * (1.0 / 7.0 + t2 / 9.0))));
    e + ln_m * std::f32::consts::LOG2_E
}

/// 2^x approximation (relative error < 2e-5).
#[inline]
pub fn fast_exp2(x: f32) -> f32 {
    let x = x.clamp(-126.0, 126.0);
    let xi = x.floor();
    let f = x - xi;
    let p = 1.0
        + f * (0.693_147_2
            + f * (0.240_226_5 + f * (0.055_504_11 + f * (0.009_618_129 + f * (0.001_333_355 + f * 0.000_154_035)))));
    p * f32::from_bits(((xi as i32 + 127) as u32) << 23)
}

#[inline]
pub fn fast_gain_to_db(g: f32) -> f32 {
    6.020_6 * fast_log2(g)
}

#[inline]
pub fn fast_db_to_gain(db: f32) -> f32 {
    fast_exp2(db * 0.166_096_4)
}

/// Gain that brings `processed` back to the energy of `reference`.
/// Used by stages whose job is tone, not level, so toggling them is a fair comparison.
pub fn energy_match_gain(reference: f64, processed: f64) -> f32 {
    if processed <= 1e-20 || reference <= 1e-20 {
        1.0
    } else {
        (reference / processed).sqrt() as f32
    }
}

/// One-pole smoothing coefficient for a time constant in milliseconds.
#[inline]
pub fn one_pole_coeff(ms: f32, sr: u32) -> f32 {
    let samples = (ms.max(0.01) * 0.001 * sr as f32).max(1.0);
    (-1.0 / samples).exp()
}

/// Raised-cosine fade value for t in [0, 1]: 0 → 1. Pairs with `1 - x` to sum to unity.
#[inline]
pub fn raised_cosine(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    0.5 - 0.5 * (std::f32::consts::PI * t).cos()
}

/// Cubic Hermite interpolation at a fractional index; reads outside the buffer are zero.
#[inline]
pub fn hermite(buf: &[f32], pos: f64) -> f32 {
    let i = pos.floor();
    let frac = (pos - i) as f32;
    let i = i as isize;
    let n = buf.len() as isize;
    let get = |k: isize| if k >= 0 && k < n { buf[k as usize] } else { 0.0 };
    let (y0, y1, y2, y3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * frac + c2) * frac + c1) * frac + y1
}

/// Deterministic xorshift RNG so renders are reproducible from a seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(0x2545_F491_4F6C_DD1D) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
}
