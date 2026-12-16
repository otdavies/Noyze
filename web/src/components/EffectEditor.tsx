import type React from 'react';
import { type EffectDef, type EffectParams, type ParamDef, type ParamValue, defaultParams, type EffectId } from '../dsp/effectRegistry';
import { Icon, ParamSlider, Power, Segmented, Toggle } from './Controls';

interface EffectEditorProps {
  def: EffectDef;
  /** Current params, or the stashed/default ones shown dimmed while off. */
  params: EffectParams;
  on: boolean;
  onToggle: (on: boolean) => void;
  /** Editing a param of an off effect turns it on. */
  onChange: (key: string, value: ParamValue) => void;
  onReset: (params: EffectParams) => void;
  /** Parameters disabled by another parameter (e.g. target while keeping source loudness). */
  isDisabled?: (p: ParamDef, params: EffectParams) => boolean;
  /** Extra content under the header (reference loader, loop range). */
  children?: React.ReactNode;
}

export function ParamControl({ p, value, onChange, disabled }: { p: ParamDef; value: ParamValue; onChange: (v: ParamValue) => void; disabled?: boolean }) {
  switch (p.kind) {
    case 'slider':
      return <ParamSlider param={p} value={value as number} onChange={onChange} disabled={disabled} />;
    case 'choice':
      return (
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">{p.label}</span>
          <div>
            <Segmented options={p.options} value={value as string | number} onChange={onChange} disabled={disabled} />
          </div>
        </div>
      );
    case 'switch':
      return (
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">{p.label}</span>
          <div>
            <Toggle on={value as boolean} onChange={onChange} disabled={disabled}>
              {value ? 'On' : 'Off'}
            </Toggle>
          </div>
        </div>
      );
    case 'seed':
      return (
        <div className="grid grid-cols-[92px_1fr] items-center gap-3">
          <span className="text-xs text-label">{p.label}</span>
          <div className="flex items-center gap-2">
            <button className="btn" onClick={() => onChange(Math.floor(Math.random() * 1_000_000))} disabled={disabled}>
              <Icon.Dice /> New pattern
            </button>
            <span className="num text-2xs text-dim">#{String(value).padStart(6, '0')}</span>
          </div>
        </div>
      );
  }
}

export function EffectEditor({ def, params, on, onToggle, onChange, onReset, isDisabled, children }: EffectEditorProps) {
  return (
    <section className="flex flex-col gap-5">
      <header className="flex items-start gap-3">
        <div className="pt-1">
          <Power on={on} onChange={onToggle} label={def.label} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-3">
            <h2 className="text-lg font-medium tracking-tight">{def.label}</h2>
            <span className="eyebrow">{def.section}</span>
          </div>
          <p className="mt-1 max-w-xl text-xs leading-relaxed text-label">{def.blurb}</p>
        </div>
        <button className="btn" onClick={() => onReset(defaultParams(def.id as EffectId))} title="Reset parameters to defaults">
          <Icon.Reset /> Reset
        </button>
      </header>
      {children}
      <div className={`flex flex-col gap-2.5 transition-opacity ${on ? '' : 'opacity-60'}`}>
        {def.params.map((p) => (
          <ParamControl key={p.key} p={p} value={params[p.key]} onChange={(v) => onChange(p.key, v)} disabled={isDisabled?.(p, params)} />
        ))}
      </div>
    </section>
  );
}
