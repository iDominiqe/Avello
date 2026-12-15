import type { Tab, AdvancedConfig, HistoryEntry } from '../types/browser';

export function recordVisit(history: HistoryEntry[], entry: HistoryEntry) {
  const rest = history[0]?.url === entry.url ? history.slice(1) : history;
  return [entry, ...rest];
}

export function sleepLimits(config: Partial<AdvancedConfig>, pressure: boolean) {
  const mode = config.performance_mode ?? 'optimal';
  const minutes = config.tab_sleep_timeout_mins ?? 10;
  const max = config.max_active_webviews ?? 8;
  const eco = mode === 'eco';
  return {
    minutes: pressure ? 1 : eco ? Math.min(3, minutes) : minutes,
    max: pressure ? Math.min(3, max) : eco ? Math.min(4, max) : max,
  };
}

export function sleepCandidates(tabs: Tab[], visible: Set<string>, config: Partial<AdvancedConfig>, pressure: boolean, now: number) {
  if (config.tab_sleeping_enabled === false) return [];
  const { minutes, max } = sleepLimits(config, pressure);
  const loaded = tabs.filter(t => !t.sleeping && /^https?:/.test(t.url));
  const sorted = loaded.filter(t => !t.pinned && !t.loading && !t.incognito && !visible.has(t.id))
    .sort((a,b) => (a.lastAccessedAt ?? now) - (b.lastAccessedAt ?? now));
  return sorted.filter((t,i) => loaded.length - i > max || now - (t.lastAccessedAt ?? now) >= minutes * 60000);
}
