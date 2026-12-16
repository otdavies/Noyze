# Noyze

Change a song's BPM and key, rework its groove, shape its sound and master it, all in the browser. The DSP is Rust compiled to WebAssembly and runs in a Web Worker. Nothing is uploaded.

**[Launch App](https://otdavies.github.io/Noyze/)**

## What it does

- **Tempo**: detects BPM, beat grid and downbeat. You set a target BPM directly (type it, use the slider or quick ratios, or tap). Stretch keeps pitch, using a phase-locked, transient-preserving, stereo-linked vocoder; Tape changes pitch with speed. You can fix a wrong detection with ×½, ×2, Set… or tap.
- **Pitch**: transposes ±12 semitones with cents, rendered in the same pass as tempo.
- **Beats**: a grid-synced slicer (shuffle, reverse, stutter, half-speed) that preserves length.
- **Tone**: reference Match, a five-band EQ, a sub-octave synth, a transient shaper, 4× oversampled saturation, a harmonic exciter, a bus compressor, and tape wow, flutter and age.
- **Space**: tempo-synced delay, a true-stereo FDN reverb with rendered tails, and mid/side width with mono bass.
- **Output**: bar-aligned seamless loops, and BS.1770 loudness (or keep the source's) into a true-peak limiter.
- **Listening**: gapless A/B, level-matched A/B so you hear the processing rather than the volume change, a mono check, and live peak, RMS and phase meters.
- **Workflow**: undo/redo, factory and user presets, and "vibes" (Slowed + Reverb, Sped Up, Lo-Fi Tape, Club Punch and more), each click rolling a fresh variation.
- **Export**: WAV 24-bit (recommended), 16-bit dithered, or 32-bit float.

## Develop

```bash
cd crates/dsp-core && cargo test --release && wasm-pack build --target web --release
cd web && npm install && npm run dev
cd web && npm test
```

See [CLAUDE.md](CLAUDE.md) for architecture, invariants and how to add an effect.
