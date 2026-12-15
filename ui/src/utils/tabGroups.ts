import type { Tab, TabGroup } from '../types/browser';

export const GROUP_COLORS = [
  { id: 'violet', label: 'Фиолетовый', hex: '#a855f7' },
  { id: 'cyan', label: 'Голубой', hex: '#06b6d4' },
  { id: 'emerald', label: 'Изумрудный', hex: '#10b981' },
  { id: 'amber', label: 'Янтарный', hex: '#f59e0b' },
  { id: 'rose', label: 'Коралловый', hex: '#f43f5e' },
  { id: 'blue', label: 'Синий', hex: '#3b82f6' },
];

export type TabStripEntry =
  | { kind: 'group-header'; group: TabGroup; count: number }
  | { kind: 'tab'; tab: Tab; index: number; group?: TabGroup };

export function createGroupRecord(
  title: string,
  color: string,
  workspaceId: string
): TabGroup {
  return {
    id: `grp-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    title: title.trim() || 'Группа',
    color: color || GROUP_COLORS[0].hex,
    workspace_id: workspaceId,
    collapsed: false,
  };
}

export function toggleGroupCollapsed(
  groups: TabGroup[],
  groupId: string
): TabGroup[] {
  return groups.map(g => (g.id === groupId ? { ...g, collapsed: !g.collapsed } : g));
}

export function assignTabGroup(
  tabs: Tab[],
  tabId: string,
  groupId: string | undefined
): Tab[] {
  return tabs.map(t => (t.id === tabId ? { ...t, groupId } : t));
}

/**
 * Remove orphan groups that no longer own any tab.
 */
export function pruneEmptyGroups(groups: TabGroup[], tabs: Tab[]): TabGroup[] {
  const used = new Set(tabs.map(t => t.groupId).filter((g): g is string => Boolean(g)));
  return groups.filter(g => used.has(g.id));
}

/**
 * Build a flat display sequence for horizontal/vertical tab strips with collapsible group headers.
 * An active tab inside a collapsed group stays visible so focus never vanishes silently.
 */
export function buildTabStripEntries(
  tabs: Tab[],
  groups: TabGroup[],
  activeTabId: string | null
): TabStripEntry[] {
  const groupMap = new Map(groups.map(g => [g.id, g]));
  const counts = new Map<string, number>();
  for (const tab of tabs) {
    if (tab.groupId && groupMap.has(tab.groupId)) {
      counts.set(tab.groupId, (counts.get(tab.groupId) || 0) + 1);
    }
  }

  const emittedHeaders = new Set<string>();
  const entries: TabStripEntry[] = [];

  tabs.forEach((tab, index) => {
    const group = tab.groupId ? groupMap.get(tab.groupId) : undefined;
    if (group) {
      if (!emittedHeaders.has(group.id)) {
        emittedHeaders.add(group.id);
        entries.push({
          kind: 'group-header',
          group,
          count: counts.get(group.id) || 1,
        });
      }
      if (group.collapsed && tab.id !== activeTabId) {
        return;
      }
      entries.push({ kind: 'tab', tab, index, group });
      return;
    }
    entries.push({ kind: 'tab', tab, index });
  });

  return entries;
}
