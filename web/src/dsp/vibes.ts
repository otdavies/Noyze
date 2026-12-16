/**
 * Vibes: curated directions, each a set of effects with parameter ranges.
 * `rollVibe` samples one (a fresh take every click); `blendVibes` mixes two.
 * Factory presets are the vibes at the centre of their ranges, so presets and
 * vibes cannot drift apart. Everything passes through `normalizeConfig`.
 */
import { type ChainConfig, type EffectId, type ParamValue, defaultParams, initConfig, normalizeConfig } from './effectRegistry';

type Range = [number, number];
type Choice = { oneOf: ParamValue[] };
type Spec = ParamValue | Range | Choice;

const oneOf = (...values: ParamValue[]): Choice => ({ oneOf: values });

interface VibeEffect {
  /** Probability the effect is part of a roll (1 = always). */
  chance: number;
  params: Record<string, Spec>;
}

export interface Vibe {
  id: string;
  name: string;
  tagline: string;
  effects: Partial<Record<EffectId, VibeEffect>>;
}

const always = (params: Record<string, Spec>): VibeEffect => ({ chance: 1, params });
const often = (params: Record<string, Spec>): VibeEffect => ({ chance: 0.6, params });
const sometimes = (params: Record<string, Spec>): VibeEffect => ({ chance: 0.35, params });

export const VIBES: Vibe[] = [
  {
    id: 'slowed',
    name: 'Slowed + Reverb',
    tagline: 'Half-asleep tempo, big wash',
    effects: {
      tempo: always({ ratio: [0.78, 0.88], mode: oneOf('tape', 'tape', 'stretch') }),
      reverb: always({ size: [0.6, 0.9], decay: [2.5, 4.5], damping: [0.4, 0.7], predelay: [10, 40], mix: [0.25, 0.4], width: 1 }),
      eq: often({ highCut: [9000, 14000], lowGain: [0.5, 2] }),
      width: often({ width: [1.1, 1.3], bassMono: 120 }),
    },
  },
  {
    id: 'spedup',
    name: 'Sped Up',
    tagline: 'Nightcore lift, bright and tight',
    effects: {
      tempo: always({ ratio: [1.15, 1.3], mode: 'tape' }),
      air: often({ freq: [5000, 8000], amount: [0.2, 0.4], color: [0.2, 0.5] }),
      glue: often({ threshold: [-20, -14], ratio: [1.5, 2.5], attack: [10, 30], release: [80, 200], mix: 1 }),
      master: always({ matchSource: false, target: [-11, -9], ceiling: -1 }),
    },
  },
  {
    id: 'lofi',
    name: 'Lo-Fi Tape',
    tagline: 'Worn cassette, soft edges',
    effects: {
      tape: always({ wow: [0.4, 0.8], flutter: [0.3, 0.6], age: [0.5, 0.9] }),
      saturate: always({ drive: [8, 16], character: 'tape', tone: [-0.4, 0], mix: [0.6, 1] }),
      eq: often({ lowCut: [60, 120], highCut: [5000, 9000], midGain: [-1, 1] }),
      reverb: sometimes({ size: [0.2, 0.4], decay: [0.6, 1.2], mix: [0.1, 0.2] }),
      tempo: sometimes({ ratio: [0.92, 0.98], mode: 'tape' }),
    },
  },
  {
    id: 'clean',
    name: 'Clean Master',
    tagline: 'Polished, balanced, streaming-ready',
    effects: {
      eq: always({ lowCut: [22, 30], lowGain: [0, 1.5], midGain: [-1.5, 0], midFreq: [300, 600], highGain: [0.5, 2] }),
      glue: always({ threshold: [-20, -14], ratio: [1.5, 2.5], attack: [10, 30], release: [100, 250], mix: 1 }),
      air: often({ freq: [6000, 10000], amount: [0.15, 0.3], color: [0.1, 0.4] }),
      width: often({ width: [1.05, 1.2], bassMono: [100, 150] }),
      master: always({ matchSource: false, target: [-14, -11], ceiling: -1 }),
    },
  },
  {
    id: 'club',
    name: 'Club Punch',
    tagline: 'Hits harder, sub you can feel',
    effects: {
      punch: always({ attack: [0.4, 0.8], sustain: [-0.3, 0.1] }),
      sub: always({ amount: [0.3, 0.6], freq: [80, 120] }),
      saturate: often({ drive: [4, 10], character: 'tube', mix: [0.6, 1] }),
      glue: often({ threshold: [-18, -12], ratio: [2.5, 4], attack: [15, 40], release: [80, 150], mix: [0.6, 1] }),
      width: often({ width: [1.1, 1.3], bassMono: [120, 180] }),
      master: always({ matchSource: false, target: [-10, -8], ceiling: -1 }),
    },
  },
  {
    id: 'airy',
    name: 'Wide & Airy',
    tagline: 'Open top, spacious sides',
    effects: {
      air: always({ freq: [6000, 9000], amount: [0.3, 0.5], color: [0.2, 0.5] }),
      width: always({ width: [1.3, 1.6], bassMono: 120 }),
      reverb: often({ size: [0.4, 0.6], decay: [1.2, 2.2], mix: [0.12, 0.2], predelay: [20, 50] }),
      delay: sometimes({ division: oneOf(0.75, 1, 1.5), feedback: [0.2, 0.4], mix: [0.08, 0.15], pingpong: true }),
    },
  },
  {
    id: 'chopped',
    name: 'Chopped',
    tagline: 'Rearranged on the grid',
    effects: {
      beats: always({ division: oneOf(0.5, 0.25, 0.5), shuffle: [0.3, 0.6], reverse: [0.1, 0.3], stutter: [0.1, 0.25], half: [0, 0.15] }),
      delay: sometimes({ division: oneOf(0.25, 0.5, 0.75), feedback: [0.2, 0.45], mix: [0.1, 0.2] }),
      punch: sometimes({ attack: [0.3, 0.6], sustain: 0 }),
    },
  },
  {
    id: 'halftime',
    name: 'Half-Time',
    tagline: 'Heavy, slow, sub-weighted',
    effects: {
      tempo: always({ ratio: [0.5, 0.6], mode: 'stretch' }),
      sub: often({ amount: [0.3, 0.5], freq: [90, 120] }),
      saturate: often({ drive: [4, 9], character: 'tape', mix: 1 }),
      reverb: often({ size: [0.5, 0.8], decay: [1.5, 3], mix: [0.15, 0.25] }),
    },
  },
  {
    id: 'dream',
    name: 'Dream Hall',
    tagline: 'Endless tail, soft focus',
    effects: {
      reverb: always({ size: [0.8, 1], decay: [4, 8], damping: [0.3, 0.6], mix: [0.35, 0.5], predelay: [30, 80], width: 1 }),
      tape: often({ wow: [0.2, 0.4], flutter: [0.05, 0.15], age: [0.2, 0.4] }),
      eq: often({ highCut: [10000, 15000], lowCut: [40, 80] }),
      width: often({ width: [1.3, 1.6], bassMono: 140 }),
      pitch: sometimes({ semitones: oneOf(-2, -1, 0), cents: 0 }),
    },
  },
  {
    id: 'vinyl',
    name: 'Vinyl Warmth',
    tagline: 'Thick lows, rounded highs',
    effects: {
      saturate: always({ drive: [5, 10], character: 'tube', tone: [-0.3, 0], mix: [0.7, 1] }),
      eq: always({ lowGain: [1, 3], lowFreq: [80, 140], highGain: [-3, -1], highFreq: [6000, 10000] }),
      tape: often({ wow: [0.1, 0.25], flutter: [0.05, 0.15], age: [0.3, 0.5] }),
      glue: sometimes({ threshold: [-18, -12], ratio: [1.5, 2], mix: [0.7, 1] }),
    },
  },
];

const rand = (a: number, b: number) => a + Math.random() * (b - a);
const pick = <T,>(xs: T[]): T => xs[Math.floor(Math.random() * xs.length)];
function sample(spec: Spec, centre: boolean): ParamValue {
  if (Array.isArray(spec)) return centre ? (spec[0] + spec[1]) / 2 : rand(spec[0], spec[1]);
  if (typeof spec === 'object') return centre ? spec.oneOf[0] : pick(spec.oneOf);
  return spec;
}

function build(vibe: Vibe, centre: boolean, into: ChainConfig, keepChance = 1): void {
  for (const [id, fx] of Object.entries(vibe.effects) as [EffectId, VibeEffect][]) {
    if (!centre && Math.random() > fx.chance * keepChance) continue;
    if (centre && fx.chance < 0.5) continue;
    const params = { ...defaultParams(id) };
    for (const [k, spec] of Object.entries(fx.params)) params[k] = sample(spec, centre);
    into[id] = params;
  }
}

/** A fresh random take on one vibe. */
export function rollVibe(vibe: Vibe): ChainConfig {
  const c = initConfig();
  build(vibe, false, c);
  return normalizeConfig(c);
}

/** Two random vibes layered: the first in full, the second contributing some of its effects. */
export function blendVibes(): { config: ChainConfig; label: string } {
  const a = pick(VIBES);
  const b = pick(VIBES.filter((v) => v.id !== a.id));
  const c = initConfig();
  build(b, false, c, 0.5);
  build(a, false, c);
  return { config: normalizeConfig(c), label: `${a.name} × ${b.name}` };
}

/** The deterministic centre of a vibe, used as its factory preset. */
export function vibeCentre(vibe: Vibe): ChainConfig {
  const c = initConfig();
  build(vibe, true, c);
  return normalizeConfig(c);
}
