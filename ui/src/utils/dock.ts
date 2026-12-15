export const dockActions = {
  home: ['Домой', 'house'],
  tabs: ['Вкладки', 'layer-group'],
  bookmarks: ['Закладки', 'bookmark'],
  history: ['История', 'clock-rotate-left'],
  adblock: ['AdBlock', 'shield-halved'],
  style: ['Стиль', 'wand-magic-sparkles'],
  extensions: ['Расширения', 'puzzle-piece'],
  split: ['Разделить экран', 'table-columns'],
  search: ['Поиск', 'magnifying-glass'],
} as const;

export type DockId = keyof typeof dockActions;
export const defaultDock = Object.keys(dockActions) as DockId[];

export function visibleDock(items?: string[]): DockId[] {
  if (!Array.isArray(items)) return [...defaultDock];
  return [...new Set(items)].filter((id): id is DockId => defaultDock.includes(id as DockId));
}

export function moveDock(items: DockId[], from: DockId, to: DockId): DockId[] {
  const start = items.indexOf(from);
  const end = items.indexOf(to);
  if (start < 0 || end < 0 || start === end) return items;
  const result = [...items];
  result.splice(start, 1);
  result.splice(end, 0, from);
  return result;
}
