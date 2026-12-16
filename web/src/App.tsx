import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Player, type Track } from './audio/player';
import { WAV_FORMATS, type WavFormat, download, encodeWav } from './audio/wav';
import { DspClient } from './dsp/client';
import {
  type ChainConfig,
  type EffectId,
  type EffectParams,
  type ParamDef,
  type ParamValue,
  defaultParams,
  getEffect,
  initConfig,
  normalizeConfig,
} from './dsp/effectRegistry';
import { deleteUserPreset, loadUserPresets, saveUserPreset } from './dsp/presets';
import type { Analysis, Report } from './dsp/types';
import { type Vibe, blendVibes, rollVibe } from './dsp/vibes';
import { useHistory } from './hooks/useHistory';
import { Icon, Menu, MenuItem } from './components/Controls';
import { EffectEditor } from './components/EffectEditor';
import { PresetMenu, VibeMenu } from './components/Library';
import { Meters } from './components/Meters';
import { Rack } from './components/Rack';
import { TempoEditor } from './components/TempoEditor';
import { Transport } from './components/Transport';
import { Waveform } from './components/Waveform';

interface Loaded {
  name: string;
  buffer: AudioBuffer;
}

interface Render {
  buffer: AudioBuffer;
  interleaved: Float32Array;
  sampleRate: number;
  report: Report;
  ms: number;
}

/** Config changes settle this long before a render is requested (the client also coalesces). */
const RENDER_DEBOUNCE_MS = 150;

const dbToGain = (db: number) => Math.pow(10, db / 20);
const audible = (lufs: number | undefined | null): lufs is number => typeof lufs === 'number' && lufs > -70;

const isMasterTargetLocked = (p: ParamDef, params: EffectParams) => p.key === 'target' && params.matchSource === true;

export default function App() {
  const player = useMemo(() => new Player(), []);
  const client = useRef<DspClient | null>(null);

  const [source, setSource] = useState<Loaded | null>(null);
  const [reference, setReference] = useState<Loaded | null>(null);
  const [analysis, setAnalysis] = useState<Analysis | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const history = useHistory<ChainConfig>(initConfig());
  const config = history.value;
  const [presetName, setPresetName] = useState<string | null>('Init');
  const [selected, setSelected] = useState<EffectId>('tempo');
  const [render, setRender] = useState<Render | null>(null);
  const [rendering, setRendering] = useState<{ stage: string; value: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const [track, setTrack] = useState<Track>('processed');
  const [looping, setLooping] = useState(false);
  const [mono, setMono] = useState(false);
  const [levelMatch, setLevelMatch] = useState(true);
  const [userPresets, setUserPresets] = useState(loadUserPresets);
  const [tapSignal, setTapSignal] = useState(0);
  const [dragOver, setDragOver] = useState(false);
  /** Last params of each effect, so switching one off and on restores it. */
  const stash = useRef<Partial<Record<EffectId, EffectParams>>>({});
  const fileInput = useRef<HTMLInputElement>(null);
  const refInput = useRef<HTMLInputElement>(null);

  // ---- worker ----
  useEffect(() => {
    const c = new DspClient({
      onProgress: (stage, value) => setRendering({ stage, value }),
      onResult: (r) => {
        const buffer = player.makeBuffer(r.output, r.sampleRate);
        player.setProcessed(buffer);
        setRender({ buffer, interleaved: r.output, sampleRate: r.sampleRate, report: r.report, ms: r.ms });
        setRendering(null);
      },
      onError: (message) => {
        setError(message);
        setRendering(null);
      },
    });
    client.current = c;
    player.onEnded = () => setPlaying(false);
    return () => c.dispose();
  }, [player]);

  useEffect(() => () => player.dispose(), [player]);

  // ---- render on any change (debounced; stale results are dropped by the client) ----
  useEffect(() => {
    if (!source || !analysis) return;
    const t = setTimeout(() => {
      setRendering((r) => r ?? { stage: 'start', value: 0 });
      client.current?.render(config, analysis);
    }, RENDER_DEBOUNCE_MS);
    return () => clearTimeout(t);
  }, [config, analysis, source, reference]);

  // ---- loudness-matched monitoring ----
  const matchOffsetDb = levelMatch && audible(analysis?.lufs) && audible(render?.report.lufs) ? render!.report.lufs - analysis!.lufs : null;
  useEffect(() => {
    if (matchOffsetDb === null) {
      player.setTrims(1, 1);
      return;
    }
    // Turn the louder version down to the quieter one.
    player.setTrims(dbToGain(Math.min(0, -matchOffsetDb)), dbToGain(Math.min(0, matchOffsetDb)));
  }, [player, matchOffsetDb]);

  // ---- loading ----
  const decode = useCallback(async (file: File) => player.ctx.decodeAudioData(await file.arrayBuffer()), [player]);

  const loadSource = useCallback(
    async (file: File) => {
      setError(null);
      try {
        const buffer = await decode(file);
        player.setOriginal(buffer);
        setPlaying(false);
        setSource({ name: file.name, buffer });
        setRender(null);
        setRendering(null);
        setAnalysis(null);
        setAnalyzing(true);
        client.current!.setSource(buffer, reference?.buffer ?? null);
        setAnalysis(await client.current!.analyze(0));
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg !== 'Source replaced') setError(`Could not open ${file.name}: ${msg}`);
      } finally {
        setAnalyzing(false);
      }
    },
    [decode, player, reference],
  );

  const loadReference = useCallback(
    async (file: File | null) => {
      setError(null);
      try {
        const loaded = file ? { name: file.name, buffer: await decode(file) } : null;
        client.current!.setReference(loaded?.buffer ?? null);
        setReference(loaded);
      } catch (e) {
        setError(`Could not open reference: ${e instanceof Error ? e.message : String(e)}`);
      }
    },
    [decode],
  );

  const fixBpm = useCallback(async (bpm: number) => {
    if (!client.current) return;
    setAnalyzing(true);
    try {
      setAnalysis(await client.current.analyze(bpm));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setAnalyzing(false);
    }
  }, []);

  // ---- config edits (all through history) ----
  const shown = useCallback(
    (id: EffectId): EffectParams => {
      const live = config[id];
      if (live) return live;
      return (stash.current[id] ??= defaultParams(id));
    },
    [config],
  );

  const setEffect = useCallback(
    (id: EffectId, params: EffectParams | null, mergeKey?: string) => {
      if (params) stash.current[id] = params;
      history.set((c) => ({ ...c, [id]: params }), mergeKey);
      setPresetName(null);
    },
    [history],
  );

  const setParam = useCallback(
    (id: EffectId, key: string, value: ParamValue) => setEffect(id, { ...shown(id), [key]: value }, `${id}.${key}`),
    [setEffect, shown],
  );

  const applyConfig = useCallback(
    (next: ChainConfig, name: string | null) => {
      history.set(() => normalizeConfig(next));
      setPresetName(name);
    },
    [history],
  );

  const rollVibeCfg = useCallback((v: Vibe) => applyConfig(rollVibe(v), v.name), [applyConfig]);
  const blend = useCallback(() => {
    const b = blendVibes();
    applyConfig(b.config, b.label);
  }, [applyConfig]);

  // ---- transport ----
  const playPause = useCallback(() => {
    if (!source) return;
    if (player.playing) {
      player.pause();
      setPlaying(false);
    } else {
      player.play();
      setPlaying(true);
    }
  }, [player, source]);

  const restart = useCallback(() => player.seek(0), [player]);
  const chooseTrack = useCallback(
    (t: Track) => {
      player.setTrack(t);
      setTrack(t);
    },
    [player],
  );
  const toggleLoop = useCallback(
    (on: boolean) => {
      player.setLoop(on);
      setLooping(on);
    },
    [player],
  );
  const toggleMono = useCallback(
    (on: boolean) => {
      player.setMono(on);
      setMono(on);
    },
    [player],
  );
  const position = useCallback(() => player.position(), [player]);
  const seconds = useCallback(() => player.seconds(), [player]);
  const seek = useCallback((f: number) => player.seek(f), [player]);

  // ---- export ----
  const exportWav = useCallback(
    (format: WavFormat) => {
      if (!render || !source) return;
      const base = source.name.replace(/\.[^.]+$/, '');
      const tempo = config.tempo && analysis ? ` ${(analysis.bpm * (config.tempo.ratio as number)).toFixed(0)}bpm` : '';
      download(encodeWav(render.interleaved, render.sampleRate, format), `${base} (noyze${tempo}).wav`);
    },
    [render, source, config.tempo, analysis],
  );

  // ---- keyboard ----
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA') return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        if (e.shiftKey) history.redo();
        else history.undo();
        return;
      }
      if (mod && e.key.toLowerCase() === 'y') {
        e.preventDefault();
        history.redo();
        return;
      }
      if (mod || e.altKey) return;
      switch (e.key) {
        case ' ':
          e.preventDefault();
          playPause();
          break;
        case 'Home':
          e.preventDefault();
          restart();
          break;
        case 'a':
        case 'A':
          chooseTrack(player.current === 'original' ? 'processed' : 'original');
          break;
        case 'l':
        case 'L':
          toggleLoop(!looping);
          break;
        case 'm':
        case 'M':
          toggleMono(!mono);
          break;
        case 't':
        case 'T':
          setSelected('tempo');
          setTapSignal((n) => n + 1);
          break;
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [history, playPause, restart, chooseTrack, toggleLoop, toggleMono, looping, mono, player]);

  // ---- drag & drop ----
  const onDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDragOver(false);
    const f = e.dataTransfer.files[0];
    if (f) void loadSource(f);
  };

  // ---- view ----
  const def = getEffect(selected);
  const showProcessed = track === 'processed' && render !== null;
  const waveBuffer = showProcessed ? render.buffer : source?.buffer ?? null;
  const waveBeats = showProcessed ? render.report.beats : analysis?.beats ?? [];
  const waveDownbeat = showProcessed ? render.report.downbeat : analysis?.downbeat ?? 0;
  const duration = waveBuffer?.duration ?? 0;
  const totalBars = analysis ? Math.max(0, Math.floor((analysis.beats.length - analysis.downbeat - 1) / 4)) : 0;

  let editor: React.ReactNode;
  if (def.editor === 'tempo') {
    editor = (
      <TempoEditor
        analysis={analysis}
        analyzing={analyzing}
        tempo={config.tempo}
        pitch={config.pitch}
        tempoShown={shown('tempo')}
        pitchShown={shown('pitch')}
        onTempo={(p) => setEffect('tempo', p, p ? 'tempo' : undefined)}
        onPitch={(p) => setEffect('pitch', p, p ? 'pitch' : undefined)}
        onFixBpm={fixBpm}
        tapSignal={tapSignal}
      />
    );
  } else {
    editor = (
      <EffectEditor
        key={def.id}
        def={def}
        params={shown(selected)}
        on={config[selected] !== null}
        onToggle={(on) => setEffect(selected, on ? shown(selected) : null)}
        onChange={(k, v) => setParam(selected, k, v)}
        onReset={(p) => setEffect(selected, p)}
        isDisabled={selected === 'master' ? isMasterTargetLocked : undefined}
      >
        {def.needsReference && (
          <div className="panel flex items-center gap-3 p-3">
            <div className="min-w-0 flex-1">
              <div className="eyebrow mb-0.5">Reference track</div>
              <div className="truncate text-xs">{reference ? reference.name : <span className="text-amber">None loaded: Match has nothing to aim at yet</span>}</div>
            </div>
            <button className="btn" onClick={() => refInput.current?.click()}>
              <Icon.Folder /> {reference ? 'Replace' : 'Load reference'}
            </button>
            {reference && (
              <button className="btn" onClick={() => void loadReference(null)} aria-label="Remove reference">
                <Icon.Close />
              </button>
            )}
          </div>
        )}
        {selected === 'loop' && analysis && (
          <p className="text-2xs text-label">
            Detected <span className="num text-text">{totalBars}</span> full bars. Bars count from the first downbeat; the start is clamped so the loop fits.
          </p>
        )}
      </EffectEditor>
    );
  }

  return (
    <div
      className="flex h-screen min-h-[640px] flex-col overflow-hidden bg-ink-900"
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={(e) => e.currentTarget === e.target && setDragOver(false)}
      onDrop={onDrop}
    >
      <input ref={fileInput} type="file" accept="audio/*,.wav,.mp3,.flac,.ogg,.m4a,.aac" hidden onChange={(e) => e.target.files?.[0] && void loadSource(e.target.files[0])} />
      <input ref={refInput} type="file" accept="audio/*" hidden onChange={(e) => e.target.files?.[0] && void loadReference(e.target.files[0])} />

      {/* Header */}
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-ink-400/70 bg-ink-950 px-4">
        <div className="flex items-center gap-2">
          <span className="h-2 w-2 rounded-full bg-mint shadow-[0_0_10px_#61DFBC]" />
          <span className="font-mono text-sm font-semibold tracking-[0.3em]">NOYZE</span>
        </div>
        <div className="mx-2 h-5 w-px bg-ink-400" />
        <button className="btn" onClick={() => fileInput.current?.click()}>
          <Icon.Folder /> Open
        </button>
        {source && (
          <div className="min-w-0 text-xs">
            <span className="truncate text-text">{source.name}</span>
            <span className="num ml-2 text-dim">
              {(source.buffer.sampleRate / 1000).toFixed(1)} kHz · {source.buffer.numberOfChannels === 1 ? 'mono' : 'stereo'}
              {analysis && ` · ${analysis.bpm.toFixed(1)} BPM`}
            </span>
          </div>
        )}
        <div className="ml-auto flex items-center gap-1.5">
          <VibeMenu onRoll={rollVibeCfg} onBlend={blend} />
          <PresetMenu
            current={presetName}
            userPresets={userPresets}
            onLoad={(c, name) => applyConfig(c, name)}
            onSave={(name) => {
              setUserPresets(saveUserPreset(name, config));
              setPresetName(name);
            }}
            onDelete={(name) => setUserPresets(deleteUserPreset(name))}
          />
          <div className="mx-1 h-5 w-px bg-ink-400" />
          <button className="btn w-7 justify-center px-0" onClick={history.undo} disabled={!history.canUndo} title="Undo (Ctrl+Z)" aria-label="Undo">
            <Icon.Undo />
          </button>
          <button className="btn w-7 justify-center px-0" onClick={history.redo} disabled={!history.canRedo} title="Redo (Ctrl+Shift+Z)" aria-label="Redo">
            <Icon.Redo />
          </button>
          <div className="mx-1 h-5 w-px bg-ink-400" />
          <Menu label={<><Icon.Download /> Export</>} disabled={!render || rendering !== null}>
            {(close) => (
              <div>
                {WAV_FORMATS.map((f) => (
                  <MenuItem key={f.id} onClick={() => (exportWav(f.id), close())} hint={f.id === 'pcm24' ? 'recommended' : undefined}>
                    {f.label}
                  </MenuItem>
                ))}
              </div>
            )}
          </Menu>
        </div>
      </header>

      {error && (
        <div className="flex shrink-0 items-center gap-3 border-b border-hot/40 bg-hot/10 px-4 py-2 text-xs text-hot">
          <span className="flex-1">{error}</span>
          <button onClick={() => setError(null)} aria-label="Dismiss">
            <Icon.Close />
          </button>
        </div>
      )}

      {!source ? (
        <EmptyState dragOver={dragOver} onOpen={() => fileInput.current?.click()} />
      ) : (
        <>
          {/* Transport + waveform */}
          <div className="shrink-0 border-b border-ink-400/70 bg-ink-800">
            <Transport
              playing={playing}
              onPlayPause={playPause}
              onRestart={restart}
              track={track}
              onTrack={chooseTrack}
              looping={looping}
              onLoop={toggleLoop}
              mono={mono}
              onMono={toggleMono}
              levelMatch={levelMatch}
              onLevelMatch={setLevelMatch}
              seconds={seconds}
              duration={duration}
              rendering={rendering}
              renderMs={render?.ms ?? null}
              disabled={!source}
            />
            <div className="h-[200px] px-4 pb-3">
              <div className="h-full overflow-hidden rounded border border-ink-400/60 bg-ink-950">
                {analyzing && !analysis ? (
                  <div className="grid h-full place-items-center text-xs text-label">Analysing tempo, beats and loudness…</div>
                ) : (
                  <Waveform
                    buffer={waveBuffer}
                    beats={waveBeats}
                    downbeat={waveDownbeat}
                    position={position}
                    onSeek={seek}
                    stale={rendering !== null}
                    tint={showProcessed ? 'mint' : 'label'}
                  />
                )}
              </div>
            </div>
          </div>

          {/* Rack · editor · meters */}
          <div className="grid min-h-0 flex-1 grid-cols-[260px_minmax(0,1fr)_208px]">
            <aside className="min-h-0 overflow-y-auto border-r border-ink-400/70 bg-ink-800 p-3">
              <Rack
                config={config}
                selected={selected}
                bpm={analysis?.bpm ?? 0}
                activeStage={rendering?.stage ?? null}
                onSelect={setSelected}
                onToggle={(id, on) => setEffect(id, on ? shown(id) : null)}
              />
            </aside>
            <main className="min-h-0 overflow-y-auto">
              <div className="mx-auto max-w-2xl px-8 py-6">{editor}</div>
            </main>
            <aside className="min-h-0 overflow-y-auto border-l border-ink-400/70 bg-ink-800 p-4">
              <Meters
                analyserL={player.analyserL}
                analyserR={player.analyserR}
                sourceLufs={analysis?.lufs ?? null}
                sourcePeak={analysis?.truePeakDb ?? null}
                report={render?.report ?? null}
                matchOffsetDb={matchOffsetDb !== null && Math.abs(matchOffsetDb) >= 0.1 ? matchOffsetDb : null}
              />
            </aside>
          </div>
        </>
      )}
    </div>
  );
}

function EmptyState({ dragOver, onOpen }: { dragOver: boolean; onOpen: () => void }) {
  return (
    <div className="grid flex-1 place-items-center p-8">
      <button
        onClick={onOpen}
        className={`group flex w-full max-w-2xl flex-col items-center gap-5 rounded border border-dashed px-10 py-16 text-center transition-colors ${
          dragOver ? 'border-mint bg-mint-glow' : 'border-ink-400 hover:border-ink-300 hover:bg-ink-800'
        }`}
      >
        <svg width="120" height="36" viewBox="0 0 120 36" className={dragOver ? 'text-mint' : 'text-ink-300 group-hover:text-label'}>
          {Array.from({ length: 40 }, (_, i) => {
            const h = 6 + Math.abs(Math.sin(i * 0.7) * Math.cos(i * 0.23)) * 28;
            return <rect key={i} x={i * 3} y={18 - h / 2} width="1.6" height={h} rx="0.8" fill="currentColor" />;
          })}
        </svg>
        <div>
          <div className="text-xl font-medium tracking-tight">Drop a track to start</div>
          <div className="mt-2 text-sm text-label">or click to choose a file · WAV, FLAC, MP3, OGG, M4A</div>
        </div>
        <div className="grid grid-cols-3 gap-6 pt-2 text-left text-xs text-label">
          <div>
            <div className="mb-1 text-text">Change the BPM</div>
            Detects tempo and beats, then retimes with pitch held, or tape-style.
          </div>
          <div>
            <div className="mb-1 text-text">Shape the sound</div>
            EQ, punch, saturation, air, glue, tape, delay, reverb, width.
          </div>
          <div>
            <div className="mb-1 text-text">Master it</div>
            LUFS loudness with a true-peak limiter. Level-matched A/B.
          </div>
        </div>
        <div className="text-2xs text-dim">Everything runs locally in your browser. Nothing is uploaded.</div>
      </button>
    </div>
  );
}
