import { useEffect, useRef, useState } from 'react';
import { type EffectParams, type ParamValue, type SliderParam, getEffect } from '../dsp/effectRegistry';
import type { Analysis } from '../dsp/types';
import { Icon, ParamSlider, Power, Segmented } from './Controls';

interface TempoEditorProps {
  analysis: Analysis | null;
  analyzing: boolean;
  tempo: EffectParams | null;
  pitch: EffectParams | null;
  /** Params to show while an effect is off (stashed or default). */
  tempoShown: EffectParams;
  pitchShown: EffectParams;
  onTempo: (params: EffectParams | null) => void;
  onPitch: (params: EffectParams | null) => void;
  /** Re-analyses with a forced source tempo. */
  onFixBpm: (bpm: number) => void;
  /** Bumped by the T shortcut to register a tap. */
  tapSignal: number;
}

const MIN_BPM = 30;
const MAX_BPM = 300;
const QUICK = [0.75, 0.85, 0.9, 1, 1.1, 1.15, 1.25];

/** BPM-first editor for the Tempo and Pitch stages (both keep their own registry params). */
export function TempoEditor({ analysis, analyzing, tempo, pitch, tempoShown, pitchShown, onTempo, onPitch, onFixBpm, tapSignal }: TempoEditorProps) {
  const tempoDef = getEffect('tempo');
  const pitchDef = getEffect('pitch');
  const ratioParam = tempoDef.params.find((p) => p.key === 'ratio') as SliderParam;
  const source = analysis?.bpm ?? 0;
  const ratio = tempoShown.ratio as number;
  const mode = tempoShown.mode as string;
  const target = source * ratio;

  const setTempo = (patch: Record<string, ParamValue>) => onTempo({ ...tempoShown, ...patch });
  const setRatio = (r: number) => setTempo({ ratio: Math.min(ratioParam.max, Math.max(ratioParam.min, Number(r.toFixed(5)))) });
  const setTarget = (bpm: number) => source > 0 && setRatio(Math.min(MAX_BPM, Math.max(MIN_BPM, bpm)) / source);

  const [typed, setTyped] = useState<string | null>(null);
  const [fixing, setFixing] = useState<string | null>(null);

  // Tap tempo: average of the last taps, reset after 2 s of silence.
  const taps = useRef<number[]>([]);
  const [tapBpm, setTapBpm] = useState<number | null>(null);
  const tap = () => {
    const now = performance.now();
    const t = taps.current;
    if (t.length && now - t[t.length - 1] > 2000) t.length = 0;
    t.push(now);
    if (t.length > 9) t.shift();
    if (t.length >= 3) setTapBpm(60000 / ((t[t.length - 1] - t[0]) / (t.length - 1)));
  };
  const lastSignal = useRef(tapSignal);
  useEffect(() => {
    if (tapSignal !== lastSignal.current) {
      lastSignal.current = tapSignal;
      tap();
    }
  });

  const confidence = analysis ? Math.round(analysis.confidence * 100) : 0;

  return (
    <section className="flex flex-col gap-6">
      <header className="flex items-start gap-3">
        <div className="pt-1">
          <Power on={tempo !== null} onChange={(on) => onTempo(on ? tempoShown : null)} label="Tempo" />
        </div>
        <div className="flex-1">
          <div className="flex items-center gap-3">
            <h2 className="text-lg font-medium tracking-tight">Tempo</h2>
            <span className="eyebrow">time</span>
          </div>
          <p className="mt-1 max-w-xl text-xs leading-relaxed text-label">{tempoDef.blurb}</p>
        </div>
      </header>

      {/* Source → target readout */}
      <div className="panel grid grid-cols-[1fr_auto_1fr] items-center gap-4 p-4">
        <div>
          <div className="eyebrow mb-1">Detected</div>
          <div className="num text-3xl font-medium text-label">{analyzing ? '…' : source ? source.toFixed(2) : '—'}</div>
          <div className="mt-2 flex flex-wrap items-center gap-1.5">
            <span className={`num rounded px-1.5 py-0.5 text-2xs ${confidence >= 50 ? 'bg-mint-glow text-mint' : 'bg-amber/10 text-amber'}`}>{confidence}% sure</span>
            <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => onFixBpm(source / 2)} title="Detected tempo is double the real one">
              ×½
            </button>
            <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => onFixBpm(source * 2)} title="Detected tempo is half the real one">
              ×2
            </button>
            {fixing === null ? (
              <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => setFixing(source.toFixed(2))}>
                Set…
              </button>
            ) : (
              <input
                autoFocus
                className="num h-6 w-20 rounded border border-mint-dim bg-ink-900 px-1.5 text-xs outline-none"
                value={fixing}
                onChange={(e) => setFixing(e.target.value)}
                onBlur={() => setFixing(null)}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === 'Enter') {
                    const v = parseFloat(fixing);
                    if (v >= MIN_BPM && v <= MAX_BPM) onFixBpm(v);
                    setFixing(null);
                  }
                  if (e.key === 'Escape') setFixing(null);
                }}
              />
            )}
          </div>
        </div>
        <svg width="28" height="16" viewBox="0 0 28 16" className="text-ink-300">
          <path d="M2 8h22M18 3l6 5-6 5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        <div className="text-right">
          <div className="eyebrow mb-1">Target BPM</div>
          {typed === null ? (
            <button
              className={`num text-3xl font-medium ${tempo ? 'text-mint' : 'text-text'} hover:underline decoration-ink-300 underline-offset-4`}
              disabled={!source}
              onClick={() => setTyped(target.toFixed(2))}
              title="Click to type a BPM"
            >
              {source ? target.toFixed(2) : '—'}
            </button>
          ) : (
            <input
              autoFocus
              className="num w-32 rounded border border-mint-dim bg-ink-900 px-2 text-right text-3xl font-medium text-mint outline-none"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              onBlur={() => setTyped(null)}
              onKeyDown={(e) => {
                e.stopPropagation();
                if (e.key === 'Enter') {
                  const v = parseFloat(typed);
                  if (Number.isFinite(v)) setTarget(v);
                  setTyped(null);
                }
                if (e.key === 'Escape') setTyped(null);
              }}
            />
          )}
          <div className="num mt-2 text-2xs text-label">
            {(ratio * 100).toFixed(1)}% speed
            {mode === 'tape' && <span className="text-amber"> · {(12 * Math.log2(ratio)).toFixed(2)} st</span>}
          </div>
        </div>
      </div>

      <div className="flex flex-col gap-2.5">
        <ParamSlider param={ratioParam} value={ratio} onChange={setRatio} display={(r) => (source ? `${(source * r).toFixed(1)}` : `${(r * 100).toFixed(1)}%`)} />
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">Quick</span>
          <div className="flex flex-wrap gap-1">
            {QUICK.map((q) => (
              <button key={q} className={`btn h-6 px-2 text-2xs num ${Math.abs(ratio - q) < 1e-4 ? 'btn-on' : ''}`} onClick={() => setRatio(q)}>
                {q === 1 ? 'orig' : `${q}×`}
              </button>
            ))}
            <span className="mx-1 w-px bg-ink-400" />
            <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => setTarget(Math.round(target) - 1)}>
              −1
            </button>
            <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => setTarget(Math.round(target))}>
              round
            </button>
            <button className="btn h-6 px-2 text-2xs" disabled={!source} onClick={() => setTarget(Math.round(target) + 1)}>
              +1
            </button>
          </div>
        </div>
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">Mode</span>
          <div>
            <Segmented
              options={[{ value: 'stretch', label: 'Keep pitch' }, { value: 'tape', label: 'Tape (pitch follows)' }]}
              value={mode}
              onChange={(m) => setTempo({ mode: m })}
            />
          </div>
        </div>
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">Tap</span>
          <div className="flex items-center gap-2">
            <button className="btn" onClick={tap} title="Tap along (shortcut: T)">
              <Icon.Tap /> Tap
            </button>
            <span className="num text-xs text-label">{tapBpm ? `${tapBpm.toFixed(1)} BPM` : 'tap 3+ times'}</span>
            {tapBpm && (
              <>
                <button className="btn h-6 px-2 text-2xs" onClick={() => setTarget(tapBpm)} title="Make the song play at the tapped tempo">
                  Use as target
                </button>
                <button className="btn h-6 px-2 text-2xs" onClick={() => onFixBpm(tapBpm)} title="The song's real tempo is what you tapped">
                  Fix detection
                </button>
              </>
            )}
          </div>
        </div>
      </div>

      <div className="border-t border-ink-400/60 pt-5">
        <header className="mb-4 flex items-start gap-3">
          <div className="pt-1">
            <Power on={pitch !== null} onChange={(on) => onPitch(on ? pitchShown : null)} label="Pitch" />
          </div>
          <div>
            <h3 className="text-base font-medium tracking-tight">Pitch</h3>
            <p className="mt-1 text-xs text-label">{pitchDef.blurb} Applied together with tempo in a single high-quality pass.</p>
          </div>
        </header>
        <div className={`flex flex-col gap-2.5 ${pitch ? '' : 'opacity-60'}`}>
          {pitchDef.params.map((p) => (
            <ParamSlider key={p.key} param={p as SliderParam} value={pitchShown[p.key] as number} onChange={(v) => onPitch({ ...pitchShown, [p.key]: v })} />
          ))}
        </div>
      </div>
    </section>
  );
}
