import { useEffect, useRef } from 'react';
import type { Track } from '../audio/player';
import { Icon, Segmented, Toggle } from './Controls';

interface TransportProps {
  playing: boolean;
  onPlayPause: () => void;
  onRestart: () => void;
  track: Track;
  onTrack: (t: Track) => void;
  looping: boolean;
  onLoop: (on: boolean) => void;
  mono: boolean;
  onMono: (on: boolean) => void;
  levelMatch: boolean;
  onLevelMatch: (on: boolean) => void;
  /** Seconds into / length of the audible track, polled per frame. */
  seconds: () => number;
  duration: number;
  /** Render state for the status readout. */
  rendering: { stage: string; value: number } | null;
  renderMs: number | null;
  disabled: boolean;
}

const STAGE_LABELS: Record<string, string> = {
  beats: 'slicing beats',
  tempo: 'stretching time',
  match: 'matching tone',
  done: 'finishing',
};

const clock = (s: number) => {
  const m = Math.floor(s / 60);
  const sec = s - m * 60;
  return `${m}:${sec.toFixed(1).padStart(4, '0')}`;
};

export function Transport(p: TransportProps) {
  const timeRef = useRef<HTMLSpanElement>(null);
  const { seconds } = p;
  useEffect(() => {
    let raf = 0;
    const tick = () => {
      if (timeRef.current) timeRef.current.textContent = clock(seconds());
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [seconds]);

  return (
    <div className="flex h-12 items-center gap-3 px-4">
      <button
        onClick={p.onPlayPause}
        disabled={p.disabled}
        className={`grid h-8 w-8 place-items-center rounded transition-colors disabled:opacity-40 ${p.playing ? 'bg-amber text-ink-900' : 'bg-text text-ink-900 hover:bg-white'}`}
        title="Play / pause (Space)"
        aria-label={p.playing ? 'Pause' : 'Play'}
      >
        {p.playing ? <Icon.Pause /> : <Icon.Play />}
      </button>
      <button className="btn w-8 justify-center px-0" onClick={p.onRestart} disabled={p.disabled} title="Back to start (Home)" aria-label="Back to start">
        <Icon.Restart />
      </button>
      <div className="num w-36 whitespace-nowrap text-sm">
        <span ref={timeRef} className="text-text">
          0:00.0
        </span>
        <span className="text-dim"> / {clock(p.duration)}</span>
      </div>

      <div className="mx-1 h-5 w-px bg-ink-400" />

      <div title="Compare (A)">
        <Segmented
          size="md"
          value={p.track}
          onChange={p.onTrack}
          disabled={p.disabled}
          options={[
            { value: 'original', label: 'A · Original' },
            { value: 'processed', label: 'B · Processed' },
          ]}
        />
      </div>
      <Toggle on={p.levelMatch} onChange={p.onLevelMatch} title="Monitor both versions at the same loudness, so you hear the processing, not the volume" disabled={p.disabled}>
        <span className="text-2xs font-semibold">LU</span> Match
      </Toggle>
      <Toggle on={p.looping} onChange={p.onLoop} title="Loop playback (L)" disabled={p.disabled}>
        <Icon.Loop /> Loop
      </Toggle>
      <Toggle on={p.mono} onChange={p.onMono} title="Mono check (M)" disabled={p.disabled}>
        <Icon.Mono /> Mono
      </Toggle>

      <div className="ml-auto flex min-w-[220px] items-center justify-end gap-3">
        {p.rendering ? (
          <>
            <span className="text-xs text-amber">
              Rendering <span className="text-label">· {STAGE_LABELS[p.rendering.stage] ?? p.rendering.stage}</span>
            </span>
            <div className="h-1 w-24 overflow-hidden rounded-full bg-ink-500">
              <div className="h-full rounded-full bg-amber transition-[width] duration-150" style={{ width: `${Math.max(4, p.rendering.value * 100)}%` }} />
            </div>
          </>
        ) : p.renderMs !== null ? (
          <span className="num text-2xs text-dim">rendered in {(p.renderMs / 1000).toFixed(2)} s</span>
        ) : null}
      </div>
    </div>
  );
}
