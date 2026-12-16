import React, { useEffect, useRef, useState } from 'react';
import { type SliderParam, formatParam, fromUnit, toUnit } from '../dsp/effectRegistry';

/* ------------------------------------------------------------------ */
/* ParamSlider: drag anywhere (Shift = fine), click to jump, double-   */
/* click to reset, arrows to nudge, click the value to type one.       */
/* ------------------------------------------------------------------ */

interface ParamSliderProps {
  param: SliderParam;
  value: number;
  onChange: (v: number) => void;
  disabled?: boolean;
  /** Overrides the registry formatter (e.g. BPM shown for a speed ratio). */
  display?: (v: number) => string;
}

function parseTyped(p: SliderParam, text: string): number | null {
  const t = text.trim().toLowerCase();
  if (t === 'off') return p.offAt === 'max' ? p.max : p.offAt === 'min' ? p.min : null;
  const m = t.match(/-?\d+(\.\d+)?/);
  if (!m) return null;
  let v = parseFloat(m[0]);
  if (p.format === 'percent' || p.format === 'x') v /= 100;
  if (p.format === 'hz' && /k/.test(t)) v *= 1000;
  if (p.format === 'bar') v -= 1;
  return Math.min(p.max, Math.max(p.min, v));
}

export function ParamSlider({ param, value, onChange, disabled, display }: ParamSliderProps) {
  const track = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; unit: number; moved: boolean } | null>(null);
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState('');
  const unit = Math.min(1, Math.max(0, toUnit(param, value)));
  const zero = param.bipolar ? Math.min(1, Math.max(0, toUnit(param, 0))) : 0;
  const shown = display ? display(value) : formatParam(param, value);

  const unitAt = (clientX: number) => {
    const r = track.current!.getBoundingClientRect();
    return (clientX - r.left) / r.width;
  };

  const onPointerDown = (e: React.PointerEvent) => {
    if (disabled) return;
    (e.target as Element).setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, unit, moved: false };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.x;
    if (!d.moved && Math.abs(dx) < 3) return;
    d.moved = true;
    const width = track.current!.getBoundingClientRect().width;
    onChange(fromUnit(param, d.unit + (dx / width) * (e.shiftKey ? 0.1 : 1)));
  };
  const onPointerUp = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (d && !d.moved) onChange(fromUnit(param, unitAt(e.clientX)));
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (disabled) return;
    const stepU = e.shiftKey ? 0.002 : 0.02;
    const keys: Record<string, number> = { ArrowRight: stepU, ArrowUp: stepU, ArrowLeft: -stepU, ArrowDown: -stepU };
    if (e.key in keys) {
      e.preventDefault();
      e.stopPropagation();
      onChange(fromUnit(param, unit + keys[e.key]));
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      e.stopPropagation();
      onChange(e.key === 'Home' ? param.min : param.max);
    }
  };

  const commit = () => {
    const v = parseTyped(param, text);
    if (v !== null) onChange(v);
    setEditing(false);
  };

  const lo = Math.min(zero, unit);
  const hi = Math.max(zero, unit);

  return (
    <div className={`group grid grid-cols-[92px_1fr_76px] items-center gap-3 ${disabled ? 'opacity-40' : ''}`}>
      <span className="truncate text-xs text-label">{param.label}</span>
      <div
        ref={track}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={param.label}
        aria-valuemin={param.min}
        aria-valuemax={param.max}
        aria-valuenow={value}
        aria-valuetext={shown}
        className="relative h-6 cursor-ew-resize touch-none select-none"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onDoubleClick={() => !disabled && onChange(param.default)}
        onKeyDown={onKeyDown}
        title="Drag · Shift for fine · double-click to reset"
      >
        <div className="absolute inset-x-0 top-1/2 h-[3px] -translate-y-1/2 rounded-full bg-ink-400" />
        <div
          className="absolute top-1/2 h-[3px] -translate-y-1/2 rounded-full bg-mint/80"
          style={{ left: `${lo * 100}%`, width: `${(hi - lo) * 100}%` }}
        />
        {param.bipolar && <div className="absolute top-1/2 h-2 w-px -translate-y-1/2 bg-ink-300" style={{ left: `${zero * 100}%` }} />}
        <div
          className="absolute top-1/2 h-3.5 w-[5px] -translate-x-1/2 -translate-y-1/2 rounded-[2px] bg-text shadow-[0_0_0_2px_#181B1E] transition-transform group-hover:scale-y-110"
          style={{ left: `${unit * 100}%` }}
        />
      </div>
      {editing ? (
        <input
          autoFocus
          className="num h-6 w-full rounded border border-mint-dim bg-ink-900 px-1.5 text-right text-xs text-text outline-none"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter') commit();
            if (e.key === 'Escape') setEditing(false);
          }}
        />
      ) : (
        <button
          className="num h-6 truncate rounded px-1 text-right text-xs text-text hover:bg-ink-600"
          disabled={disabled}
          onClick={() => {
            setText(shown);
            setEditing(true);
          }}
          title="Click to type a value"
        >
          {shown}
        </button>
      )}
    </div>
  );
}

/* ------------------------------------------------------------------ */

interface SegmentedProps<T extends string | number> {
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
  disabled?: boolean;
  size?: 'sm' | 'md';
}

export function Segmented<T extends string | number>({ options, value, onChange, disabled, size = 'sm' }: SegmentedProps<T>) {
  return (
    <div className={`inline-flex rounded border border-ink-400 bg-ink-800 p-0.5 ${disabled ? 'opacity-40' : ''}`}>
      {options.map((o) => (
        <button
          key={String(o.value)}
          disabled={disabled}
          onClick={() => onChange(o.value)}
          className={`rounded-[3px] px-2.5 ${size === 'md' ? 'h-7 text-xs' : 'h-6 text-2xs'} font-medium transition-colors ${
            o.value === value ? 'bg-ink-500 text-text shadow-[inset_0_-1px_0_#61DFBC]' : 'text-label hover:text-text'
          }`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Power({ on, onChange, label }: { on: boolean; onChange: (on: boolean) => void; label: string }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={`${label} ${on ? 'on' : 'off'}`}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!on);
      }}
      className="group/power grid h-5 w-5 shrink-0 place-items-center rounded-full"
    >
      <span
        className={`h-2.5 w-2.5 rounded-full border transition-all ${
          on ? 'border-mint bg-mint shadow-[0_0_8px_#61DFBC88]' : 'border-ink-300 bg-transparent group-hover/power:border-label'
        }`}
      />
    </button>
  );
}

export function Toggle({ on, onChange, children, title, disabled }: { on: boolean; onChange: (on: boolean) => void; children: React.ReactNode; title?: string; disabled?: boolean }) {
  return (
    <button className={`btn ${on ? 'btn-on' : ''}`} onClick={() => onChange(!on)} title={title} disabled={disabled} aria-pressed={on}>
      {children}
    </button>
  );
}

/** Closes on outside click or Escape. */
export function Menu({ label, children, align = 'right', disabled }: { label: React.ReactNode; children: (close: () => void) => React.ReactNode; align?: 'left' | 'right'; disabled?: boolean }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    window.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);
  return (
    <div ref={ref} className="relative">
      <button className={`btn ${open ? 'border-ink-300 text-text' : ''}`} onClick={() => setOpen(!open)} disabled={disabled} aria-expanded={open}>
        {label}
        <Icon.Caret />
      </button>
      {open && (
        <div className={`absolute top-8 z-30 min-w-[220px] rounded border border-ink-400 bg-ink-700 p-1 shadow-2xl shadow-black/60 ${align === 'right' ? 'right-0' : 'left-0'}`}>
          {children(() => setOpen(false))}
        </div>
      )}
    </div>
  );
}

export function MenuItem({ onClick, children, hint, active }: { onClick: () => void; children: React.ReactNode; hint?: string; active?: boolean }) {
  return (
    <button
      onClick={onClick}
      className={`flex w-full items-center justify-between gap-4 rounded-[3px] px-2.5 py-1.5 text-left text-xs hover:bg-ink-500 ${active ? 'text-mint' : 'text-text'}`}
    >
      <span className="truncate">{children}</span>
      {hint && <span className="shrink-0 text-2xs text-dim">{hint}</span>}
    </button>
  );
}

/* ------------------------------------------------------------------ */

const svg = (path: React.ReactNode, size = 14) => (props: React.SVGProps<SVGSVGElement>) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" {...props}>
    {path}
  </svg>
);

export const Icon = {
  Play: svg(<path d="M4.5 2.8v10.4L13 8z" fill="currentColor" stroke="none" />, 16),
  Pause: svg(<><rect x="3.5" y="2.5" width="3" height="11" rx="0.6" fill="currentColor" stroke="none" /><rect x="9.5" y="2.5" width="3" height="11" rx="0.6" fill="currentColor" stroke="none" /></>, 16),
  Restart: svg(<><path d="M3 3v10" /><path d="M13 3L6 8l7 5z" fill="currentColor" stroke="none" /></>),
  Loop: svg(<><path d="M3 7a4 4 0 0 1 4-4h5" /><path d="M10 1l2 2-2 2" /><path d="M13 9a4 4 0 0 1-4 4H4" /><path d="M6 15l-2-2 2-2" /></>),
  Mono: svg(<><circle cx="8" cy="8" r="5" /><path d="M8 3v10" /></>),
  Caret: svg(<path d="M4 6l4 4 4-4" />, 12),
  Undo: svg(<><path d="M5 3L2 6l3 3" /><path d="M2 6h7a4 4 0 0 1 0 8H6" /></>),
  Redo: svg(<><path d="M11 3l3 3-3 3" /><path d="M14 6H7a4 4 0 0 0 0 8h3" /></>),
  Dice: svg(<><rect x="2.5" y="2.5" width="11" height="11" rx="2" /><circle cx="5.7" cy="5.7" r="0.9" fill="currentColor" /><circle cx="10.3" cy="10.3" r="0.9" fill="currentColor" /><circle cx="8" cy="8" r="0.9" fill="currentColor" /></>),
  Folder: svg(<path d="M2 4.5V12a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1H8L6.5 3.5H3a1 1 0 0 0-1 1z" />),
  Download: svg(<><path d="M8 2v8" /><path d="M4.5 7L8 10.5 11.5 7" /><path d="M3 13.5h10" /></>),
  Reset: svg(<><path d="M2.5 8a5.5 5.5 0 1 0 1.6-3.9" /><path d="M2.5 2.5v3h3" /></>),
  Close: svg(<><path d="M4 4l8 8" /><path d="M12 4l-8 8" /></>, 12),
  Tap: svg(<><circle cx="8" cy="8" r="2" fill="currentColor" stroke="none" /><circle cx="8" cy="8" r="5.5" /></>),
};
