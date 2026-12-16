import { useEffect, useRef } from 'react';
import type { Report } from '../dsp/types';

interface MetersProps {
  analyserL: AnalyserNode | null;
  analyserR: AnalyserNode | null;
  /** Measured loudness of the source and the current render. */
  sourceLufs: number | null;
  sourcePeak: number | null;
  report: Report | null;
  /** Monitoring offset applied for loudness-matched A/B, in dB. */
  matchOffsetDb: number | null;
}

const FLOOR = -60;
const pos = (db: number) => Math.min(1, Math.max(0, (db - FLOOR) / -FLOOR));

/** Fixed-point with no "-0.0". */
const fixed = (v: number, digits = 1) => (Math.abs(v) < 0.5 * 10 ** -digits ? 0 : v).toFixed(digits);
const fmt = (v: number | null | undefined, digits = 1) => (v === null || v === undefined || v < -99 ? '—' : fixed(v, digits));

function Stat({ label, value, unit, tone }: { label: string; value: string; unit: string; tone?: 'hot' | 'mint' | 'amber' }) {
  const color = tone === 'hot' ? 'text-hot' : tone === 'mint' ? 'text-mint' : tone === 'amber' ? 'text-amber' : 'text-text';
  return (
    <div className="flex items-baseline justify-between gap-2 py-1">
      <span className="text-2xs text-label">{label}</span>
      <span className="num text-sm">
        <span className={color}>{value}</span>
        <span className="ml-1 text-2xs text-dim">{unit}</span>
      </span>
    </div>
  );
}

/** Live peak/RMS bars and correlation from the monitor bus, plus render measurements. */
export function Meters({ analyserL, analyserR, sourceLufs, sourcePeak, report, matchOffsetDb }: MetersProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const corrRef = useRef<HTMLDivElement>(null);
  const corrValRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!analyserL || !analyserR) return;
    const n = analyserL.fftSize;
    const l = new Float32Array(n);
    const r = new Float32Array(n);
    const hold = [FLOOR, FLOOR];
    const holdAge = [0, 0];
    const disp = [FLOOR, FLOOR];
    const rmsDisp = [FLOOR, FLOOR];
    let corr = 1;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      analyserL.getFloatTimeDomainData(l);
      analyserR.getFloatTimeDomainData(r);
      let pl = 0, pr = 0, sl = 0, sr = 0, slr = 0;
      for (let i = 0; i < n; i++) {
        const a = l[i];
        const b = r[i];
        pl = Math.max(pl, Math.abs(a));
        pr = Math.max(pr, Math.abs(b));
        sl += a * a;
        sr += b * b;
        slr += a * b;
      }
      const peaks = [pl, pr].map((p) => (p > 1e-6 ? 20 * Math.log10(p) : FLOOR));
      const rms = [sl, sr].map((s) => (s > 1e-12 ? 10 * Math.log10(s / n) : FLOOR));
      for (let c = 0; c < 2; c++) {
        // Instant attack, 20 dB/s fall; peak hold 1.2 s.
        disp[c] = Math.max(peaks[c], disp[c] - 20 * dt);
        rmsDisp[c] = Math.max(rms[c], rmsDisp[c] - 12 * dt);
        holdAge[c] += dt;
        if (peaks[c] >= hold[c] || holdAge[c] > 1.2) {
          hold[c] = peaks[c];
          holdAge[c] = 0;
        }
      }
      const denom = Math.sqrt(sl * sr);
      const target = denom > 1e-9 ? slr / denom : corr;
      corr += (target - corr) * Math.min(1, dt * 4);

      const c = canvas.current;
      if (c) {
        const dpr = window.devicePixelRatio || 1;
        const W = c.clientWidth;
        const H = c.clientHeight;
        if (c.width !== W * dpr) {
          c.width = W * dpr;
          c.height = H * dpr;
        }
        const g = c.getContext('2d')!;
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
        g.clearRect(0, 0, W, H);
        const barW = 10;
        const gap = 4;
        for (let ch = 0; ch < 2; ch++) {
          const x = ch * (barW + gap);
          g.fillStyle = '#15181A';
          g.fillRect(x, 0, barW, H);
          const yp = H * (1 - pos(disp[ch]));
          const yr = H * (1 - pos(rmsDisp[ch]));
          const grad = g.createLinearGradient(0, H, 0, 0);
          grad.addColorStop(0, '#2F7A66');
          grad.addColorStop(pos(-12), '#61DFBC');
          grad.addColorStop(pos(-3), '#FFB454');
          grad.addColorStop(1, '#FF555D');
          g.fillStyle = grad;
          g.globalAlpha = 0.45;
          g.fillRect(x, yp, barW, H - yp);
          g.globalAlpha = 1;
          g.fillRect(x, yr, barW, H - yr);
          const yh = H * (1 - pos(hold[ch]));
          g.fillStyle = hold[ch] > -0.5 ? '#FF555D' : '#E8EAE7';
          g.fillRect(x, yh, barW, 1.5);
        }
        // Scale
        g.font = '9px "IBM Plex Mono", monospace';
        g.textBaseline = 'middle';
        for (const db of [0, -6, -12, -18, -24, -36, -48]) {
          const y = Math.max(5, Math.min(H - 5, H * (1 - pos(db))));
          g.fillStyle = '#30363B';
          g.fillRect(2 * (barW + gap) - 2, y, 4, 1);
          g.fillStyle = '#69737B';
          g.fillText(db === 0 ? ' 0' : String(db), 2 * (barW + gap) + 5, y);
        }
      }
      if (corrRef.current) corrRef.current.style.left = `${((corr + 1) / 2) * 100}%`;
      if (corrValRef.current) corrValRef.current.textContent = corr.toFixed(2);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [analyserL, analyserR]);

  const delta = report && sourceLufs !== null && sourceLufs > -99 && report.lufs > -99 ? report.lufs - sourceLufs : null;

  return (
    <div className="flex h-full flex-col gap-4">
      <div>
        <div className="eyebrow mb-2">Monitor</div>
        <canvas ref={canvas} className="h-44 w-[72px]" />
        <div className="mt-3">
          <div className="flex justify-between text-2xs text-dim">
            <span>−1</span>
            <span>Phase</span>
            <span>+1</span>
          </div>
          <div className="relative mt-1 h-1.5 rounded-full bg-ink-800">
            <div className="absolute left-1/2 top-0 h-full w-px bg-ink-400" />
            <div ref={corrRef} className="absolute top-1/2 h-2.5 w-1 -translate-x-1/2 -translate-y-1/2 rounded-sm bg-mint" style={{ left: '100%' }} />
          </div>
          <div className="mt-1 text-right">
            <span ref={corrValRef} className="num text-2xs text-label">
              1.00
            </span>
          </div>
        </div>
      </div>

      <div className="border-t border-ink-400/60 pt-3">
        <div className="eyebrow mb-1">Render</div>
        <Stat label="Integrated" value={fmt(report?.lufs)} unit="LUFS" />
        <Stat label="True peak" value={fmt(report?.truePeakDb)} unit="dBTP" tone={report && report.truePeakDb > -0.05 ? 'hot' : undefined} />
        <Stat label="Limiting" value={report ? (report.gainReductionDb < -0.05 ? report.gainReductionDb.toFixed(1) : '0.0') : '—'} unit="dB" tone={report && report.gainReductionDb < -6 ? 'amber' : undefined} />
        <Stat label="vs source" value={delta === null ? '—' : `${delta >= 0.05 ? '+' : ''}${fixed(delta)}`} unit="LU" />
      </div>

      <div className="border-t border-ink-400/60 pt-3">
        <div className="eyebrow mb-1">Source</div>
        <Stat label="Integrated" value={fmt(sourceLufs)} unit="LUFS" />
        <Stat label="True peak" value={fmt(sourcePeak)} unit="dBTP" />
      </div>

      {matchOffsetDb !== null && (
        <div className="rounded border border-mint-dim/60 bg-mint-glow px-2 py-1.5 text-2xs leading-snug text-mint">
          Level-matched A/B: louder side monitored {Math.abs(matchOffsetDb).toFixed(1)} dB down. Export is unaffected.
        </div>
      )}
    </div>
  );
}
