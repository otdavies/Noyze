import { type ChainConfig, EFFECTS, type EffectId, SECTIONS } from '../dsp/effectRegistry';
import { Power } from './Controls';

interface RackProps {
  config: ChainConfig;
  selected: EffectId;
  bpm: number;
  /** Stage the renderer is on, for the activity marker. */
  activeStage: string | null;
  onSelect: (id: EffectId) => void;
  onToggle: (id: EffectId, on: boolean) => void;
}

/** The signal chain, top to bottom in processing order, straight from the registry. */
export function Rack({ config, selected, bpm, activeStage, onSelect, onToggle }: RackProps) {
  return (
    <nav className="flex flex-col gap-4" aria-label="Signal chain">
      {SECTIONS.map((section) => (
        <div key={section.id}>
          <div className="eyebrow mb-1.5 px-2">{section.label}</div>
          <ul className="flex flex-col">
            {EFFECTS.filter((e) => e.section === section.id).map((e) => {
              const params = config[e.id];
              const on = params !== null;
              const isSel = selected === e.id || (e.editor === 'tempo' && EFFECTS.find((x) => x.id === selected)?.editor === 'tempo');
              const busy = activeStage === e.id || (activeStage === 'tempo' && e.id === 'pitch');
              return (
                <li key={e.id}>
                  <div
                    role="button"
                    tabIndex={0}
                    onClick={() => onSelect(e.id)}
                    onKeyDown={(ev) => (ev.key === 'Enter' || ev.key === ' ') && (ev.preventDefault(), onSelect(e.id))}
                    className={`group relative flex h-9 cursor-pointer items-center gap-2 rounded px-1.5 transition-colors ${
                      isSel && selected === e.id ? 'bg-ink-500' : isSel ? 'bg-ink-600' : 'hover:bg-ink-600'
                    }`}
                  >
                    {selected === e.id && <span className="absolute left-0 top-2 h-5 w-0.5 rounded-full bg-mint" />}
                    <Power on={on} onChange={(v) => onToggle(e.id, v)} label={e.label} />
                    <span className={`text-[13px] ${on ? 'text-text' : 'text-label'}`}>{e.label}</span>
                    <span className={`num ml-auto truncate pl-2 text-2xs ${on ? 'text-label' : 'text-ink-300'}`}>
                      {busy ? <span className="text-amber">●</span> : params ? e.summary(params, { bpm }) : 'off'}
                    </span>
                  </div>
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </nav>
  );
}
