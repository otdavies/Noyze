/** Worker protocol: render coalescing, stale-result dropping, analysis requests. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DspClient } from '../dsp/client';
import { initConfig } from '../dsp/effectRegistry';
import type { Analysis, FromWorker, Report, ToWorker } from '../dsp/types';

class FakeWorker {
  static last: FakeWorker;
  sent: ToWorker[] = [];
  terminated = false;
  onmessage: ((e: MessageEvent<FromWorker>) => void) | null = null;
  onerror: ((e: ErrorEvent) => void) | null = null;
  constructor() {
    FakeWorker.last = this;
  }
  postMessage(msg: ToWorker) {
    this.sent.push(msg);
  }
  terminate() {
    this.terminated = true;
  }
  reply(msg: FromWorker) {
    this.onmessage?.({ data: msg } as MessageEvent<FromWorker>);
  }
  renders() {
    return this.sent.filter((m): m is Extract<ToWorker, { type: 'render' }> => m.type === 'render');
  }
}

const analysis: Analysis = { bpm: 120, confidence: 1, beats: [], downbeat: 0, lufs: -14, truePeakDb: -1, duration: 1 };
const report: Report = { lufs: -14, truePeakDb: -1, gainReductionDb: 0, bpm: 120, beats: [], downbeat: 0, length: 1 };
const result = (job: number): FromWorker => ({ type: 'result', job, output: new Float32Array(2), sampleRate: 44100, report, ms: 1 });

describe('DspClient', () => {
  const events = { onProgress: vi.fn(), onResult: vi.fn(), onError: vi.fn() };
  let client: DspClient;

  beforeEach(() => {
    vi.stubGlobal('Worker', FakeWorker);
    Object.values(events).forEach((f) => f.mockReset());
    client = new DspClient(events);
  });
  afterEach(() => vi.unstubAllGlobals());

  it('coalesces renders while one is running and drops the superseded result', () => {
    const w = FakeWorker.last;
    client.render(initConfig(), analysis);
    client.render(initConfig(), analysis);
    client.render(initConfig(), analysis);
    expect(w.renders()).toHaveLength(1);

    const first = w.renders()[0].job;
    w.reply(result(first));
    // The stale result is not shown; the latest pending request starts instead.
    expect(events.onResult).not.toHaveBeenCalled();
    expect(w.renders()).toHaveLength(2);

    const latest = w.renders()[1].job;
    w.reply({ type: 'progress', job: first, stage: 'eq', value: 0.5 });
    w.reply({ type: 'progress', job: latest, stage: 'reverb', value: 0.8 });
    expect(events.onProgress).toHaveBeenCalledTimes(1);
    expect(events.onProgress).toHaveBeenCalledWith('reverb', 0.8);

    w.reply(result(latest));
    expect(events.onResult).toHaveBeenCalledTimes(1);
  });

  it('reports errors only for the latest render and keeps going', () => {
    const w = FakeWorker.last;
    client.render(initConfig(), analysis);
    const job = w.renders()[0].job;
    w.reply({ type: 'error', job, message: 'boom' });
    expect(events.onError).toHaveBeenCalledWith('boom');
    client.render(initConfig(), analysis);
    expect(w.renders()).toHaveLength(2);
  });

  it('resolves analysis by job and sends the BPM hint', async () => {
    const w = FakeWorker.last;
    const p = client.analyze(98.5);
    const msg = w.sent.find((m) => m.type === 'analyze') as Extract<ToWorker, { type: 'analyze' }>;
    expect(msg.bpmHint).toBe(98.5);
    w.reply({ type: 'analysis', job: msg.job, analysis });
    await expect(p).resolves.toEqual(analysis);
  });

  it('replaces the worker on a new source and rejects its pending analysis', async () => {
    const old = FakeWorker.last;
    const pending = client.analyze();
    const buffer = { numberOfChannels: 2, sampleRate: 48000, getChannelData: () => new Float32Array(4) } as unknown as AudioBuffer;
    client.setSource(buffer, null);
    await expect(pending).rejects.toThrow('Source replaced');
    expect(old.terminated).toBe(true);
    const fresh = FakeWorker.last;
    expect(fresh).not.toBe(old);
    expect(fresh.sent.map((m) => m.type)).toEqual(['source', 'reference']);
    expect((fresh.sent[0] as Extract<ToWorker, { type: 'source' }>).sampleRate).toBe(48000);
  });
});
