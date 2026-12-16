import { useState } from 'react';
import type { ChainConfig } from '../dsp/effectRegistry';
import { type Preset, factoryPresets } from '../dsp/presets';
import { VIBES, type Vibe } from '../dsp/vibes';
import { Icon, Menu, MenuItem } from './Controls';

const FACTORY = factoryPresets();

interface PresetMenuProps {
  userPresets: Preset[];
  onLoad: (config: ChainConfig, name: string) => void;
  onSave: (name: string) => void;
  onDelete: (name: string) => void;
  current: string | null;
}

export function PresetMenu({ userPresets, onLoad, onSave, onDelete, current }: PresetMenuProps) {
  const [name, setName] = useState('');
  return (
    <Menu label={<span className="max-w-[140px] truncate">{current ?? 'Presets'}</span>}>
      {(close) => (
        <div className="w-64">
          <div className="eyebrow px-2.5 pb-1 pt-1.5">Factory</div>
          {FACTORY.map((p) => (
            <MenuItem key={p.name} active={current === p.name} onClick={() => (onLoad(p.config, p.name), close())}>
              {p.name}
            </MenuItem>
          ))}
          <div className="eyebrow mt-1 border-t border-ink-400/60 px-2.5 pb-1 pt-2">Yours</div>
          {userPresets.length === 0 && <div className="px-2.5 py-1 text-2xs text-dim">Nothing saved yet</div>}
          {userPresets.map((p) => (
            <div key={p.name} className="group flex items-center">
              <div className="flex-1">
                <MenuItem active={current === p.name} onClick={() => (onLoad(p.config, p.name), close())}>
                  {p.name}
                </MenuItem>
              </div>
              <button className="mr-1 hidden h-6 w-6 place-items-center rounded text-dim hover:bg-ink-500 hover:text-hot group-hover:grid" onClick={() => onDelete(p.name)} aria-label={`Delete ${p.name}`}>
                <Icon.Close />
              </button>
            </div>
          ))}
          <form
            className="mt-1 flex gap-1 border-t border-ink-400/60 p-1.5 pt-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (!name.trim()) return;
              onSave(name.trim());
              setName('');
              close();
            }}
          >
            <input
              className="h-7 min-w-0 flex-1 rounded border border-ink-400 bg-ink-900 px-2 text-xs outline-none focus:border-mint-dim"
              placeholder="Save current as…"
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => e.stopPropagation()}
            />
            <button className="btn" type="submit" disabled={!name.trim()}>
              Save
            </button>
          </form>
        </div>
      )}
    </Menu>
  );
}

interface VibeMenuProps {
  onRoll: (vibe: Vibe) => void;
  onBlend: () => void;
}

export function VibeMenu({ onRoll, onBlend }: VibeMenuProps) {
  return (
    <Menu label={<><Icon.Dice /> Vibes</>}>
      {(close) => (
        <div className="w-72">
          <div className="px-2.5 pb-1.5 pt-1.5 text-2xs leading-snug text-dim">Each click rolls a fresh variation. Undo with Ctrl+Z.</div>
          {VIBES.map((v) => (
            <MenuItem key={v.id} onClick={() => (onRoll(v), close())} hint={v.tagline}>
              {v.name}
            </MenuItem>
          ))}
          <div className="mt-1 border-t border-ink-400/60 pt-1">
            <MenuItem onClick={() => (onBlend(), close())} hint="two vibes, layered">
              Surprise me
            </MenuItem>
          </div>
        </div>
      )}
    </Menu>
  );
}
