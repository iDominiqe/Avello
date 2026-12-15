import { useCallback, useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { Tab, TabGroup, SplitPaneLayout, Workspace } from '../types/browser';
import { buildSession } from '../utils/session';
import { useWriter } from './useLibrary';

export function useSessionSave(
  ready: boolean,
  profileId: string | undefined,
  tabs: Tab[],
  activeTabId: string | null,
  workspaces: Workspace[],
  activeWorkspaceId: string,
  splitLayout: SplitPaneLayout | null,
  tabGroups: TabGroup[] = []
) {
  const last = useRef('');
  const pending = useRef(Promise.resolve());
  const save = useCallback(() => {
    if (!ready || !profileId) return Promise.resolve();
    const session = buildSession(
      tabs,
      activeTabId,
      workspaces,
      activeWorkspaceId,
      splitLayout,
      tabGroups
    );
    const key = JSON.stringify(session);
    const task = pending.current.catch(() => {}).then(async () => {
      if (key === last.current) return;
      await invoke('save_session', { profileId, session });
      last.current = key;
    });
    pending.current = task;
    return task;
  }, [ready, profileId, tabs, activeTabId, workspaces, activeWorkspaceId, splitLayout, tabGroups]);
  useWriter(save);
  useEffect(() => {
    if (!ready) return;
    const timer = window.setTimeout(() => save().catch(e => console.warn('save_session', e)), 500);
    return () => window.clearTimeout(timer);
  }, [save, ready]);
}
