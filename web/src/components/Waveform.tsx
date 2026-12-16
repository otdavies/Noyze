import { useEffect, useMemo, useRef } from 'react';

interface WaveformProps {
  buffer: AudioBuffer | null;
  /** Beat positions in samples of `buffer`. */
  beats: number[];
  downbeat: number;
  /** Polled every frame (fraction 0..1). */
  position: () => number;
  onSeek: (fraction: number) => void;
  /** Dims the drawing while a newer render is computing. */
  stale: boolean;
  tint: 'mint' | 'label';
}

const BUCKETS = 3000;

/** Per-bucket min/max for each channel, computed once per buffer. */
function peaks(buffer: AudioBuffer): Float32Array[] {
  const out: Float32Array[] = [];
  for (let c = 0; c < Math.min(2, buffer.numberOfChannels); c++) {
    const data = buffer.getChannelData(c);
    const step = data.length / BUCKETS;
    const p = new Float32Array(BUCKETS * 2);
    for (let b = 0; b < BUCKETS; b++) {
      let lo = 0;
      let hi = 0;
      const end = Math.min(data.length, Math.floor((b + 1) * step));
      for (let i = Math.floor(b * step); i < end; i++) {
        const v = data[i];
        if (v < lo) lo = v;
        else if (v > hi) hi = v;
      }
      p[2 * b] = lo;
      p[2 * b + 1] = hi;
    }
    out.push(p);
  }
  if (out.length === 1) out.push(out[0]);
  return out;
}

const COLORS = { mint: '#61DFBC', label: '#98A2AA' };

export function Waveform({ buffer, beats, downbeat, position, onSeek, stale, tint }: WaveformProps) {
  const base = useRef<HTMLCanvasElement>(null);
  const head = useRef<HTMLCanvasElement>(null);
  const wrap = useRef<HTMLDivElement>(null);
  const data = useMemo(() => (buffer ? peaks(buffer) : null), [buffer]);

  // Static layer: lanes, beat grid, bar numbers, waveform.
  useEffect(() => {
    const draw = () => {
      const c = base.current;
      const w = wrap.current;
      if (!c || !w) return;
      const dpr = window.devicePixelRatio || 1;
      const W = w.clientWidth;
      const H = w.clientHeight;
      c.width = W * dpr;
      c.height = H * dpr;
      c.style.width = `${W}px`;
      c.style.height = `${H}px`;
      const g = c.getContext('2d')!;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, W, H);
      const ruler = 18;
      const laneH = (H - ruler) / 2;

      g.fillStyle = '#30363B';
      g.fillRect(0, ruler + laneH, W, 1);
      for (const lane of [0, 1]) {
        g.fillStyle = '#1F2327';
        g.fillRect(0, ruler + lane * laneH + laneH / 2, W, 1);
      }
      if (!buffer || !data) return;

      // Beat grid: bars labelled, beats faint.
      const len = buffer.length;
      g.font = '500 10px "IBM Plex Mono", monospace';
      g.textBaseline = 'middle';
      let lastLabel = -Infinity;
      beats.forEach((s, i) => {
        const x = Math.round((s / len) * W) + 0.5;
        const isBar = i >= downbeat && (i - downbeat) % 4 === 0;
        if (isBar) {
          const bar = (i - downbeat) / 4 + 1;
          g.fillStyle = '#30363B';
          g.fillRect(x, ruler, 1, H - ruler);
          if (x - lastLabel > 28) {
            g.fillStyle = '#69737B';
            g.fillText(String(bar), x + 3, ruler / 2);
            lastLabel = x;
          }
          g.fillStyle = '#454D54';
          g.fillRect(x, ruler - 5, 1, 5);
        } else if (W / Math.max(1, beats.length) > 3) {
          g.fillStyle = '#1C2024';
          g.fillRect(x, ruler, 1, H - ruler);
        }
      });

      // Waveform, one lane per channel.
      const color = COLORS[tint];
      for (let ch = 0; ch < 2; ch++) {
        const p = data[ch];
        const mid = ruler + ch * laneH + laneH / 2;
        const amp = laneH / 2 - 3;
        g.fillStyle = color;
        g.globalAlpha = 0.9;
        for (let x = 0; x < W; x++) {
          const b0 = Math.floor((x / W) * BUCKETS);
          const b1 = Math.max(b0 + 1, Math.floor(((x + 1) / W) * BUCKETS));
          let lo = 0;
          let hi = 0;
          for (let b = b0; b < b1 && b < BUCKETS; b++) {
            lo = Math.min(lo, p[2 * b]);
            hi = Math.max(hi, p[2 * b + 1]);
          }
          const y0 = mid - Math.min(1, hi) * amp;
          const y1 = mid - Math.max(-1, lo) * amp;
          g.fillRect(x, y0, 1, Math.max(1, y1 - y0));
        }
        g.globalAlpha = 1;
      }
      g.fillStyle = '#69737B';
      g.font = '500 9px "IBM Plex Mono", monospace';
      g.fillText('L', 6, ruler + 10);
      g.fillText('R', 6, ruler + laneH + 10);
    };
    draw();
    const ro = new ResizeObserver(draw);
    if (wrap.current) ro.observe(wrap.current);
    return () => ro.disconnect();
  }, [buffer, data, beats, downbeat, tint]);

  // Playhead layer, redrawn every frame.
  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const c = head.current;
      const w = wrap.current;
      if (c && w) {
        const dpr = window.devicePixelRatio || 1;
        const W = w.clientWidth;
        const H = w.clientHeight;
        if (c.width !== W * dpr || c.height !== H * dpr) {
          c.width = W * dpr;
          c.height = H * dpr;
          c.style.width = `${W}px`;
          c.style.height = `${H}px`;
        }
        const g = c.getContext('2d')!;
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
        g.clearRect(0, 0, W, H);
        if (buffer) {
          const x = Math.round(position() * W) + 0.5;
          g.fillStyle = '#10121488';
          g.fillRect(0, 18, x, H - 18);
          g.fillStyle = '#FFB454';
          g.fillRect(x - 0.5, 0, 1.5, H);
          g.beginPath();
          g.moveTo(x - 4, 0);
          g.lineTo(x + 4, 0);
          g.lineTo(x, 6);
          g.fill();
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [buffer, position]);

  const seek = (e: React.PointerEvent) => {
    if (!buffer || !wrap.current) return;
    const r = wrap.current.getBoundingClientRect();
    onSeek((e.clientX - r.left) / r.width);
  };

  return (
    <div
      ref={wrap}
      className={`relative h-full w-full cursor-pointer select-none transition-opacity duration-300 ${stale ? 'opacity-60' : ''}`}
      onPointerDown={seek}
      onPointerMove={(e) => e.buttons === 1 && seek(e)}
    >
      <canvas ref={base} className="absolute inset-0" />
      <canvas ref={head} className="pointer-events-none absolute inset-0" />
    </div>
  );
}
