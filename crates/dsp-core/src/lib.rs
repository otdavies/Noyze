//! Noyze DSP core. WASM entry points live here; processing order lives in
//! `pipeline.rs`, wire types in `config.rs`.

pub mod analysis;
pub mod audio;
pub mod config;
pub mod dsp;
pub mod effects;
pub mod pipeline;

use audio::Stereo;
use config::{Analysis, ChainConfig};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    static LAST_REPORT: RefCell<String> = RefCell::new(String::from("{}"));
    static CACHE: RefCell<pipeline::StageCache> = RefCell::new(pipeline::StageCache::default());
}

fn js_err(msg: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&msg.to_string())
}

/// Measures tempo, beat grid, downbeat and loudness of a source.
/// `right` may be empty for mono. `bpm_hint` > 0 forces the tempo (user correction).
#[wasm_bindgen]
pub fn analyze(left: &[f32], right: &[f32], sample_rate: u32, bpm_hint: f32) -> Result<String, JsValue> {
    let st = Stereo::from_channels(left, right);
    let hint = if bpm_hint > 0.0 { Some(bpm_hint) } else { None };
    let a = analysis::analyze(&st, sample_rate, hint);
    serde_json::to_string(&a).map_err(js_err)
}

/// Renders the chain. Returns interleaved stereo `[L, R, L, R, ...]`.
/// `progress` is called as `progress(stageName, fraction)`; the render's
/// measurements are available from `last_report()` afterwards.
/// `inputs_id` names the source/reference pair: renders with the same id reuse
/// cached upstream segments whose settings did not change ("" disables caching).
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn process(
    left: &[f32],
    right: &[f32],
    ref_left: &[f32],
    ref_right: &[f32],
    sample_rate: u32,
    config_json: &str,
    analysis_json: &str,
    inputs_id: &str,
    progress: &js_sys::Function,
) -> Result<Vec<f32>, JsValue> {
    let raw: serde_json::Value = serde_json::from_str(config_json).map_err(|e| js_err(format!("Invalid config: {e}")))?;
    let cfg: ChainConfig = serde_json::from_value(raw.clone()).map_err(|e| js_err(format!("Invalid config: {e}")))?;
    let analysis: Analysis =
        serde_json::from_str(analysis_json).map_err(|e| js_err(format!("Invalid analysis: {e}")))?;
    let input = Stereo::from_channels(left, right);
    let reference = if ref_left.is_empty() { None } else { Some(Stereo::from_channels(ref_left, ref_right)) };
    let mut report_progress = |stage: &str, fraction: f32| {
        let _ = progress.call2(&JsValue::NULL, &JsValue::from_str(stage), &JsValue::from_f64(fraction as f64));
    };
    let (out, report) = if inputs_id.is_empty() {
        pipeline::run(input, reference.as_ref(), sample_rate, &cfg, &analysis, &mut report_progress)
    } else {
        let keys = pipeline::CacheKeys::new(&format!("{inputs_id}@{sample_rate}#{analysis_json}"), &raw);
        CACHE.with(|c| {
            let mut cache = c.borrow_mut();
            pipeline::run_cached(
                input,
                reference.as_ref(),
                sample_rate,
                &cfg,
                &analysis,
                Some((&mut cache, &keys)),
                &mut report_progress,
            )
        })
    };
    if !out.is_finite() {
        return Err(js_err("Render produced non-finite samples"));
    }
    let json = serde_json::to_string(&report).map_err(js_err)?;
    LAST_REPORT.with(|r| *r.borrow_mut() = json);
    Ok(out.interleave())
}

/// JSON measurements (loudness, true peak, gain reduction, output beat grid) of the last render.
#[wasm_bindgen]
pub fn last_report() -> String {
    LAST_REPORT.with(|r| r.borrow().clone())
}
