// Keep other workspaces in their original slots when the strip shows a subset.
export function reorderTabs<T extends { id: string; index: number }>(
  all: T[], visible: string[], from: number, to: number
): T[] {
  if (from === to || !visible[from] || !visible[to]) return all;
  const ids = new Set(visible);
  const selected = all.filter(tab => ids.has(tab.id));
  if (selected.length !== visible.length || selected.some((tab, i) => tab.id !== visible[i])) return all;
  const [moved] = selected.splice(from, 1);
  selected.splice(to, 0, moved);
  let cursor = 0;
  return all.map((tab, index) => {
    const next = ids.has(tab.id) ? selected[cursor++] : tab;
    return next.index === index ? next : { ...next, index };
  });
}
