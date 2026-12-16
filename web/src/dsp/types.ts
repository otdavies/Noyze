import type { ChainConfig } from './effectRegistry';

/** Source analysis from Rust `analyze` (tempo, beat grid, loudness). */
export interface Analysis {
  bpm: number;
  confidence: number;
  /** Beat positions in samples. */
  beats: number[];
  /** Index into `beats` of the first downbeat. */
  downbeat: number;
  lufs: number;
  truePeakDb: number;
  duration: number;
}

/** Measurements of a render from Rust `last_report`. */
export interface Report {
  lufs: number;
  truePeakDb: number;
  gainReductionDb: number;
  bpm: number;
  beats: number[];
  downbeat: number;
  length: number;
}

/** Messages to the DSP worker. The worker keeps the source and reference it was given. */
export type ToWorker =
  | { type: 'source'; left: Float32Array; right: Float32Array | null; sampleRate: number }
  | { type: 'reference'; left: Float32Array | null; right: Float32Array | null }
  | { type: 'analyze'; job: number; bpmHint: number }
  | { type: 'render'; job: number; config: ChainConfig; analysis: Analysis };

export type FromWorker =
  | { type: 'ready' }
  | { type: 'analysis'; job: number; analysis: Analysis }
  | { type: 'progress'; job: number; stage: string; value: number }
  | { type: 'result'; job: number; output: Float32Array; sampleRate: number; report: Report; ms: number }
  | { type: 'error'; job: number; message: string };
