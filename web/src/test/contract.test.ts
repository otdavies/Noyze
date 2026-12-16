/**
 * Contract between the TS registry and the Rust crate, checked against the real
 * sources and the real WASM build: names, order, and that every registry config
 * is accepted and renders cleanly.
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import init, { analyze, last_report, process } from '../../../crates/dsp-core/pkg/noyze_dsp.js';
import { type ChainConfig, EFFECTS, type EffectId, defaultParams, initConfig } from '../dsp/effectRegistry';
import type { Analysis, Report } from '../dsp/types';

const crate = (p: string) => fileURLToPath(new URL(`../../../crates/dsp-core/${p}`, import.meta.url));
const camel = (s: string) => s.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());

/** `ChainConfig` field (JSON name) → config struct name, and struct name → JSON field names. */
function rustSchema() {
  const src = readFileSync(crate('src/config.rs'), 'utf8');
  const chain = src.slice(src.indexOf('pub struct ChainConfig'), src.indexOf('}', src.indexOf('pub struct ChainConfig')));
  const fields = new Map<string, string>();
  const re = /(?:#\[serde\(rename = "(\w+)"\)\]\s*)?pub (\w+): Option<(\w+)>/g;
  for (const m of chain.matchAll(re)) fields.set(m[1] ?? camel(m[2]), m[3]);
  const structs = new Map<string, string[]>();
  for (const m of src.matchAll(/pub struct (\w+) \{([^}]*)\}/g)) {
    structs.set(m[1], [...m[2].matchAll(/pub (\w+):/g)].map((f) => camel(f[1])));
  }
  return { fields, structs };
}

describe('registry ↔ Rust config', () => {
  const { fields, structs } = rustSchema();

  it('has exactly the effects Rust knows', () => {
    expect(new Set(EFFECTS.map((e) => e.id))).toEqual(new Set(fields.keys()));
  });

  it.each(EFFECTS.map((e) => [e.id, e] as const))('%s params match the Rust struct fields', (id, def) => {
    const struct = fields.get(id)!;
    expect(def.params.map((p) => p.key).sort()).toEqual([...structs.get(struct)!].sort());
  });

  it('lists effects in pipeline order', () => {
    const src = readFileSync(crate('src/pipeline.rs'), 'utf8');
    const stages = [...src.slice(src.indexOf('pub const STAGES')).split('];')[0].matchAll(/"(\w+)"/g)].map((m) => m[1]);
    // Pitch renders inside the tempo stage; "done" is not an effect.
    const ids = EFFECTS.map((e) => e.id).filter((id) => id !== 'pitch');
    expect(ids).toEqual(stages.filter((s) => s !== 'done'));
  });
});

// ---- real WASM ----

const SR = 44100;

/** 6 s of 120 BPM kick-ish clicks over a quiet stereo pad. */
function testSignal() {
  const n = SR * 6;
  const l = new Float32Array(n);
  const r = new Float32Array(n);
  const beat = SR / 2;
  for (let i = 0; i < n; i++) {
    const t = i / SR;
    const k = i % beat;
    const kick = k < 4000 ? Math.sin(2 * Math.PI * 55 * (k / SR)) * Math.exp(-k / 900) : 0;
    l[i] = 0.6 * kick + 0.05 * Math.sin(2 * Math.PI * 220 * t);
    r[i] = 0.6 * kick + 0.05 * Math.sin(2 * Math.PI * 330 * t);
  }
  return { l, r };
}


function render(sig: { l: Float32Array; r: Float32Array }, config: ChainConfig, analysis: Analysis) {
  const stages: string[] = [];
  const out = process(sig.l, sig.r, sig.l, sig.r, SR, JSON.stringify(config), JSON.stringify(analysis), '', (s: string) => stages.push(s));
  return { out, report: JSON.parse(last_report()) as Report, stages };
}

describe('WASM pipeline', () => {
  const sig = testSignal();
  let analysis: Analysis;

  beforeAll(async () => {
    await init({ module_or_path: readFileSync(crate('pkg/noyze_dsp_bg.wasm')) });
    analysis = JSON.parse(analyze(sig.l, sig.r, SR, 0));
  });

  it('detects the test tempo and grid', () => {
    expect(analysis.bpm).toBeCloseTo(120, 0);
    expect(analysis.beats.length).toBeGreaterThan(8);
    expect(analysis.lufs).toBeGreaterThan(-40);
  });

  it('honours a BPM correction', () => {
    const a = JSON.parse(analyze(sig.l, sig.r, SR, 60)) as Analysis;
    expect(a.bpm).toBeCloseTo(60, 0);
  });

  it('renders the init config as interleaved stereo of the same length', () => {
    const { out, report } = render(sig, initConfig(), analysis);
    expect(out.length).toBe(sig.l.length * 2);
    expect(report.truePeakDb).toBeLessThanOrEqual(-0.9);
    // Keep-source mastering: loudness unchanged.
    expect(Math.abs(report.lufs - analysis.lufs)).toBeLessThan(0.3);
  });

  it.each(EFFECTS.map((e) => e.id))('accepts the registry defaults for %s', (id: EffectId) => {
    const config = { ...initConfig(), [id]: defaultParams(id) };
    const { out, report } = render(sig, config, analysis);
    expect(out.length).toBeGreaterThan(0);
    expect(out.every(Number.isFinite)).toBe(true);
    expect(report.truePeakDb).toBeLessThanOrEqual(-0.9);
  });

  it('changes BPM to the requested target', () => {
    const config = { ...initConfig(), tempo: { ratio: 1.25, mode: 'stretch' } };
    const { out, report } = render(sig, config, analysis);
    expect(report.bpm).toBeCloseTo(150, 0);
    expect(out.length / 2).toBeCloseTo(sig.l.length / 1.25, -2);
  });

  it('rejects malformed configs instead of guessing', () => {
    const bad = { ...initConfig(), eq: { lowGain: 3 } };
    expect(() => render(sig, bad as unknown as ChainConfig, analysis)).toThrow();
  });

  it('runs everything at once and reports progress through each stage', () => {
    const all = Object.fromEntries(EFFECTS.map((e) => [e.id, defaultParams(e.id)])) as ChainConfig;
    all.tempo = { ratio: 0.9, mode: 'stretch' }; // the default (1.0) is an identity the pipeline skips
    const { out, stages } = render(sig, all, analysis);
    expect(out.every(Number.isFinite)).toBe(true);
    expect(stages).toContain('tempo');
    expect(stages).toContain('reverb');
    expect(stages[stages.length - 1]).toBe('done');
  });
});
