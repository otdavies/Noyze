/**
 * Playback engine. Owns the Web Audio graph; React mirrors its state.
 *
 *   voice (source → gain) ─┐
 *   voice (source → gain) ─┴→ monitor → mono fold → stereo out ─┬→ destination
 *                                                               └→ splitter → L/R analysers
 *
 * Switching A/B, seeking and swapping in a fresh render never stop the music:
 * the new voice starts at the mapped position and the two are crossfaded.
 * Positions are mapped between versions by fraction of length, because a
 * tempo change makes the processed version longer or shorter.
 */

export type Track = 'original' | 'processed';

const FADE = 0.025;

interface Voice {
  src: AudioBufferSourceNode;
  gain: GainNode;
  buffer: AudioBuffer;
  /** Context time at which buffer offset 0 would have played. */
  t0: number;
}

export class Player {
  readonly ctx: AudioContext;
  readonly analyserL: AnalyserNode;
  readonly analyserR: AnalyserNode;
  private monitor: GainNode;
  private fold: GainNode;
  private voice: Voice | null = null;
  private buffers: Record<Track, AudioBuffer | null> = { original: null, processed: null };
  private trims: Record<Track, number> = { original: 1, processed: 1 };
  private track: Track = 'processed';
  private looping = false;
  /** Paused position as a fraction of the current track. */
  private parked = 0;
  onEnded: () => void = () => {};

  constructor() {
    this.ctx = new AudioContext({ latencyHint: 'playback' });
    this.monitor = this.ctx.createGain();
    this.fold = this.ctx.createGain();
    const split = this.ctx.createChannelSplitter(2);
    this.analyserL = this.ctx.createAnalyser();
    this.analyserR = this.ctx.createAnalyser();
    for (const a of [this.analyserL, this.analyserR]) {
      a.fftSize = 2048;
      a.smoothingTimeConstant = 0;
    }
    // Always two channels after the fold, so meters see both sides even in mono.
    const out = this.ctx.createGain();
    out.channelCount = 2;
    out.channelCountMode = 'explicit';
    out.channelInterpretation = 'speakers';
    this.monitor.connect(this.fold);
    this.fold.connect(out);
    out.connect(this.ctx.destination);
    out.connect(split);
    split.connect(this.analyserL, 0);
    split.connect(this.analyserR, 1);
  }

  get playing(): boolean {
    return this.voice !== null;
  }

  get current(): Track {
    return this.track;
  }

  buffer(track: Track): AudioBuffer | null {
    return this.buffers[track];
  }

  /** Playable track: the processed one falls back to the original until a render exists. */
  private audible(): Track {
    return this.track === 'processed' && !this.buffers.processed ? 'original' : this.track;
  }

  /** Position as a fraction (0..1) of the audible track. */
  position(): number {
    const v = this.voice;
    if (!v) return this.parked;
    const d = v.buffer.duration;
    const t = this.ctx.currentTime - v.t0;
    return d > 0 ? (this.looping ? (t % d) / d : Math.min(1, t / d)) : 0;
  }

  /** Seconds into the audible track. */
  seconds(): number {
    const b = this.buffers[this.audible()];
    return b ? this.position() * b.duration : 0;
  }

  setOriginal(buffer: AudioBuffer | null) {
    this.stop();
    this.buffers = { original: buffer, processed: null };
    this.parked = 0;
  }

  /** Swaps in a new render; if it is playing, it crossfades at the same musical position. */
  setProcessed(buffer: AudioBuffer | null) {
    const pos = this.position();
    this.buffers.processed = buffer;
    if (this.voice && this.audible() === 'processed') this.start(pos);
  }

  /** Per-track monitoring gain (linear), used for loudness-matched A/B. */
  setTrims(original: number, processed: number) {
    this.trims = { original, processed };
    if (this.voice) {
      const g = this.trims[this.audible()];
      this.voice.gain.gain.setTargetAtTime(g, this.ctx.currentTime, 0.02);
    }
  }

  setTrack(track: Track) {
    if (track === this.track) return;
    const pos = this.position();
    this.track = track;
    if (this.voice) this.start(pos);
  }

  setLoop(on: boolean) {
    this.looping = on;
    if (this.voice) this.voice.src.loop = on;
  }

  setMono(on: boolean) {
    this.fold.channelCount = on ? 1 : 2;
    this.fold.channelCountMode = on ? 'explicit' : 'max';
    this.fold.channelInterpretation = 'speakers';
  }

  play(from?: number) {
    void this.ctx.resume();
    this.start(from ?? (this.parked >= 0.999 ? 0 : this.parked));
  }

  pause() {
    this.parked = this.position();
    this.stop();
  }

  seek(fraction: number) {
    const f = Math.min(0.9999, Math.max(0, fraction));
    if (this.voice) this.start(f);
    else this.parked = f;
  }

  private start(fraction: number) {
    const track = this.audible();
    const buffer = this.buffers[track];
    if (!buffer) return;
    const now = this.ctx.currentTime;
    const src = this.ctx.createBufferSource();
    src.buffer = buffer;
    src.loop = this.looping;
    const gain = this.ctx.createGain();
    gain.gain.setValueAtTime(0, now);
    gain.gain.linearRampToValueAtTime(this.trims[track], now + FADE);
    src.connect(gain).connect(this.monitor);
    const offset = Math.min(buffer.duration - 0.001, Math.max(0, fraction * buffer.duration));
    src.start(now, offset);
    const voice: Voice = { src, gain, buffer, t0: now - offset };
    src.onended = () => {
      if (this.voice === voice) {
        this.voice = null;
        this.parked = 0;
        this.onEnded();
      }
    };
    this.release(this.voice);
    this.voice = voice;
  }

  private release(v: Voice | null) {
    if (!v) return;
    const now = this.ctx.currentTime;
    v.gain.gain.cancelScheduledValues(now);
    v.gain.gain.setValueAtTime(v.gain.gain.value, now);
    v.gain.gain.linearRampToValueAtTime(0, now + FADE);
    v.src.onended = null;
    try {
      v.src.stop(now + FADE + 0.01);
    } catch {
      /* already stopped */
    }
  }

  private stop() {
    this.release(this.voice);
    this.voice = null;
  }

  /** Builds an AudioBuffer from interleaved stereo. */
  makeBuffer(interleaved: Float32Array, sampleRate: number): AudioBuffer {
    const frames = Math.floor(interleaved.length / 2);
    const b = this.ctx.createBuffer(2, Math.max(1, frames), sampleRate);
    const l = b.getChannelData(0);
    const r = b.getChannelData(1);
    for (let i = 0; i < frames; i++) {
      l[i] = interleaved[2 * i];
      r[i] = interleaved[2 * i + 1];
    }
    return b;
  }

  dispose() {
    this.stop();
    void this.ctx.close();
  }
}
