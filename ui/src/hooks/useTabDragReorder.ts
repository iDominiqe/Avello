// ============================================================================
// Pointer-based Tab Drag Reordering Hook
// Replaces HTML5 DnD so WebView2 never intercepts drags as OS file drops
// ============================================================================

import { useCallback, useEffect, useRef, useState } from 'react';

interface UseTabDragReorderOptions {
  orientation?: 'horizontal' | 'vertical';
  onReorder?: (fromIndex: number, toIndex: number) => void;
}

export function useTabDragReorder({
  orientation = 'horizontal',
  onReorder,
}: UseTabDragReorderOptions) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [draggedTabId, setDraggedTabId] = useState<string | null>(null);
  const [dropTargetIndex, setDropTargetIndex] = useState<number | null>(null);
  const suppressClickRef = useRef(false);
  const cleanupRef = useRef<(() => void) | null>(null);
  const onReorderRef = useRef(onReorder);
  onReorderRef.current = onReorder;

  useEffect(() => {
    return () => {
      cleanupRef.current?.();
    };
  }, []);

  const findTargetIndex = useCallback(
    (clientX: number, clientY: number): number | null => {
      const container = containerRef.current;
      if (!container) return null;
      const items = container.querySelectorAll<HTMLElement>('[data-tab-index]');
      let bestIndex: number | null = null;
      let bestDist = Infinity;

      items.forEach(item => {
        const idxStr = item.getAttribute('data-tab-index');
        if (idxStr === null) return;
        const idx = parseInt(idxStr, 10);
        if (Number.isNaN(idx)) return;
        const rect = item.getBoundingClientRect();
        if (
          clientX >= rect.left &&
          clientX <= rect.right &&
          clientY >= rect.top &&
          clientY <= rect.bottom
        ) {
          bestIndex = idx;
          bestDist = 0;
          return;
        }
        if (bestDist > 0) {
          const dist =
            orientation === 'horizontal'
              ? Math.abs(clientX - (rect.left + rect.width / 2))
              : Math.abs(clientY - (rect.top + rect.height / 2));
          if (dist < bestDist) {
            bestDist = dist;
            bestIndex = idx;
          }
        }
      });

      return bestIndex;
    },
    [orientation]
  );

  const handlePointerDown = useCallback(
    (e: React.PointerEvent, tabId: string, startIndex: number) => {
      if (e.button !== 0 || !onReorderRef.current) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest('button, input, a')) return;

      cleanupRef.current?.();
      const startX = e.clientX;
      const startY = e.clientY;
      let active = false;
      let latestTarget: number | null = startIndex;

      const onMove = (ev: PointerEvent) => {
        const dist = Math.hypot(ev.clientX - startX, ev.clientY - startY);
        if (!active && dist > 6) {
          active = true;
          suppressClickRef.current = true;
          setDraggedTabId(tabId);
        }
        if (active) {
          const hovered = findTargetIndex(ev.clientX, ev.clientY);
          latestTarget = hovered;
          setDropTargetIndex(hovered);
        }
      };

      const finish = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        cleanupRef.current = null;

        if (active) {
          if (latestTarget !== null && latestTarget !== startIndex) {
            onReorderRef.current?.(startIndex, latestTarget);
          }
          setTimeout(() => {
            suppressClickRef.current = false;
          }, 0);
        }
        setDraggedTabId(null);
        setDropTargetIndex(null);
      };

      window.addEventListener('pointermove', onMove, { passive: true });
      window.addEventListener('pointerup', finish);
      window.addEventListener('pointercancel', finish);
      cleanupRef.current = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
      };
    },
    [findTargetIndex]
  );

  const shouldSuppressClick = useCallback(() => suppressClickRef.current, []);

  return {
    containerRef,
    draggedTabId,
    dropTargetIndex,
    shouldSuppressClick,
    handlePointerDown,
  };
}
