import type { Tab } from '../types/browser';

export function previewSite(tab: Tab) {
  if (tab.incognito) return '';
  try {
    const url = new URL(tab.url);
    return ['http:', 'https:'].includes(url.protocol) ? url.host : '';
  } catch {
    return '';
  }
}

export function previewPosition(rect: Pick<DOMRect, 'left' | 'bottom' | 'right' | 'top'>,
  vertical: boolean, width: number, height: number) {
  const left = vertical ? (rect.left > width / 2 ? rect.left - 296 : rect.right + 8) : rect.left;
  const top = vertical ? rect.top : rect.bottom + 8;
  return {
    x: Math.round(Math.max(6, Math.min(left, width - 294))),
    y: Math.round(Math.max(6, Math.min(top, height - 222))),
  };
}

export class ThumbnailCache {
  private entries = new Map<string, { url: string; image: string }>();

  put(tab: Tab, image: string) {
    if (!previewSite(tab) || tab.loading || tab.sleeping) return;
    this.entries.delete(tab.id);
    this.entries.set(tab.id, { url: tab.url, image });
    if (this.entries.size > 24) this.entries.delete(this.entries.keys().next().value!);
  }

  get(tab: Tab) {
    const hit = this.entries.get(tab.id);
    return hit && hit.url === tab.url && !tab.loading && previewSite(tab) ? hit.image : undefined;
  }

  prune(tabs: Tab[]) {
    for (const id of this.entries.keys()) {
      const tab = tabs.find(t => t.id === id);
      if (!tab || !this.get(tab)) this.entries.delete(id);
    }
  }
}
