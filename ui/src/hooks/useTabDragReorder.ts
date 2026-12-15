// ============================================================================
// Pointer-based Tab Drag Reordering Hook
// Replaces HTML5 DnD so WebView2 never intercepts drags as OS file drops
// ============================================================================

import { useCallback, useEffect, useRef, useState } from 'react';

import { motionEnabled, useTabMotion } from './useTabMotion';

interface UseTabDragReorderOptions {
  tabs: { id: string }[];
  activeTabId: string | null;
  scope?: string;
  orientation?: 'horizontal' | 'vertical';
  onReorder?: (fromIndex: number, toIndex: number) => void;
}

export function useTabDragReorder({
  orientation = 'horizontal',
  onReorder, tabs, activeTabId, scope = '',
}: UseTabDragReorderOptions) {
  const containerRef = useRef<HTMLDivElement>(null);
  const signature = tabs.map(tab => tab.id).join('|');
  const layout = useTabMotion(containerRef, signature, activeTabId, scope);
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
  }, [signature, scope]);

  const handlePointerDown = useCallback(
    (e: React.PointerEvent, tabId: string, startIndex: number) => {
      if (!e.isPrimary || e.button !== 0 || !onReorderRef.current) return;
      if ((e.target as HTMLElement).closest('button, input, a')) return;
      cleanupRef.current?.();
      suppressClickRef.current = false;
      const node = e.currentTarget as HTMLElement;
      const list = node.parentElement!;
      const horizontal = orientation === 'horizontal';
      const pointer = e.pointerId;
      const start = horizontal ? e.clientX : e.clientY;
      const offset = () => horizontal ? list.scrollLeft : list.scrollTop;
      const initialScroll = offset();
      const items = Array.from(list.querySelectorAll<HTMLElement>('[data-tab-index]'));
      let delta = 0;
      let active = false;
      let target = startIndex;

      function move(ev: PointerEvent) {
        if (ev.pointerId !== pointer) return;
        const point = horizontal ? ev.clientX : ev.clientY;
        if (!active && Math.abs(point - start) < 6) return;
        if (!active) {
          active = true;
          suppressClickRef.current = true;
          node.setPointerCapture(pointer);
          setDraggedTabId(tabId);
        }
        const rect = list.getBoundingClientRect();
        const local = point - (horizontal ? rect.left : rect.top);
        const size = horizontal ? list.clientWidth : list.clientHeight;
        const edge = local < 18 ? -12 : local > size - 18 ? 12 : 0;
        if (edge && horizontal) list.scrollLeft += edge;
        if (edge && !horizontal) list.scrollTop += edge;
        const pos = horizontal ? node.offsetLeft : node.offsetTop;
        const length = horizontal ? node.offsetWidth : node.offsetHeight;
        const scroll = offset();
        delta = Math.max(scroll - pos, Math.min(scroll + size - pos - length,
          point - start + scroll - initialScroll));
        // Hit test the original layout slots so the floating tab cannot target itself.
        let best = Infinity;
        items.forEach((item, index) => {
          const center = horizontal ? item.offsetLeft + item.offsetWidth / 2
            : item.offsetTop + item.offsetHeight / 2;
          const distance = Math.abs(local + scroll - center);
          if (distance < best) { target = index; best = distance; }
        });
        node.style.translate = horizontal ? `${delta}px 0` : `0 ${delta}px`;
        setDropTargetIndex(target);
      }

      function finish(event?: Event) {
        if (event instanceof PointerEvent && event.pointerId !== pointer) return;
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        window.removeEventListener('blur', finish);
        window.removeEventListener('keydown', escape);
        node.removeEventListener('lostpointercapture', finish);
        cleanupRef.current = null;
        if (!active) return;
        const translate = node.style.translate;
        node.style.translate = '';
        if (node.hasPointerCapture(pointer)) node.releasePointerCapture(pointer);
        if (event?.type === 'pointerup' && target !== startIndex) {
          const slot = layout.current?.slots.get(tabId);
          if (slot) {
            slot.x = node.offsetLeft + (horizontal ? delta : 0);
            slot.y = node.offsetTop + (horizontal ? 0 : delta);
          }
          onReorderRef.current?.(startIndex, target);
        } else if (node.isConnected && motionEnabled(node)) {
          node.animate([{ translate }, { translate: '0 0' }], { duration: 160, easing: 'ease-out' });
        }
        if (event?.type === 'pointerup') {
          setTimeout(() => { suppressClickRef.current = false; }, 0);
        }
        setDraggedTabId(null);
        setDropTargetIndex(null);
      }
      function escape(event: KeyboardEvent) {
        if (event.key === 'Escape') finish(event);
      }
      window.addEventListener('pointermove', move, { passive: true });
      window.addEventListener('pointerup', finish);
      window.addEventListener('pointercancel', finish);
      window.addEventListener('blur', finish);
      window.addEventListener('keydown', escape);
      node.addEventListener('lostpointercapture', finish);
      cleanupRef.current = finish;
    }, [orientation, layout]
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
