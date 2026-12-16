//! Saturation with three characters, 4x oversampled (two zero-phase halfband stages).
//!
//! The wet signal is energy-matched to the dry, so drive changes character,
//! not loudness, and the mix control blends two equally loud signals.

use crate::audio::{db_to_gain, energy_match_gain, Stereo};
use crate::config::{SaturateConfig, SaturationCharacter};
use crate::dsp::biquad::{Biquad, BUTTERWORTH_Q};
use crate::dsp::oversample::{down2, up2, Halfband};

/// tanh via a 7th-order Lambert continued fraction (error < 2e-7 for |x| < 4.97, exact clamp beyond).
#[inline]
fn fast_tanh(x: f32) -> f32 {
    if x.abs() >= 4.97 {
        return x.signum();
    }
    let x2 = x * x;
    let num = x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
    let den = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + x2 * 28.0));
    (num / den).clamp(-1.0, 1.0)
}

#[inline]
fn shape(x: f32, character: SaturationCharacter) -> f32 {
    match character {
        SaturationCharacter::Tape => fast_tanh(x),
        SaturationCharacter::Tube => {
            // Asymmetric curve: even harmonics. Bias offset removed so silence stays silent.
            const B: f32 = 0.35;
            const TANH_B: f32 = 0.336_376_4;
            fast_tanh(x + B) - TANH_B
        }
        SaturationCharacter::Clip => {
            let x4 = x * x * x * x;
            x / (1.0 + x4).sqrt().sqrt()
        }
    }
}

fn saturate_channel(x: &[f32], drive: f32, character: SaturationCharacter, sr: u32, tone: f32) -> Vec<f32> {
    let mut up = up2(&up2(x, Halfband::Steep), Halfband::Wide);
    for v in up.iter_mut() {
        *v = shape(*v * drive, character);
    }
    let mut y = down2(&down2(&up, Halfband::Wide), Halfband::Steep);
    let mut dc = Biquad::highpass(sr, 8.0, BUTTERWORTH_Q);
    let mut tilt = if tone.abs() > 0.01 {
        Some(Biquad::high_shelf(sr, 3500.0, BUTTERWORTH_Q, (tone * 6.0) as f64))
    } else {
        None
    };
    for v in y.iter_mut() {
        let mut s = dc.tick(*v);
        if let Some(t) = tilt.as_mut() {
            s = t.tick(s);
        }
        *v = s;
    }
    y
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &SaturateConfig) {
    let mix = cfg.mix.clamp(0.0, 1.0);
    if mix < 1e-3 {
        return;
    }
    let drive = db_to_gain(cfg.drive.clamp(0.0, 36.0));
    let tone = cfg.tone.clamp(-1.0, 1.0);
    let mut wet = Stereo {
        l: saturate_channel(&st.l, drive, cfg.character, sr, tone),
        r: saturate_channel(&st.r, drive, cfg.character, sr, tone),
    };
    wet.scale(energy_match_gain(st.mean_square(), wet.mean_square()));
    for i in 0..st.len() {
        st.l[i] += (wet.l[i] - st.l[i]) * mix;
        st.r[i] += (wet.r[i] - st.r[i]) * mix;
    }
}
