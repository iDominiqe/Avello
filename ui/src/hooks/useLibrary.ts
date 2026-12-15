import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

type Flush = () => Promise<void>;
const writers = new Set<Flush>();
let switching = false;
let activeProfile = 'default';

export function speedDialKey() {
  return activeProfile === 'default' ? 'browser_speed_dial_v1' : 'browser_speed_dial_v1:' + activeProfile;
}

export function useWriter(write: Flush) {
  const latest = useRef(write);
  latest.current = write;
  useEffect(() => {
    const flush = () => latest.current();
    writers.add(flush);
    return () => { writers.delete(flush); };
  }, []);
}

export async function flushWrites() {
  await Promise.all([...writers].map(write => write()));
}

export async function switchProfile(id: string) {
  if (switching || id === activeProfile) return;
  switching = true;
  try {
    await flushWrites();
    await invoke('set_active_profile', { id });
    window.location.reload();
  } catch (error) {
    switching = false;
    window.alert('Не удалось сменить профиль. ' + String(error));
  }
}

export function useCloseGuard() {
  useEffect(() => {
    const listener = getCurrentWindow().onCloseRequested(async event => {
      try {
        await flushWrites();
      } catch (error) {
        if (!window.confirm('Ошибка сохранения. Закрыть Avello без сохранения последних изменений? ' + String(error))) {
          event.preventDefault();
        }
      }
    });
    return () => { void listener.then(stop => stop()); };
  }, []);
}

export function useLibrary<T extends { id: string }>(
  profileId: string | undefined, kind: 'history' | 'bookmarks', defaults: T[], ephemeral = false
) {
  const [items, setItems] = useState<T[]>([]);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState('');
  const initial = useRef(defaults);
  const committed = useRef<T[]>([]);
  const pending = useRef(Promise.resolve());
  useEffect(() => {
    if (!profileId) return;
    let live = true;
    activeProfile = profileId;
    const load = async () => {
      const key = 'browser_' + kind + '_v1';
      const stored = await invoke<T[] | null>('read_library', { profileId, kind });
      if (!live) return;
      let rows = stored;
      if (rows === null) {
        const legacy = profileId === 'default' && !ephemeral ? localStorage.getItem(key) : null;
        rows = legacy ? JSON.parse(legacy) : initial.current;
        if (!Array.isArray(rows)) throw Error('Некорректные данные ' + kind);
        await invoke('write_library', { profileId, kind, ids: rows.map(r => r.id), changed: rows });
        if (legacy && live) localStorage.removeItem(key);
      }
      if (!live) return;
      committed.current = rows;
      setItems(rows);
      setReady(true);
    };
    load().catch(e => { if (live) setError(String(e)); });
    return () => { live = false; };
  }, [profileId, kind, ephemeral]);

  const flush = useCallback(() => {
    if (!profileId || !ready || ephemeral) return Promise.resolve();
    const task = pending.current.catch(() => {}).then(async () => {
      if (committed.current === items) return;
      const old = new Map(committed.current.map(item => [item.id, item]));
      const changed = items.filter(item => old.get(item.id) !== item);
      await invoke('write_library', { profileId, kind, ids: items.map(item => item.id), changed });
      committed.current = items;
    });
    pending.current = task;
    return task;
  }, [items, ready, ephemeral, kind, profileId]);
  useWriter(flush);
  useEffect(() => {
    if (!ready || ephemeral) return;
    const timer = window.setTimeout(() => flush().catch(e => setError(String(e))), 180);
    return () => window.clearTimeout(timer);
  }, [flush, ready, ephemeral]);
  return { items, setItems, ready, error };
}
