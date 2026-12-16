/**
 * Effect registry: the single source of truth for every effect on the web side.
 *
 * Order here is processing order (mirrors `STAGES` in crates/dsp-core/src/pipeline.rs;
 * a test enforces it). Every parameter's key, range, default and display format
 * lives here, and the UI, presets, vibes and config validation all derive from it.
 * Keys are sent to Rust verbatim (camelCase JSON on both sides).
 */

export type ParamValue = number | string | boolean;
export type EffectParams = Record<string, ParamValue>;

export type Format = 'percent' | 'db' | 'hz' | 'ms' | 's' | 'ratio' | 'semitones' | 'cents' | 'lufs' | 'dbtp' | 'bar' | 'x';

export interface SliderParam {
  kind: 'slider';
  key: string;
  label: string;
  min: number;
  max: number;
  step: number;
  default: number;
  format: Format;
  /** Logarithmic travel (frequencies, times, ratios). */
  log?: boolean;
  /** Fill from the centre (gains, signed amounts). */
  bipolar?: boolean;
  /** The extreme value that switches the stage off, shown as "off". */
  offAt?: 'min' | 'max';
}

export interface ChoiceParam {
  kind: 'choice';
  key: string;
  label: string;
  default: string | number;
  options: readonly { value: string | number; label: string }[];
}

export interface SwitchParam {
  kind: 'switch';
  key: string;
  label: string;
  default: boolean;
}

export interface SeedParam {
  kind: 'seed';
  key: string;
  label: string;
}

export type ParamDef = SliderParam | ChoiceParam | SwitchParam | SeedParam;

export type Section = 'time' | 'tone' | 'space' | 'output';

export const SECTIONS: { id: Section; label: string }[] = [
  { id: 'time', label: 'Time' },
  { id: 'tone', label: 'Tone' },
  { id: 'space', label: 'Space' },
  { id: 'output', label: 'Output' },
];

export interface SummaryContext {
  bpm: number;
}

export interface EffectDef {
  id: string;
  label: string;
  section: Section;
  blurb: string;
  params: readonly ParamDef[];
  /** Custom editor instead of the generic parameter list. */
  editor?: 'tempo';
  /** Only meaningful with a reference track loaded. */
  needsReference?: boolean;
  summary: (p: EffectParams, ctx: SummaryContext) => string;
}

const slider = (key: string, label: string, min: number, max: number, def: number, format: Format, extra: Partial<SliderParam> = {}): SliderParam => ({
  kind: 'slider', key, label, min, max, default: def, format, step: extra.step ?? (format === 'bar' || format === 'semitones' || format === 'cents' ? 1 : 0.001), ...extra,
});

const n = (p: EffectParams, k: string) => p[k] as number;
const pct = (v: number) => `${Math.round(v * 100)}%`;
const signed = (v: number, digits = 1) => `${v > 0 ? '+' : ''}${v.toFixed(digits)}`;

const DEFS = [
  // ---------------- TIME ----------------
  {
    id: 'beats',
    label: 'Beats',
    section: 'time',
    blurb: 'Beat-synced slicer. Shuffles, reverses, stutters and half-speeds slices on the detected grid without changing length.',
    params: [
      { kind: 'choice', key: 'division', label: 'Slice', default: 0.5, options: [{ value: 1, label: '1/4' }, { value: 0.5, label: '1/8' }, { value: 0.25, label: '1/16' }] },
      slider('shuffle', 'Shuffle', 0, 1, 0.25, 'percent'),
      slider('reverse', 'Reverse', 0, 1, 0.1, 'percent'),
      slider('stutter', 'Stutter', 0, 1, 0.1, 'percent'),
      slider('half', 'Half speed', 0, 1, 0, 'percent'),
      { kind: 'seed', key: 'seed', label: 'Pattern' },
    ],
    summary: (p) => `${({ 1: '1/4', 0.5: '1/8', 0.25: '1/16' } as Record<number, string>)[n(p, 'division')] ?? ''} · shuffle ${pct(n(p, 'shuffle'))}`,
  },
  {
    id: 'tempo',
    label: 'Tempo',
    section: 'time',
    editor: 'tempo',
    blurb: 'Changes BPM. Stretch keeps pitch (phase-locked vocoder, transient-preserving, stereo-linked). Tape changes pitch with speed, like a turntable.',
    params: [
      slider('ratio', 'Speed', 0.5, 2, 1, 'x', { log: true, step: 0.0001 }),
      { kind: 'choice', key: 'mode', label: 'Mode', default: 'stretch', options: [{ value: 'stretch', label: 'Keep pitch' }, { value: 'tape', label: 'Tape' }] },
    ],
    summary: (p, ctx) => `${(ctx.bpm * n(p, 'ratio')).toFixed(1)} BPM${p.mode === 'tape' ? ' · tape' : ''}`,
  },
  {
    id: 'pitch',
    label: 'Pitch',
    section: 'time',
    editor: 'tempo',
    blurb: 'Transposes without changing tempo.',
    params: [
      slider('semitones', 'Semitones', -12, 12, 0, 'semitones', { bipolar: true }),
      slider('cents', 'Fine', -50, 50, 0, 'cents', { bipolar: true }),
    ],
    summary: (p) => `${signed(n(p, 'semitones') + n(p, 'cents') / 100, 2)} st`,
  },

  // ---------------- TONE ----------------
  {
    id: 'match',
    label: 'Match',
    section: 'tone',
    needsReference: true,
    blurb: 'Moves the long-term tonal balance toward the reference track (1/3-octave, linear phase, ±9 dB max, level-neutral).',
    params: [slider('amount', 'Amount', 0, 1, 0.6, 'percent')],
    summary: (p) => pct(n(p, 'amount')),
  },
  {
    id: 'eq',
    label: 'EQ',
    section: 'tone',
    blurb: 'Low cut, low shelf, mid bell, high shelf, high cut.',
    params: [
      slider('lowCut', 'Low cut', 20, 300, 20, 'hz', { log: true, offAt: 'min' }),
      slider('lowFreq', 'Low freq', 30, 400, 100, 'hz', { log: true }),
      slider('lowGain', 'Low', -12, 12, 0, 'db', { bipolar: true, step: 0.1 }),
      slider('midFreq', 'Mid freq', 200, 8000, 1000, 'hz', { log: true }),
      slider('midGain', 'Mid', -12, 12, 0, 'db', { bipolar: true, step: 0.1 }),
      slider('midQ', 'Mid Q', 0.3, 4, 0.8, 'ratio', { log: true }),
      slider('highFreq', 'High freq', 1500, 16000, 8000, 'hz', { log: true }),
      slider('highGain', 'High', -12, 12, 0, 'db', { bipolar: true, step: 0.1 }),
      slider('highCut', 'High cut', 2000, 20000, 20000, 'hz', { log: true, offAt: 'max' }),
    ],
    summary: (p) => {
      const parts = [['L', n(p, 'lowGain')], ['M', n(p, 'midGain')], ['H', n(p, 'highGain')]]
        .filter(([, g]) => Math.abs(g as number) >= 0.05)
        .map(([b, g]) => `${b}${signed(g as number)}`);
      return parts.length ? parts.join(' ') : 'flat';
    },
  },
  {
    id: 'sub',
    label: 'Sub',
    section: 'tone',
    blurb: 'Synthesises a mono sub-octave that tracks the bass line.',
    params: [
      slider('amount', 'Amount', 0, 1, 0.3, 'percent'),
      slider('freq', 'Track below', 50, 160, 100, 'hz', { log: true }),
    ],
    summary: (p) => `${pct(n(p, 'amount'))} < ${Math.round(n(p, 'freq'))} Hz`,
  },
  {
    id: 'punch',
    label: 'Punch',
    section: 'tone',
    blurb: 'Level-independent transient shaper, stereo-linked, loudness-matched.',
    params: [
      slider('attack', 'Attack', -1, 1, 0.35, 'percent', { bipolar: true }),
      slider('sustain', 'Sustain', -1, 1, 0, 'percent', { bipolar: true }),
    ],
    summary: (p) => `atk ${signed(n(p, 'attack') * 100, 0)}% · sus ${signed(n(p, 'sustain') * 100, 0)}%`,
  },
  {
    id: 'saturate',
    label: 'Saturate',
    section: 'tone',
    blurb: '4x oversampled saturation. Loudness-matched, so drive changes character, not level.',
    params: [
      slider('drive', 'Drive', 0, 24, 6, 'db', { step: 0.1 }),
      { kind: 'choice', key: 'character', label: 'Character', default: 'tape', options: [{ value: 'tape', label: 'Tape' }, { value: 'tube', label: 'Tube' }, { value: 'clip', label: 'Clip' }] },
      slider('tone', 'Tone', -1, 1, 0, 'percent', { bipolar: true }),
      slider('mix', 'Mix', 0, 1, 1, 'percent'),
    ],
    summary: (p) => `${n(p, 'drive').toFixed(1)} dB ${p.character}`,
  },
  {
    id: 'air',
    label: 'Air',
    section: 'tone',
    blurb: 'Harmonic exciter: synthesises new 2nd/3rd harmonics above the corner instead of boosting hiss.',
    params: [
      slider('freq', 'From', 2000, 12000, 5000, 'hz', { log: true }),
      slider('amount', 'Amount', 0, 1, 0.3, 'percent'),
      slider('color', 'Even ↔ odd', 0, 1, 0.3, 'percent'),
    ],
    summary: (p) => `${pct(n(p, 'amount'))} > ${(n(p, 'freq') / 1000).toFixed(1)}k`,
  },
  {
    id: 'glue',
    label: 'Glue',
    section: 'tone',
    blurb: 'Stereo-linked bus compressor with a 90 Hz sidechain filter and automatic makeup.',
    params: [
      slider('threshold', 'Threshold', -40, 0, -18, 'db', { step: 0.1 }),
      slider('ratio', 'Ratio', 1, 10, 2, 'ratio', { log: true }),
      slider('attack', 'Attack', 0.1, 100, 10, 'ms', { log: true }),
      slider('release', 'Release', 20, 1000, 150, 'ms', { log: true }),
      slider('mix', 'Mix', 0, 1, 1, 'percent'),
    ],
    summary: (p) => `${n(p, 'ratio').toFixed(1)}:1 @ ${n(p, 'threshold').toFixed(0)} dB`,
  },
  {
    id: 'tape',
    label: 'Tape',
    section: 'tone',
    blurb: 'Wow, flutter and age (head bump, softened highs). Same modulation on both channels, like a real transport.',
    params: [
      slider('wow', 'Wow', 0, 1, 0.3, 'percent'),
      slider('flutter', 'Flutter', 0, 1, 0.2, 'percent'),
      slider('age', 'Age', 0, 1, 0.2, 'percent'),
    ],
    summary: (p) => `wow ${pct(n(p, 'wow'))} · age ${pct(n(p, 'age'))}`,
  },

  // ---------------- SPACE ----------------
  {
    id: 'delay',
    label: 'Delay',
    section: 'space',
    blurb: 'Tempo-synced echoes with filtered, softly saturating feedback. Tails are rendered past the end.',
    params: [
      { kind: 'choice', key: 'division', label: 'Time', default: 0.75, options: [
        { value: 0.25, label: '1/16' }, { value: 0.5, label: '1/8' }, { value: 0.75, label: '1/8.' },
        { value: 1, label: '1/4' }, { value: 1.5, label: '1/4.' }, { value: 2, label: '1/2' },
      ] },
      slider('feedback', 'Feedback', 0, 0.9, 0.35, 'percent'),
      slider('mix', 'Level', 0, 1, 0.2, 'percent'),
      slider('tone', 'Tone', 1000, 16000, 6000, 'hz', { log: true }),
      { kind: 'switch', key: 'pingpong', label: 'Ping-pong', default: true },
    ],
    summary: (p) => `${({ 0.25: '1/16', 0.5: '1/8', 0.75: '1/8.', 1: '1/4', 1.5: '1/4.', 2: '1/2' } as Record<number, string>)[n(p, 'division')] ?? ''} · fb ${pct(n(p, 'feedback'))}`,
  },
  {
    id: 'reverb',
    label: 'Reverb',
    section: 'space',
    blurb: 'True-stereo FDN reverb with predelay, damping and modulation. Wet level is calibrated, tails are rendered.',
    params: [
      slider('size', 'Size', 0, 1, 0.5, 'percent'),
      slider('decay', 'Decay', 0.3, 8, 1.8, 's', { log: true }),
      slider('damping', 'Damping', 0, 1, 0.5, 'percent'),
      slider('predelay', 'Predelay', 0, 150, 20, 'ms', { step: 1 }),
      slider('mix', 'Mix', 0, 1, 0.2, 'percent'),
      slider('width', 'Width', 0, 1, 1, 'percent'),
    ],
    summary: (p) => `${n(p, 'decay').toFixed(1)} s · ${pct(n(p, 'mix'))}`,
  },
  {
    id: 'width',
    label: 'Width',
    section: 'space',
    blurb: 'Mid/side width with mono-safe bass below the crossover.',
    params: [
      slider('width', 'Width', 0, 2, 1.2, 'percent'),
      slider('bassMono', 'Mono below', 20, 300, 120, 'hz', { log: true, offAt: 'min' }),
    ],
    summary: (p) => pct(n(p, 'width')),
  },

  // ---------------- OUTPUT ----------------
  {
    id: 'loop',
    label: 'Loop',
    section: 'output',
    blurb: 'Renders a seamless loop: cut on bars, with whatever follows the loop end (including reverb tails) folded into its start.',
    params: [
      { kind: 'choice', key: 'bars', label: 'Length', default: 8, options: [
        { value: 0, label: 'Track' }, { value: 1, label: '1 bar' }, { value: 2, label: '2' }, { value: 4, label: '4' }, { value: 8, label: '8' }, { value: 16, label: '16' },
      ] },
      slider('startBar', 'Start', 0, 64, 0, 'bar'),
      slider('crossfadeMs', 'Crossfade', 5, 1000, 40, 'ms', { log: true }),
    ],
    summary: (p) => (n(p, 'bars') === 0 ? 'whole track' : `${n(p, 'bars')} bars from ${n(p, 'startBar') + 1}`),
  },
  {
    id: 'master',
    label: 'Master',
    section: 'output',
    blurb: 'Sets integrated loudness (BS.1770) and limits true peaks with a lookahead limiter. "Keep source" preserves the original loudness.',
    params: [
      { kind: 'switch', key: 'matchSource', label: 'Keep source loudness', default: true },
      slider('target', 'Target', -24, -6, -14, 'lufs', { step: 0.1 }),
      slider('ceiling', 'Ceiling', -3, -0.1, -1, 'dbtp', { step: 0.1 }),
    ],
    summary: (p) => `${p.matchSource ? 'source' : `${n(p, 'target').toFixed(1)} LUFS`} · ${n(p, 'ceiling').toFixed(1)} dBTP`,
  },
] as const satisfies readonly EffectDef[];

export type EffectId = (typeof DEFS)[number]['id'];

/** Every effect, in processing order. */
export const EFFECTS: readonly (EffectDef & { id: EffectId })[] = DEFS;
export type ChainConfig = Record<EffectId, EffectParams | null>;

export const EFFECT_IDS: EffectId[] = EFFECTS.map((e) => e.id);

const BY_ID = new Map<string, EffectDef>(EFFECTS.map((e) => [e.id, e]));

export function getEffect(id: EffectId): EffectDef {
  return BY_ID.get(id)!;
}

export function defaultParams(id: EffectId): EffectParams {
  const out: EffectParams = {};
  for (const p of getEffect(id).params) {
    out[p.key] = p.kind === 'seed' ? Math.floor(Math.random() * 1_000_000) : p.default;
  }
  return out;
}

/** Everything off except Master, which keeps the source loudness and guards true peaks. */
export function initConfig(): ChainConfig {
  const c = Object.fromEntries(EFFECT_IDS.map((id) => [id, null])) as ChainConfig;
  c.master = defaultParams('master');
  return c;
}

function clampParam(def: ParamDef, value: unknown): ParamValue {
  switch (def.kind) {
    case 'slider': {
      const v = typeof value === 'number' && Number.isFinite(value) ? value : def.default;
      return Math.min(def.max, Math.max(def.min, v));
    }
    case 'choice':
      return def.options.some((o) => o.value === value) ? (value as string | number) : def.default;
    case 'switch':
      return typeof value === 'boolean' ? value : def.default;
    case 'seed':
      return typeof value === 'number' && Number.isFinite(value) ? Math.floor(Math.abs(value)) % 4_294_967_296 : 1;
  }
}

/**
 * Validates any config-shaped object (presets, vibes, storage, history) against the
 * registry: unknown effects and keys are dropped, missing params get defaults,
 * numbers are clamped to range, and anything that is not an object means disabled.
 */
export function normalizeConfig(input: unknown): ChainConfig {
  const src = (input && typeof input === 'object' ? input : {}) as Record<string, unknown>;
  const out = {} as ChainConfig;
  for (const def of EFFECTS) {
    const raw = src[def.id];
    if (!raw || typeof raw !== 'object') {
      out[def.id] = null;
      continue;
    }
    const params: EffectParams = {};
    for (const p of def.params) params[p.key] = clampParam(p, (raw as Record<string, unknown>)[p.key]);
    out[def.id] = params;
  }
  return out;
}

const FORMATTERS: Record<Format, (v: number) => string> = {
  percent: (v) => `${Math.round(v * 100)}%`,
  db: (v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`,
  hz: (v) => (v >= 1000 ? `${(v / 1000).toFixed(v >= 10000 ? 1 : 2)} kHz` : `${Math.round(v)} Hz`),
  ms: (v) => (v < 10 ? `${v.toFixed(1)} ms` : `${Math.round(v)} ms`),
  s: (v) => `${v.toFixed(2)} s`,
  ratio: (v) => v.toFixed(2),
  semitones: (v) => `${v > 0 ? '+' : ''}${Math.round(v)} st`,
  cents: (v) => `${v > 0 ? '+' : ''}${Math.round(v)} ct`,
  lufs: (v) => `${v.toFixed(1)} LUFS`,
  dbtp: (v) => `${v.toFixed(1)} dBTP`,
  bar: (v) => `bar ${Math.round(v) + 1}`,
  x: (v) => `${(v * 100).toFixed(1)}%`,
};

export function formatParam(p: SliderParam, v: number): string {
  if ((p.offAt === 'min' && v <= p.min) || (p.offAt === 'max' && v >= p.max)) return 'off';
  return FORMATTERS[p.format](v);
}

/** Slider position (0..1) for a value, honouring log travel. */
export function toUnit(p: SliderParam, v: number): number {
  if (p.log) return Math.log(v / p.min) / Math.log(p.max / p.min);
  return (v - p.min) / (p.max - p.min);
}

export function fromUnit(p: SliderParam, u: number): number {
  const t = Math.min(1, Math.max(0, u));
  const raw = p.log ? p.min * Math.pow(p.max / p.min, t) : p.min + t * (p.max - p.min);
  const snapped = Math.round(raw / p.step) * p.step;
  return Math.min(p.max, Math.max(p.min, Number(snapped.toFixed(6))));
}
