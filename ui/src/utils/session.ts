import type { SessionData, Tab, SplitPaneLayout, Workspace } from '../types/browser';

export function buildSession(tabs: Tab[], activeTabId: string | null, workspaces: Workspace[], activeWorkspaceId: string, splitLayout: SplitPaneLayout | null) {
  const persistedTabs = tabs
    .filter(t => !t.incognito)
    .map((t, idx) => ({
      id: t.id,
      url: t.url,
      title: t.title,
      pinned: t.pinned,
      muted: t.muted,
      workspace_id: t.workspaceId || activeWorkspaceId,
      index: idx,
    }));

  const activePersistedId = persistedTabs.some(t => t.id === activeTabId)
    ? activeTabId
    : persistedTabs[0]?.id || null;

  const persistedSplit =
    splitLayout?.enabled &&
    activePersistedId && splitLayout.paneIds.includes(activePersistedId) &&
    persistedTabs.some(t => t.id === splitLayout.paneIds[0]) &&
    persistedTabs.some(t => t.id === splitLayout.paneIds[1])
      ? {
          enabled: true,
          orientation: splitLayout.orientation,
          pane_ids: splitLayout.paneIds,
          ratio: splitLayout.ratio,
        }
      : null;

  const session: SessionData = {
    version: 1,
    active_tab_id: activePersistedId,
    active_workspace_id: activeWorkspaceId,
    workspaces,
    tabs: persistedTabs,
    split: persistedSplit,
    saved_at: 0,
  };
  return session;
}
