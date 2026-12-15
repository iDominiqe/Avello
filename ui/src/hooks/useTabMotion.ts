import { RefObject, useLayoutEffect, useRef } from 'react';

type Slot = { node: HTMLElement; x: number; y: number; width: number; height: number };
const timing = { duration: 210, easing: 'cubic-bezier(.2,.8,.25,1)' };

function play(node: HTMLElement, frames: Keyframe[]) {
  node.getAnimations().filter(a => a.id === 'avello-tab').forEach(a => a.cancel());
  return node.animate(frames, { ...timing, id: 'avello-tab' });
}

export function motionEnabled(node: HTMLElement) {
  return !node.closest('[data-tab-motion="off"]') &&
    !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

// Animate only the strip. The actual page can close immediately, even on rapid clicks.
export function useTabMotion(
  ref: RefObject<HTMLDivElement>, signature: string, activeId: string | null, scope: string
) {
  const previous = useRef<{ root: HTMLElement; scope: string; slots: Map<string, Slot> }>();
  // Refresh the layout after a window resize without replaying the animation.
  useLayoutEffect(() => {
    const resize = () => {
      previous.current?.slots.forEach(slot => {
        slot.x = slot.node.offsetLeft;
        slot.y = slot.node.offsetTop;
        slot.width = slot.node.offsetWidth;
        slot.height = slot.node.offsetHeight;
      });
    };
    window.addEventListener('resize', resize);
    return () => window.removeEventListener('resize', resize);
  }, []);
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) {
      previous.current = undefined;
      return;
    }
    const last = previous.current;
    const slots = new Map<string, Slot>();
    root.querySelectorAll<HTMLElement>('[data-tab-id]').forEach(node => {
      slots.set(node.dataset.tabId!, { node, x: node.offsetLeft, y: node.offsetTop,
        width: node.offsetWidth, height: node.offsetHeight });
    });
    previous.current = { root, scope, slots };
    const active = activeId && slots.get(activeId);
    if (active) {
      const list = active.node.parentElement!;
      if (active.x < list.scrollLeft) list.scrollLeft = active.x;
      else if (active.x + active.width > list.scrollLeft + list.clientWidth)
        list.scrollLeft = active.x + active.width - list.clientWidth;
      if (active.y < list.scrollTop) list.scrollTop = active.y;
      else if (active.y + active.height > list.scrollTop + list.clientHeight)
        list.scrollTop = active.y + active.height - list.clientHeight;
    }
    if (!last || last.root !== root || last.scope !== scope || !motionEnabled(root)) return;
    const list = root.querySelector<HTMLElement>('.tab-list, .tab-list-vertical') ?? root;
    for (const [id, old] of last.slots) {
      if (slots.has(id) || old.node.isConnected || old.node.classList.contains('incognito')) continue;
      const ghost = old.node.cloneNode(true) as HTMLElement;
      ghost.removeAttribute('data-tab-index');
      ghost.removeAttribute('data-tab-id');
      ghost.inert = true;
      ghost.setAttribute('aria-hidden', 'true');
      ghost.classList.add('tab-exiting');
      Object.assign(ghost.style, { left: old.x + 'px', top: old.y + 'px',
        width: old.width + 'px', height: old.height + 'px' });
      list.appendChild(ghost);
      const exit = ghost.animate([
        { opacity: 1, transform: 'none' },
        { opacity: 0, transform: 'translateY(-5px) scale(.85)' },
      ], { duration: 145, easing: 'ease-out' });
      exit.onfinish = exit.oncancel = () => ghost.remove();
    }
    for (const [id, now] of slots) {
      const old = last.slots.get(id);
      if (!old) {
        play(now.node, [{ opacity: 0, transform: 'translateY(5px) scale(.88)' },
          { transform: 'none' }]);
        continue;
      }
      const dx = old.x - now.x;
      const dy = old.y - now.y;
      const scale = now.width ? Math.max(.6, Math.min(1.6, old.width / now.width)) : 1;
      if (dx || dy || scale !== 1) {
        play(now.node, [{ transform: `translate(${dx}px, ${dy}px) scaleX(${scale})` },
          { transform: 'none' }]);
      }
    }
  }, [ref, signature, activeId, scope]);
  return previous;
}
