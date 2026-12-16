/**
 * Presets: factory presets (Init + the centre of each vibe) and user presets in
 * localStorage. Stored configs are re-validated through the registry on load.
 */
import { type ChainConfig, initConfig, normalizeConfig } from './effectRegistry';
import { VIBES, vibeCentre } from './vibes';

export interface Preset {
  name: string;
  config: ChainConfig;
  factory: boolean;
}

const STORAGE_KEY = 'noyze-presets-v2';

export function factoryPresets(): Preset[] {
  return [
    { name: 'Init', config: initConfig(), factory: true },
    ...VIBES.map((v) => ({ name: v.name, config: vibeCentre(v), factory: true })),
  ];
}

export function loadUserPresets(): Preset[] {
  try {
    const raw = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]') as { name: string; config: unknown }[];
    return raw
      .filter((p) => typeof p?.name === 'string')
      .map((p) => ({ name: p.name, config: normalizeConfig(p.config), factory: false }));
  } catch {
    return [];
  }
}

function persist(presets: Preset[]) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(presets.map(({ name, config }) => ({ name, config }))));
}

export function saveUserPreset(name: string, config: ChainConfig): Preset[] {
  const list = loadUserPresets().filter((p) => p.name !== name);
  list.push({ name, config, factory: false });
  persist(list);
  return list;
}

export function deleteUserPreset(name: string): Preset[] {
  const list = loadUserPresets().filter((p) => p.name !== name);
  persist(list);
  return list;
}
