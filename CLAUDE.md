# CLAUDE.md — Noyze

## What This Is

Noyze is a browser audio workbench. Load a track; it detects tempo, beat grid, downbeat and loudness. Then change its BPM (pitch held, or tape-style), transpose it, rework its groove, shape its tone and space, and master it to a loudness target. Rust DSP compiled to WASM does all processing in a Web Worker; React renders the UI. Nothing is uploaded.

**Live**: https://otdavies.github.io/Noyze/

## Architecture

```
┌──────────────────────────────────────────┐
│ React UI (web/src/)                      │  App state, player, editors, meters
├──────────────────────────────────────────┤
│ DspClient (dsp/client.ts) ⇄ Worker       │  Coalesced renders, job ids, holds source
├──────────────────────────────────────────┤
│ Rust/WASM (crates/dsp-core/)             │  analyze(), process(), stage cache
└──────────────────────────────────────────┘
```

Flow: file → `decodeAudioData` → `DspClient.setSource` (channels sent to the worker once) → `analyze` → Analysis. After that, every config change → `render(config, analysis)` → interleaved stereo + Report → `Player.setProcessed` (crossfaded in if playing, never autoplayed).

## Build & Run

```bash
cd crates/dsp-core && cargo test --release          # native DSP tests (16)
cd crates/dsp-core && wasm-pack build --target web --release   # web/ imports pkg/
cd web && npm install && npm run dev
cd web && npm test                                  # registry, protocol, WAV, real-WASM contract
cd web && npm run build                             # tsc + vite
cargo test --release --test bench -- --ignored --nocapture   # 3-min benchmark
```

**CI/CD**: `.github/workflows/deploy.yml` runs native tests, builds WASM, runs web tests, builds, and deploys to GitHub Pages on push to `main`.

## Critical Invariants

### 1. The registry is the single source of truth (web side)

`web/src/dsp/effectRegistry.ts` defines every effect: id, section, parameter keys, ranges, defaults, display format, slider scaling, and summary. The UI, presets, vibes, validation (`normalizeConfig`) and the `ChainConfig` type all derive from it. **Registry order is processing order.**

### 2. Rust config structs mirror the registry exactly

`crates/dsp-core/src/config.rs` has one struct per effect with **no defaults**: the registry always sends complete configs, and Rust rejects incomplete or mistyped ones instead of guessing. JSON is camelCase on both sides via `#[serde(rename_all = "camelCase")]`; there is no conversion layer. `web/src/test/contract.test.ts` parses `config.rs` and `pipeline.rs` and fails if names or order drift, and it renders every registry default through the real WASM build.

### 3. null = disabled

An effect is on when its `ChainConfig` field is an object and off when it is `null`. Never `undefined`, never "zeroed".

### 4. Stereo-native, timing decided once

Audio is a `Stereo { l, r }` buffer end to end. Every time-domain decision is computed once and applied to both channels: beat edits, vocoder phase rotation, wow/flutter, and limiter gain. That keeps the stereo image intact. Mono input is duplicated, and output is always interleaved `[L,R,L,R,…]`.

### 5. Processing order lives in `pipeline.rs`

```
TIME   (cached)  beats → tempo/pitch (one vocoder pass + one resample)
TONE   (cached)  match → eq → sub → punch → saturate → air → glue → tape
SPACE            delay → reverb → width   (tails rendered past the end)
OUTPUT           loop → master  (or a −0.3 dBTP safety limiter when master is null)
```

`StageCache` keeps the TIME and TONE results, keyed by inputs id + analysis + the relevant config sections. A reverb tweak does not re-run the time stretch.

### 6. Level is managed once, at the end

There is no peak normalization anywhere. Stages that change tone (saturate, glue, punch, reverb wet) are energy-matched to their input, so their knobs change character, not volume. Master sets BS.1770 integrated loudness (or keeps the source's) into a lookahead true-peak limiter. With master off, only a −0.3 dBTP safety limiter runs. Effects must never normalize their own output.

### 7. Timeline flows with the audio

`Analysis` holds bpm, beats (in samples), downbeat, lufs and true peak. The pipeline's `Timeline` is retimed by the tempo stage and cropped by loop, and the Report returns the output grid, so the waveform grid always matches what you hear. A tempo ratio is target BPM / detected BPM. Fixing a wrong detection re-analyzes with `bpmHint`.

### 8. Stale renders never show

`DspClient` gives every request a job number. While a render runs, newer requests replace a single pending slot (latest wins). Results, progress and errors for anything but the latest job are dropped. A new source replaces the worker, which also clears the WASM cache.

### 9. Monitoring is not export

Level-matched A/B (`LU Match`), mono and loop only affect the player's monitor path. Export writes the rendered buffer exactly: 24-bit or 16-bit with TPDF dither, or 32-bit float.

## How to Add an Effect

1. `crates/dsp-core/src/effects/foo.rs`: `pub fn process(st: &mut Stereo, sr: u32, cfg: &FooConfig, …)`. Process both channels and share any time-varying decision between them. Don't normalize.
2. `effects/mod.rs`: `pub mod foo;`
3. `config.rs`: `FooConfig` with `#[derive(Deserialize, Clone, Debug)]` and `#[serde(rename_all = "camelCase")]`, plus `pub foo: Option<FooConfig>` in `ChainConfig`.
4. `pipeline.rs`: dispatch in the right segment, add `"foo"` to `STAGES`, and add it to `TONE_KEYS`/`TIME_KEYS` if it is in a cached segment.
5. `web/src/dsp/effectRegistry.ts`: one entry, placed at its processing position, with every field of `FooConfig`.
6. Run `cargo test --release` and `npm test`. The contract test tells you if anything disagrees.

No UI code is needed: rack, editor, presets and validation all come from the registry. Custom editors (like the tempo editor) are opted into with `editor:`.

## Code Map

```
crates/dsp-core/src/
  lib.rs           WASM entry: analyze, process (cache-aware), last_report
  pipeline.rs      stage order, Timeline, StageCache, run_cached
  config.rs        wire types: ChainConfig, effect configs, Analysis, Report
  analysis.rs      onset flux → tempo (autocorr + prior) → Ellis DP beats → downbeat
  audio.rs         Stereo buffer, dB helpers, fast log/exp, hermite, Rng
  dsp/             biquad (RBJ, LR4), fft (realfft, convolution), loudness
                   (BS.1770 + true peak), oversample (halfband), resample (polyphase sinc)
  effects/         one file per effect; timepitch.rs is the phase-locked vocoder
crates/dsp-core/tests/dsp.rs   bypass bit-exact, tempo accuracy, pitch, loudness, limiter, cache
web/src/
  App.tsx          all app state, render scheduling, shortcuts, layout
  audio/player.ts  Web Audio graph: crossfaded voices, trims, mono fold, analysers
  audio/wav.ts     WAV encoder with TPDF dither
  dsp/effectRegistry.ts  SSoT for effects
  dsp/client.ts    worker client (coalescing, job ids)
  dsp/worker.ts    holds source/reference, calls WASM
  dsp/vibes.ts     vibe specs → random rolls; factory presets are vibe centres
  dsp/presets.ts   factory + localStorage presets (validated on load)
  components/      Rack, EffectEditor, TempoEditor, Waveform, Meters, Transport, Library, Controls
  hooks/useHistory.ts    undo/redo with drag coalescing
  test/            registry, client protocol, WAV, WASM contract
```

## Conventions

- All app-level state lives in `App.tsx`. Component-local state is for UI only (menus, typed values, tap timing).
- Tailwind only. Palette and fonts (IBM Plex Sans/Mono, tabular numerals) are in `tailwind.config.ts`: graphite `ink-*`, mint for "on", amber for transport and attention, `hot` for overload. Corners are 4 px, surfaces flat.
- Controls: drag (Shift = fine), click a value to type it, double-click to reset, arrow keys to nudge. Frequency and time parameters use log travel.
- Shortcuts: Space play/pause, Home restart, A compare, L loop, M mono, T tap tempo, Ctrl+Z / Ctrl+Shift+Z.
- Don't add dependencies without a reason. Runtime deps are React only; Rust uses serde, realfft, wasm-bindgen and js-sys.
- On Windows, write Rust sources as UTF-8 with LF line endings. CR breaks doc comments.

## What NOT to Do

- Don't normalize inside effects, and don't process L and R with independent timing.
- Don't give Rust config structs defaults or make fields optional. Fix the registry instead.
- Don't use `undefined` for a disabled effect.
- Don't process on the main thread.
- Don't autoplay after an edit or a render.
