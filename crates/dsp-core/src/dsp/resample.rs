//! Band-limited arbitrary-ratio resampling (Kaiser-windowed sinc).
//! Used for varispeed tempo and for the resample half of pitch shifting.

use std::sync::OnceLock;

/// Zero crossings on each side of the kernel.
const ZC: usize = 16;
/// Table entries per zero crossing (linear interpolation between them).
const OS: usize = 512;
const KAISER_BETA: f64 = 9.0;
/// Passband edge as a fraction of the lower Nyquist.
const PASSBAND: f64 = 0.94;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x * 0.5;
    for k in 1..50 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < sum * 1e-12 {
            break;
        }
    }
    sum
}

pub fn kaiser(t: f64, beta: f64) -> f64 {
    // t in [-1, 1]
    if t.abs() >= 1.0 {
        return 0.0;
    }
    bessel_i0(beta * (1.0 - t * t).sqrt()) / bessel_i0(beta)
}

fn table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=ZC * OS + 1)
            .map(|i| {
                let d = i as f64 / OS as f64;
                let sinc = if d == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d)
                };
                (sinc * kaiser(d / ZC as f64, KAISER_BETA)) as f32
            })
            .collect()
    })
}

#[inline]
fn kernel(table: &[f32], d: f64) -> f32 {
    let pos = d.abs() * OS as f64;
    let i = pos as usize;
    if i >= ZC * OS {
        return 0.0;
    }
    let frac = (pos - i as f64) as f32;
    table[i] + (table[i + 1] - table[i]) * frac
}

/// Kernel phases in the polyphase bank (linear interpolation between neighbours).
const PHASES: usize = 256;

/// Reads `l` and `r` at `speed` input samples per output sample, producing `out_len`
/// samples each. speed > 1 plays faster (higher pitch, shorter) and the kernel
/// narrows to prevent aliasing. Kernel weights come from a polyphase bank built
/// once per call and are shared by both channels.
pub fn resample_pair(l: &[f32], r: &[f32], speed: f64, out_len: usize) -> (Vec<f32>, Vec<f32>) {
    if (speed - 1.0).abs() < 1e-9 {
        let (mut a, mut b) = (l.to_vec(), r.to_vec());
        a.resize(out_len, 0.0);
        b.resize(out_len, 0.0);
        return (a, b);
    }
    let table = table();
    let fc = PASSBAND * (1.0 / speed).min(1.0);
    let hw = (ZC as f64 / fc).ceil() as usize;
    let taps = 2 * hw;
    // bank[p * taps + m]: weight of input (center - hw + 1 + m) at fractional offset p / PHASES.
    let mut bank = vec![0.0f32; (PHASES + 1) * taps];
    for p in 0..=PHASES {
        let frac = p as f64 / PHASES as f64;
        for m in 0..taps {
            let d = (m as f64 - (hw as f64 - 1.0) - frac) * fc;
            bank[p * taps + m] = kernel(table, d) * fc as f32;
        }
    }
    let n = l.len().min(r.len());
    let mut coeff = vec![0.0f32; taps];
    let mut yl = Vec::with_capacity(out_len);
    let mut yr = Vec::with_capacity(out_len);
    for j in 0..out_len {
        let pos = j as f64 * speed;
        let center = pos.floor();
        let pf = (pos - center) * PHASES as f64;
        let p0 = (pf as usize).min(PHASES - 1);
        let w = (pf - p0 as f64) as f32;
        let (b0, b1) = (&bank[p0 * taps..(p0 + 1) * taps], &bank[(p0 + 1) * taps..(p0 + 2) * taps]);
        for ((c, &a), &b) in coeff.iter_mut().zip(b0).zip(b1) {
            *c = a + (b - a) * w;
        }
        let k0 = center as isize - hw as isize + 1;
        let (mut al, mut ar) = (0.0f32, 0.0f32);
        if k0 >= 0 && k0 as usize + taps <= n {
            let k0 = k0 as usize;
            al = super::dot(&coeff, &l[k0..k0 + taps]);
            ar = super::dot(&coeff, &r[k0..k0 + taps]);
        } else {
            for (m, c) in coeff.iter().enumerate() {
                let k = k0 + m as isize;
                if k >= 0 && (k as usize) < n {
                    al += c * l[k as usize];
                    ar += c * r[k as usize];
                }
            }
        }
        yl.push(al);
        yr.push(ar);
    }
    (yl, yr)
}
