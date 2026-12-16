import { describe, expect, it } from 'vitest';
import { EFFECTS, type SliderParam, defaultParams, formatParam, fromUnit, initConfig, normalizeConfig, toUnit } from '../dsp/effectRegistry';
import { factoryPresets } from '../dsp/presets';
import { VIBES, blendVibes, rollVibe } from '../dsp/vibes';

const sliders = EFFECTS.flatMap((e) => e.params.filter((p): p is SliderParam => p.kind === 'slider').map((p) => [`${e.id}.${p.key}`, p] as const));

describe('effect registry', () => {
  it.each(sliders)('%s default lies in range', (_, p) => {
    expect(p.default).toBeGreaterThanOrEqual(p.min);
    expect(p.default).toBeLessThanOrEqual(p.max);
    if (p.log) expect(p.min).toBeGreaterThan(0);
  });

  it.each(sliders)('%s slider travel round-trips', (_, p) => {
    for (const u of [0, 0.25, 0.5, 0.75, 1]) {
      const v = fromUnit(p, u);
      expect(v).toBeGreaterThanOrEqual(p.min);
      expect(v).toBeLessThanOrEqual(p.max);
      expect(Math.abs(toUnit(p, v) - u)).toBeLessThan(0.02);
    }
    expect(formatParam(p, p.default)).not.toMatch(/NaN|undefined/);
  });

  it('starts with only Master on, keeping source loudness', () => {
    const c = initConfig();
    expect(Object.entries(c).filter(([, v]) => v !== null).map(([k]) => k)).toEqual(['master']);
    expect(c.master?.matchSource).toBe(true);
  });

  it('normalizes untrusted configs: drops unknowns, fills, clamps, null = off', () => {
    const c = normalizeConfig({ bogus: {}, eq: { lowGain: 99, nope: 1 }, reverb: undefined, saturate: { character: 'fuzz' } });
    expect(c).not.toHaveProperty('bogus');
    expect(c.eq).toEqual({ ...defaultParams('eq'), lowGain: 12 });
    expect(c.reverb).toBeNull();
    expect(c.saturate?.character).toBe('tape');
    expect(normalizeConfig(null).master).toBeNull();
  });
});

describe('vibes and presets', () => {
  it.each(VIBES.map((v) => [v.name, v] as const))('%s rolls only in-range values', (_, v) => {
    for (let i = 0; i < 50; i++) {
      const c = rollVibe(v);
      // Specs outside the registry ranges would be silently clamped; require none are.
      const raw = JSON.stringify(c);
      expect(JSON.stringify(normalizeConfig(JSON.parse(raw)))).toBe(raw);
    }
  });

  it.each(VIBES.map((v) => [v.name, v] as const))('%s specs name real params within range', (_, v) => {
    for (const [id, fx] of Object.entries(v.effects)) {
      const def = EFFECTS.find((e) => e.id === id)!;
      expect(def).toBeDefined();
      for (const [key, spec] of Object.entries(fx!.params)) {
        const p = def.params.find((x) => x.key === key);
        expect(p, `${id}.${key}`).toBeDefined();
        const values = Array.isArray(spec) ? spec : typeof spec === 'object' ? spec.oneOf : [spec];
        for (const val of values) {
          if (p!.kind === 'slider') {
            expect(val as number, `${id}.${key}`).toBeGreaterThanOrEqual(p!.min);
            expect(val as number, `${id}.${key}`).toBeLessThanOrEqual(p!.max);
          } else if (p!.kind === 'choice') {
            expect(p!.options.map((o) => o.value), `${id}.${key}`).toContain(val);
          }
        }
      }
    }
  });

  it('blends two vibes', () => {
    const b = blendVibes();
    expect(b.label).toMatch(/ × /);
    expect(Object.values(b.config).some((v) => v !== null)).toBe(true);
  });

  it('factory presets are valid and distinct', () => {
    const presets = factoryPresets();
    expect(presets[0].name).toBe('Init');
    for (const p of presets) expect(normalizeConfig(p.config)).toEqual(p.config);
    expect(new Set(presets.map((p) => JSON.stringify(p.config))).size).toBe(presets.length);
  });
});
