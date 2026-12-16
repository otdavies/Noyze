import { useCallback, useState } from 'react';

interface HistoryState<T> {
  past: T[];
  present: T;
  future: T[];
  lastKey: string | null;
  lastAt: number;
}

const LIMIT = 100;
/** Edits with the same key within this window merge into one undo step (a slider drag). */
const MERGE_MS = 1200;

export function useHistory<T>(initial: T) {
  const [s, setS] = useState<HistoryState<T>>({ past: [], present: initial, future: [], lastKey: null, lastAt: 0 });

  const set = useCallback((update: (current: T) => T, key?: string) => {
    setS((st) => {
      const next = update(st.present);
      if (next === st.present) return st;
      const now = Date.now();
      const merge = key !== undefined && key === st.lastKey && now - st.lastAt < MERGE_MS;
      return {
        past: merge ? st.past : [...st.past, st.present].slice(-LIMIT),
        present: next,
        future: [],
        lastKey: key ?? null,
        lastAt: now,
      };
    });
  }, []);

  const undo = useCallback(() => {
    setS((st) =>
      st.past.length
        ? { past: st.past.slice(0, -1), present: st.past[st.past.length - 1], future: [st.present, ...st.future], lastKey: null, lastAt: 0 }
        : st,
    );
  }, []);

  const redo = useCallback(() => {
    setS((st) =>
      st.future.length ? { past: [...st.past, st.present], present: st.future[0], future: st.future.slice(1), lastKey: null, lastAt: 0 } : st,
    );
  }, []);

  return { value: s.present, set, undo, redo, canUndo: s.past.length > 0, canRedo: s.future.length > 0 };
}
