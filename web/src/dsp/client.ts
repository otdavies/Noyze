/**
 * Main-thread side of the DSP worker.
 *
 * Render requests are coalesced: while one render runs, newer requests replace
 * a single pending slot and the pending one starts as soon as the worker is
 * free. Every request gets a job number; results for anything but the latest
 * request are dropped (the generation-counter invariant), so the UI never shows
 * a stale render.
 */
import type { ChainConfig } from './effectRegistry';
import type { Analysis, FromWorker, Report, ToWorker } from './types';

export interface RenderResult {
  output: Float32Array;
  sampleRate: number;
  report: Report;
  ms: number;
}

export interface ClientEvents {
  onProgress: (stage: string, value: number) => void;
  onResult: (result: RenderResult) => void;
  onError: (message: string) => void;
}

interface RenderRequest {
  config: ChainConfig;
  analysis: Analysis;
}

export class DspClient {
  private worker: Worker;
  private job = 0;
  private latestRender = 0;
  private running = false;
  private pending: RenderRequest | null = null;
  private analyses = new Map<number, { resolve: (a: Analysis) => void; reject: (e: Error) => void }>();

  constructor(private events: ClientEvents) {
    this.worker = this.spawn();
  }

  private spawn(): Worker {
    const w = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e: MessageEvent<FromWorker>) => this.receive(e.data);
    w.onerror = (e) => this.events.onError(e.message || 'DSP worker crashed');
    return w;
  }

  private send(msg: ToWorker, transfer: Transferable[] = []) {
    this.worker.postMessage(msg, transfer);
  }

  private receive(msg: FromWorker) {
    switch (msg.type) {
      case 'ready':
        return;
      case 'analysis': {
        const waiter = this.analyses.get(msg.job);
        this.analyses.delete(msg.job);
        waiter?.resolve(msg.analysis);
        return;
      }
      case 'progress':
        if (msg.job === this.latestRender) this.events.onProgress(msg.stage, msg.value);
        return;
      case 'result':
        this.running = false;
        if (this.drain()) return;
        if (msg.job === this.latestRender) {
          this.events.onResult({ output: msg.output, sampleRate: msg.sampleRate, report: msg.report, ms: msg.ms });
        }
        return;
      case 'error': {
        const waiter = this.analyses.get(msg.job);
        if (waiter) {
          this.analyses.delete(msg.job);
          waiter.reject(new Error(msg.message));
          return;
        }
        this.running = false;
        if (this.drain()) return;
        if (msg.job === this.latestRender || msg.job < 0) this.events.onError(msg.message);
        return;
      }
    }
  }

  /** Starts the pending render, if any. Returns true when one was started. */
  private drain(): boolean {
    if (!this.pending) return false;
    const req = this.pending;
    this.pending = null;
    this.running = true;
    this.send({ type: 'render', job: this.latestRender, config: req.config, analysis: req.analysis });
    return true;
  }

  /**
   * Loads a new source. Any in-flight work belongs to the old source, so the
   * worker is replaced (this also drops its stage cache).
   */
  setSource(buffer: AudioBuffer, reference: AudioBuffer | null) {
    this.worker.terminate();
    this.analyses.forEach((w) => w.reject(new Error('Source replaced')));
    this.analyses.clear();
    this.running = false;
    this.pending = null;
    this.latestRender = ++this.job;
    this.worker = this.spawn();
    const right = buffer.numberOfChannels > 1 ? buffer.getChannelData(1).slice() : null;
    const left = buffer.getChannelData(0).slice();
    this.send({ type: 'source', left, right, sampleRate: buffer.sampleRate }, right ? [left.buffer, right.buffer] : [left.buffer]);
    this.setReference(reference);
  }

  setReference(buffer: AudioBuffer | null) {
    if (!buffer) {
      this.send({ type: 'reference', left: null, right: null });
      return;
    }
    const left = buffer.getChannelData(0).slice();
    const right = buffer.numberOfChannels > 1 ? buffer.getChannelData(1).slice() : null;
    this.send({ type: 'reference', left, right }, right ? [left.buffer, right.buffer] : [left.buffer]);
  }

  analyze(bpmHint = 0): Promise<Analysis> {
    const job = ++this.job;
    return new Promise((resolve, reject) => {
      this.analyses.set(job, { resolve, reject });
      this.send({ type: 'analyze', job, bpmHint });
    });
  }

  render(config: ChainConfig, analysis: Analysis) {
    this.latestRender = ++this.job;
    this.pending = { config, analysis };
    if (!this.running) this.drain();
  }

  dispose() {
    this.worker.terminate();
  }
}
