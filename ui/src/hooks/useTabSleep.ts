import { useCallback, useEffect, useRef, type Dispatch, type SetStateAction } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { AdvancedConfig, Tab } from '../types/browser';
import { sleepCandidates } from '../utils/tabPolicy';

export function useTabSleep(tabs: Tab[], setTabs: Dispatch<SetStateAction<Tab[]>>, visible: Tab[], settings?: AdvancedConfig) {
  const current = useRef({ tabs, visible, settings });
  current.current = { tabs, visible, settings };
  const offsets = useRef(new Map<string, { url: string; point: number[] }>());
  const pending = useRef(new Set<string>());
  const sleep = useCallback(async (id: string) => {
    const candidate = () => current.current.tabs.find(t => t.id === id &&
      !current.current.visible.some(v => v.id === id) && !t.loading && !t.incognito &&
      !t.pinned && !t.sleeping && /^https?:/.test(t.url));
    const before = candidate();
    if (!before || pending.current.has(id)) return;
    pending.current.add(id);
    try {
      const point = await invoke<number[] | null>('prepare_tab_sleep', { tabId: id });
      if (!point || candidate() !== before) return;
      offsets.current.set(id, { url: before.url, point });
      setTabs(prev => prev.map(t => t.id === id ? { ...t, sleeping: true } : t));
      await invoke('close_tab_webview', { tabId: id });
    } catch {
      offsets.current.delete(id);
      setTabs(prev => prev.map(t => t.id === id && t.sleeping ? { ...t, sleeping: false } : t));
    } finally {
      pending.current.delete(id);
    }
  }, [setTabs]);
  useEffect(() => {
    for (const id of offsets.current.keys()) {
      if (!tabs.some(t => t.id === id)) offsets.current.delete(id);
    }
  }, [tabs]);
  const restorePosition = useCallback((tabId: string, url: string) => {
    const saved = offsets.current.get(tabId);
    offsets.current.delete(tabId);
    if (saved?.url === url) {
      void invoke('restore_scroll', { tabId, point: saved.point }).catch(() => {});
    }
  }, []);
  useEffect(() => {
    let running = false;
    let stopped = false;
    const tick = async () => {
      const s = current.current;
      if (running || !s.settings || s.settings.tab_sleeping_enabled === false ||
          !s.tabs.some(t => !t.sleeping && !t.incognito && !t.pinned && /^https?:/.test(t.url) && !s.visible.includes(t))) return;
      running = true;
      try {
        const low = await invoke<boolean>('memory_pressure').catch(() => false);
        const candidates = sleepCandidates(s.tabs, new Set(s.visible.map(t => t.id)), s.settings, low, Date.now());
        for (const t of candidates) {
          if (stopped || current.current.settings?.tab_sleeping_enabled === false) break;
          if (t === current.current.tabs.find(tab => tab.id === t.id)) await sleep(t.id);
        }
      } finally { running = false; }
    };
    const timer = window.setInterval(tick, 30000);
    return () => { stopped = true; window.clearInterval(timer); };
  }, [sleep]);
  return { sleep, restorePosition };
}
