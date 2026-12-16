//! Real FFT helpers on top of `realfft`, with cached plans and scratch buffers.

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::cell::RefCell;
use std::sync::Arc;

pub type C32 = Complex32;

thread_local! {
    static PLANNER: RefCell<RealFftPlanner<f32>> = RefCell::new(RealFftPlanner::new());
}

/// A forward/inverse real FFT pair of one size, with scratch space.
pub struct RealFft {
    pub n: usize,
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    scratch_fwd: Vec<C32>,
    scratch_inv: Vec<C32>,
}

impl RealFft {
    pub fn new(n: usize) -> Self {
        let (fwd, inv) = PLANNER.with(|p| {
            let mut p = p.borrow_mut();
            (p.plan_fft_forward(n), p.plan_fft_inverse(n))
        });
        let scratch_fwd = fwd.make_scratch_vec();
        let scratch_inv = inv.make_scratch_vec();
        Self { n, fwd, inv, scratch_fwd, scratch_inv }
    }

    pub fn bins(&self) -> usize {
        self.n / 2 + 1
    }

    /// Forward transform; `input` (length n) is used as scratch and clobbered.
    pub fn forward(&mut self, input: &mut [f32], spectrum: &mut [C32]) {
        self.fwd
            .process_with_scratch(input, spectrum, &mut self.scratch_fwd)
            .expect("fft size mismatch");
    }

    /// Unnormalized inverse transform (multiply by 1/n for unity round trip).
    /// The DC and Nyquist imaginary parts are zeroed, as a real signal requires.
    pub fn inverse(&mut self, spectrum: &mut [C32], output: &mut [f32]) {
        let last = spectrum.len() - 1;
        spectrum[0].im = 0.0;
        spectrum[last].im = 0.0;
        let _ = self.inv.process_with_scratch(spectrum, output, &mut self.scratch_inv);
    }
}

/// Periodic Hann window (sums to a constant under 50%/75% overlap).
pub fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32)
        .collect()
}

pub fn next_pow2(n: usize) -> usize {
    n.max(1).next_power_of_two()
}

/// Fast convolution of `x` with FIR `h`, returning `x.len()` samples aligned so that
/// `y[n] = (x * h)[n + delay]`. Used for linear-phase filters with `delay = latency`.
pub fn convolve_aligned(x: &[f32], h: &[f32], delay: usize) -> Vec<f32> {
    let n = x.len();
    if n == 0 || h.is_empty() {
        return x.to_vec();
    }
    let block = next_pow2(h.len()).max(4096);
    let m = next_pow2(block + h.len() - 1);
    let mut fft = RealFft::new(m);
    let bins = fft.bins();

    let mut hbuf = vec![0.0f32; m];
    hbuf[..h.len()].copy_from_slice(h);
    let mut hspec = vec![C32::new(0.0, 0.0); bins];
    fft.forward(&mut hbuf, &mut hspec);

    let full = n + h.len();
    let mut acc = vec![0.0f32; full + m];
    let mut tbuf = vec![0.0f32; m];
    let mut spec = vec![C32::new(0.0, 0.0); bins];
    let scale = 1.0 / m as f32;

    let mut start = 0;
    while start < n {
        let end = (start + block).min(n);
        tbuf.iter_mut().for_each(|v| *v = 0.0);
        tbuf[..end - start].copy_from_slice(&x[start..end]);
        fft.forward(&mut tbuf, &mut spec);
        for (s, hs) in spec.iter_mut().zip(&hspec) {
            *s *= *hs;
        }
        fft.inverse(&mut spec, &mut tbuf);
        for (i, v) in tbuf.iter().enumerate() {
            acc[start + i] += v * scale;
        }
        start = end;
    }
    acc[delay..delay + n].to_vec()
}
