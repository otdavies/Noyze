/**
 * DSP worker: owns the WASM instance, the loaded source and the reference.
 *
 * The source is sent once (`source`), so renders only carry the config. Renders
 * of the same source reuse the WASM stage cache, keyed by `inputsId`, so a late
 * stage tweak (reverb, master) does not re-run the time stretch.
 * Messages are handled strictly in order; the client coalesces render requests.
 */
import init, { analyze, last_report, process } from '../../../crates/dsp-core/pkg/noyze_dsp.js';
import type { Analysis, FromWorker, Report, ToWorker } from './types';

interface Channels {
  left: Float32Array;
  right: Float32Array;
}

const EMPTY = new Float32Array(0);
let source: (Channels & { sampleRate: number }) | null = null;
let reference: Channels | null = null;
let sourceVersion = 0;
let referenceVersion = 0;

const post = (msg: FromWorker, transfer: Transferable[] = []) => self.postMessage(msg, { transfer });

const ready = init().then(() => post({ type: 'ready' }));

function handle(msg: ToWorker) {
  switch (msg.type) {
    case 'source':
      source = { left: msg.left, right: msg.right ?? EMPTY, sampleRate: msg.sampleRate };
      sourceVersion++;
      return;
    case 'reference':
      reference = msg.left ? { left: msg.left, right: msg.right ?? EMPTY } : null;
      referenceVersion++;
      return;
    case 'analyze': {
      if (!source) throw new Error('No source loaded');
      const json = analyze(source.left, source.right, source.sampleRate, msg.bpmHint);
      post({ type: 'analysis', job: msg.job, analysis: JSON.parse(json) as Analysis });
      return;
    }
    case 'render': {
      if (!source) throw new Error('No source loaded');
      const started = performance.now();
      const output = process(
        source.left,
        source.right,
        reference?.left ?? EMPTY,
        reference?.right ?? EMPTY,
        source.sampleRate,
        JSON.stringify(msg.config),
        JSON.stringify(msg.analysis),
        `${sourceVersion}:${reference ? referenceVersion : 0}`,
        (stage: string, value: number) => post({ type: 'progress', job: msg.job, stage, value }),
      );
      const report = JSON.parse(last_report()) as Report;
      post(
        { type: 'result', job: msg.job, output, sampleRate: source.sampleRate, report, ms: performance.now() - started },
        [output.buffer],
      );
      return;
    }
  }
}

self.onmessage = (e: MessageEvent<ToWorker>) => {
  const msg = e.data;
  ready
    .then(() => handle(msg))
    .catch((err: unknown) => {
      const job = 'job' in msg ? msg.job : -1;
      post({ type: 'error', job, message: err instanceof Error ? err.message : String(err) });
    });
};
