import { useEffect, useMemo, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { Tab } from '../types/browser';
import { previewPosition, previewSite, ThumbnailCache } from '../utils/tabPreview';

async function thumbnail(tabId: string) {
  const bytes = await invoke<ArrayBuffer>('capture_tab_thumbnail', { tabId });
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
  try {
    const canvas = document.createElement('canvas');
    canvas.width = 432;
    canvas.height = 240;
    const scale = Math.max(canvas.width / bitmap.width, canvas.height / bitmap.height);
    const w = bitmap.width * scale;
    canvas.getContext('2d')!.drawImage(bitmap, (canvas.width - w) / 2, 0, w, bitmap.height * scale);
    return canvas.toDataURL('image/jpeg', 0.77);
  } finally {
    bitmap.close();
  }
}

export function useTabPreviews(tabs: Tab[], active: Tab | null, profile: string | undefined, blocked: boolean) {
  const cache = useMemo(() => new ThumbnailCache(), []);
  useEffect(() => () => cache.prune([]), [cache, profile]);
  const current = useRef(tabs);
  current.current = tabs;
  const id = active?.id;
  const url = active?.url;
  const eligible = !!active && !blocked && !active.loading && !active.sleeping && !!previewSite(active);
  useEffect(() => cache.prune(tabs), [cache, tabs]);

  // Only sample a settled foreground page, never wake or navigate background tabs.
  useEffect(() => {
    if (!eligible || !id) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      const image = await thumbnail(id).catch(() => null);
      const tab = current.current.find(t => t.id === id);
      if (!cancelled && image && tab && tab.url === url) cache.put(tab, image);
    }, 900);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [cache, id, url, eligible, profile]);

  const queue = useRef(Promise.resolve());
  const pages = JSON.stringify(tabs.map(t => [t.id, t.url, t.incognito, t.loading]));
  useEffect(() => {
    if (blocked) return;
    let target: HTMLElement | null = null;
    let timer = 0;
    let showing = false;
    const dismiss = () => {
      window.clearTimeout(timer);
      target = null;
      if (showing) {
        showing = false;
        queue.current = queue.current.then(() => invoke<void>('display_tab_preview', { card: null })).catch(() => {});
      }
    };
    const hover = (event: PointerEvent) => {
      if (event.buttons || event.pointerType === 'touch') return;
      const node = event.target instanceof Element && !event.target.closest('button')
        ? event.target.closest<HTMLElement>('[data-tab-id]') : null;
      if (target === node) return;
      dismiss();
      if (!node) return;
      target = node;
      timer = window.setTimeout(() => {
        const find = () => current.current.find(t => t.id === node.dataset.tabId);
        if (find()?.incognito || !node.matches(':hover')) return;
        queue.current = queue.current.then(async () => {
          if (target !== node) return;
          await invoke('prepare_tab_preview');
          const tab = find();
          if (!tab || tab.incognito || target !== node || !node.matches(':hover')) return;
          const site = previewSite(tab);
          const position = previewPosition(node.getBoundingClientRect(), node.classList.contains('tab-vertical'),
            window.innerWidth, window.innerHeight);
          showing = true;
          await invoke('display_tab_preview', { card: {
            ...position, title: tab.title || site || 'Новая вкладка',
            site: (site || 'Avello') + (tab.sleeping ? ' · Спящая вкладка' : tab.loading ? ' · Загрузка' : ''),
            image: cache.get(tab) ?? null,
          } });
        }).catch(() => {});
      }, 420);
    };
    const leave = (event: PointerEvent) => {
      if (!event.relatedTarget || !(event.relatedTarget instanceof Node && target?.contains(event.relatedTarget))) dismiss();
    };
    document.addEventListener('pointerover', hover);
    document.addEventListener('pointerout', leave);
    const cancelEvents = ['blur', 'resize', 'pointerdown', 'keydown', 'scroll', 'contextmenu'];
    for (const event of cancelEvents) window.addEventListener(event, dismiss, true);
    return () => {
      dismiss();
      document.removeEventListener('pointerover', hover);
      document.removeEventListener('pointerout', leave);
      for (const event of cancelEvents) window.removeEventListener(event, dismiss, true);
    };
  }, [blocked, cache, id, pages, profile]);
}
