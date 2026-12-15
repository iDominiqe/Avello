// ============================================================================
// Vision Pro Floating Pill Navigation Dock
// Adaptive horizontal or vertical navigation with Font Awesome 6 Free icons,
// glowing '+' orb quick menu, and WebView2-safe expand/collapse toggle.
// ============================================================================

import React, { useCallback, useEffect, useRef, useState } from 'react';
import clsx from 'clsx';
import { Workspace } from '../types/browser';

import { dockActions, DockId, moveDock, visibleDock } from '../utils/dock';

interface Tab {
  id: string;
  url: string;
  title: string;
}

interface VisionDockProps {
  items: string[];
  onItemsChange: (items: DockId[]) => void;
  onCustomize: () => void;
  tabs: Tab[];
  isHomeActive: boolean;
  horizontal: boolean;
  sidebarOpen: boolean;
  sidebarPanel: string;
  incognito: boolean;
  adblockEnabled: boolean;
  adblockCount: number;
  glassStyle: string;
  pinnedExpanded: boolean;
  onToggleExpand: () => void;
  onHoverExpandChange?: (hovered: boolean) => void;
  onQuickMenuOpenChange?: (open: boolean) => void;
  onNewTab: () => void;
  onHome: () => void;
  onOpenSidebarPanel: (panel: string) => void;
  onToggleAdblock: () => void;
  onCycleGlassStyle: () => void;
  onOpenThemes: () => void;
  onOpenExtensions?: () => void;
  onOpenSettings: () => void;
  onIncognito: () => void;
  onExitVisionMode: () => void;
  workspaces?: Workspace[];
  activeWorkspaceId?: string;
  onSelectWorkspace?: (id: string) => void;
  onAddWorkspace?: () => void;
  splitEnabled?: boolean;
  onToggleSplitView?: () => void;
  onOpenCommandPalette?: () => void;
  focusMode?: boolean;
  onToggleFocus?: () => void;
  boostActive?: boolean;
  onToggleBoost?: () => void;
  onOpenTaskManager?: () => void;
  onTogglePlusOrb?: (anchor: DOMRect | null, open: boolean) => void;
  isWebTab?: boolean;
  quickMenuOpenExternal?: boolean;
}

const GLASS_LABELS: Record<string, string> = {
  frosted: 'Матовое стекло',
  clear: 'Прозрачное iOS',
  blur: 'Мягкое One UI',
};

export const VisionDock: React.FC<VisionDockProps> = ({
  items, onItemsChange, onCustomize,
  tabs,
  isHomeActive,
  horizontal,
  sidebarOpen,
  sidebarPanel,
  incognito,
  adblockEnabled,
  adblockCount,
  glassStyle,
  pinnedExpanded,
  onToggleExpand,
  onHoverExpandChange: _onHoverExpandChange,
  onQuickMenuOpenChange,
  onNewTab,
  onHome,
  onOpenSidebarPanel,
  onToggleAdblock,
  onCycleGlassStyle,
  onOpenThemes,
  onOpenExtensions,
  onOpenSettings,
  onIncognito,
  onExitVisionMode,
  workspaces = [],
  activeWorkspaceId,
  onSelectWorkspace,
  onAddWorkspace,
  splitEnabled = false,
  onToggleSplitView,
  onOpenCommandPalette,
  focusMode = false,
  onToggleFocus,
  boostActive = false,
  onToggleBoost,
  onOpenTaskManager,
  onTogglePlusOrb,
  isWebTab = false,
  quickMenuOpenExternal,
}) => {
  const [quickMenuOpenInternal, setQuickMenuOpenInternal] = useState(false);
  const quickMenuOpen = quickMenuOpenExternal ?? quickMenuOpenInternal;
  const dockRef = useRef<HTMLDivElement>(null);
  const plusBtnRef = useRef<HTMLButtonElement>(null);

  const setMenuOpen = useCallback((next: boolean) => {
    setQuickMenuOpenInternal(next);
    onQuickMenuOpenChange?.(next);
    if (onTogglePlusOrb) {
      onTogglePlusOrb(plusBtnRef.current?.getBoundingClientRect() ?? null, next);
    }
  }, [onQuickMenuOpenChange, onTogglePlusOrb]);

  useEffect(() => {
    if (!quickMenuOpen) return;
    const handleOutside = (e: MouseEvent) => {
      if (dockRef.current && !dockRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    document.addEventListener('mousedown', handleOutside);
    document.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('mousedown', handleOutside);
      document.removeEventListener('keydown', handleKey);
    };
  }, [quickMenuOpen, setMenuOpen]);

  const actions: Record<DockId, (() => void) | undefined> = {
    home: onHome,
    tabs: () => onOpenSidebarPanel('tabs'),
    bookmarks: () => onOpenSidebarPanel('bookmarks'),
    history: () => onOpenSidebarPanel('history'),
    adblock: onToggleAdblock,
    style: onOpenThemes,
    extensions: onOpenExtensions,
    split: onToggleSplitView,
    search: onOpenCommandPalette,
  };
  const visible = visibleDock(items).filter(id => actions[id]);
  const drag = useRef<{ id: DockId; x: number; y: number; moved: boolean } | null>(null);
  const [target, setTarget] = useState<DockId | null>(null);
  const suppressClick = useRef(false);

  const targetAt = (event: React.PointerEvent) => {
    const node = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-dock-id]');
    return visible.find(id => id === node?.dataset.dockId);
  };

  return (
    <aside
      ref={dockRef}
      onWheel={event => {
        const bar = event.currentTarget.querySelector('.vision-dock-middle');
        if (horizontal && bar && !event.deltaX) bar.scrollLeft += event.deltaY;
      }}
      className={clsx(
        'vision-dock-shell',
        !horizontal && pinnedExpanded && 'is-expanded'
      )}
      aria-label="Панель навигации Avello"
    >
      <div className="vision-dock">
        {/* Top Glowing '+' Orb Action */}
        <div className="vision-dock-top">
          <button
            ref={plusBtnRef}
            type="button"
            className={clsx('vision-plus-orb', quickMenuOpen && 'is-open')}
            onClick={() => setMenuOpen(!quickMenuOpen)}
            title="Быстрое меню создания (без скрытия страницы)"
            aria-label="Быстрые действия"
          >
            <i className="fa-solid fa-plus" aria-hidden="true" />
          </button>
        </div>

        {/* Scrollable Middle Zone (Main Nav + Workspaces) */}
        <div className="vision-dock-middle">
        {/* Main Navigation Items */}
        {visible.length > 0 && (
          <nav className="vision-dock-nav" aria-label="Навигация">
            {visible.map(id => {
              const [label, icon] = dockActions[id];
              const active = id === 'home' ? isHomeActive && !sidebarOpen
                : id === 'split' ? splitEnabled : sidebarOpen && sidebarPanel === id;
              const shield = id === 'adblock' && adblockEnabled;
              const title = id === 'adblock'
                ? shield ? `AdBlock активен (заблокировано: ${adblockCount})` : 'Включить AdBlock'
                : id === 'tabs' ? `Открытые вкладки (${tabs.length})`
                : id === 'search' ? 'Палитра команд (Ctrl+K)' : label;
              return (
                <button key={id} type="button" data-dock-id={id}
                  title={title + '\nПеретащите для перемещения · ПКМ для настройки'}
                  aria-label={title}
                  className={clsx('vision-dock-item', active && 'active', shield && 'is-shield-active',
                    target === id && 'is-drop-target')}
                  onContextMenu={event => { event.preventDefault(); onCustomize(); }}
                  onPointerDown={event => {
                    if (event.button !== 0 || !event.isPrimary) return;
                    suppressClick.current = false;
                    drag.current = { id, x: event.clientX, y: event.clientY, moved: false };
                    event.currentTarget.setPointerCapture(event.pointerId);
                  }}
                  onPointerMove={event => {
                    const start = drag.current;
                    if (!start || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
                    if (!start.moved && Math.hypot(event.clientX - start.x, event.clientY - start.y) < 6) return;
                    start.moved = true;
                    suppressClick.current = true;
                    setTarget(targetAt(event) ?? null);
                  }}
                  onPointerUp={event => {
                    const start = drag.current;
                    const end = targetAt(event);
                    if (start?.moved && end && start.id !== end) onItemsChange(moveDock(visible, start.id, end));
                    drag.current = null;
                    setTarget(null);
                  }}
                  onLostPointerCapture={() => { drag.current = null; setTarget(null); }}
                  onClick={event => {
                    if (!event.detail || !suppressClick.current) actions[id]?.();
                    suppressClick.current = false;
                  }}>
                  <span className="vision-dock-icon"><i className={`fa-solid fa-${icon}`} aria-hidden="true" /></span>
                  <span className="vision-dock-label">{label}</span>
                  {id === 'tabs' && <span className="vision-dock-badge">{tabs.length}</span>}
                  {shield && adblockCount > 0 && (
                    <span className="vision-dock-badge is-emerald">{adblockCount > 99 ? '99+' : adblockCount}</span>
                  )}
                </button>
              );
            })}
          </nav>
        )}

        {workspaces.length > 0 && onSelectWorkspace && (
          <>
            <div className="vision-dock-divider" />
            <div className="vision-workspaces-nav" aria-label="Пространства">
              {workspaces.map(ws => (
                <button
                  key={ws.id}
                  type="button"
                  className={clsx('vision-dock-item', ws.id === activeWorkspaceId && 'active')}
                  onClick={() => onSelectWorkspace(ws.id)}
                  title={`Пространство: ${ws.name}`}
                >
                  <span className="vision-dock-icon">
                    <span
                      className="workspace-dot"
                      style={{ backgroundColor: ws.color }}
                    />
                  </span>
                  <span className="vision-dock-label">{ws.name}</span>
                </button>
              ))}
              {onAddWorkspace && (
                <button
                  type="button"
                  className="vision-dock-item"
                  onClick={onAddWorkspace}
                  title="Создать пространство"
                >
                  <span className="vision-dock-icon">
                    <i className="fa-solid fa-plus" aria-hidden="true" />
                  </span>
                  <span className="vision-dock-label">Создать</span>
                </button>
              )}
            </div>
          </>
        )}

        </div>

        <div className="vision-dock-divider" />

        {/* Pinned Bottom Utility Actions */}
        <div className="vision-dock-footer">
          <button
            type="button"
            className={clsx('vision-dock-item', pinnedExpanded && 'active')}
            style={horizontal ? { display: 'none' } : undefined}
            onClick={onToggleExpand}
            title={pinnedExpanded ? 'Свернуть панель навигации' : 'Закрепить панель развёрнутой'}
          >
            <span className="vision-dock-icon">
              <i
                className={pinnedExpanded ? 'fa-solid fa-angles-left' : 'fa-solid fa-angles-right'}
                aria-hidden="true"
              />
            </span>
            <span className="vision-dock-label">{pinnedExpanded ? 'Свернуть' : 'Развернуть'}</span>
          </button>

          <button
            type="button"
            className={clsx('vision-dock-item', incognito && 'active')}
            onClick={onIncognito}
            title="Окно инкогнито"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-user-secret" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Инкогнито</span>
          </button>

          <button
            type="button"
            className="vision-dock-item"
            onClick={onExitVisionMode}
            title="Вернуться в классический вид"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-window-maximize" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Классика</span>
          </button>

          <button
            type="button"
            className="vision-dock-item"
            onClick={onOpenSettings}
            title="Настройки"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-gear" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Настройки</span>
          </button>
        </div>
      </div>
      {quickMenuOpen && !isWebTab && (
        <div className="vision-quick-menu" role="menu">
          <button
            type="button"
            className="vision-quick-item is-highlighted"
            onClick={() => {
              setMenuOpen(false);
              onNewTab();
            }}
          >
            <i className="fa-solid fa-square-plus" aria-hidden="true" />
            <span>Новая вкладка</span>
          </button>
          <button
            type="button"
            className="vision-quick-item"
            onClick={() => {
              setMenuOpen(false);
              onIncognito();
            }}
          >
            <i className="fa-solid fa-user-secret" aria-hidden="true" />
            <span>Окно инкогнито</span>
          </button>
          <button
            type="button"
            className="vision-quick-item"
            onClick={() => {
              onCycleGlassStyle();
            }}
          >
            <i className="fa-solid fa-droplet" aria-hidden="true" />
            <span>Стекло: {GLASS_LABELS[glassStyle] || 'Матовое'}</span>
          </button>
          {onToggleFocus && (
            <button
              type="button"
              className="vision-quick-item"
              onClick={() => {
                setMenuOpen(false);
                onToggleFocus();
              }}
            >
              <i className="fa-solid fa-bullseye" aria-hidden="true" />
              <span>{focusMode ? 'Выключить Avello Focus' : 'Avello Focus'}</span>
            </button>
          )}
          {onToggleBoost && (
            <button
              type="button"
              className="vision-quick-item"
              onClick={() => {
                setMenuOpen(false);
                onToggleBoost();
              }}
            >
              <i className="fa-solid fa-bolt" aria-hidden="true" />
              <span>{boostActive ? 'Boost активен' : 'Avello Boost (ОЗУ)'}</span>
            </button>
          )}
          {onOpenTaskManager && (
            <button
              type="button"
              className="vision-quick-item"
              onClick={() => {
                setMenuOpen(false);
                onOpenTaskManager();
              }}
            >
              <i className="fa-solid fa-microchip" aria-hidden="true" />
              <span>Диспетчер задач</span>
            </button>
          )}
          <button
            type="button"
            className="vision-quick-item"
            onClick={() => {
              setMenuOpen(false);
              onOpenThemes();
            }}
          >
            <i className="fa-solid fa-wand-magic-sparkles" aria-hidden="true" />
            <span>Темы и свечение</span>
          </button>
          <button
            type="button"
            className="vision-quick-item"
            onClick={() => {
              setMenuOpen(false);
              onOpenSettings();
            }}
          >
            <i className="fa-solid fa-sliders" aria-hidden="true" />
            <span>Настройки</span>
          </button>
        </div>
      )}
    </aside>
  );
};

export default VisionDock;
