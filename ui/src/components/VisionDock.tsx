// ============================================================================
// Vision Pro Floating Pill Navigation Dock
// Detached spatial vertical glass capsule with Font Awesome 6 Free icons,
// glowing '+' orb quick menu, and WebView2-safe expand/collapse toggle.
// ============================================================================

import React, { useCallback, useEffect, useRef, useState } from 'react';
import clsx from 'clsx';
import { Workspace } from '../types/browser';

interface Tab {
  id: string;
  url: string;
  title: string;
}

interface VisionDockProps {
  tabs: Tab[];
  isHomeActive: boolean;
  isWebTab: boolean;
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
}

const GLASS_LABELS: Record<string, string> = {
  frosted: 'Frosted',
  clear: 'Clear iOS',
  blur: 'Blur One UI',
};

export const VisionDock: React.FC<VisionDockProps> = ({
  tabs,
  isHomeActive,
  isWebTab,
  sidebarOpen,
  sidebarPanel,
  incognito,
  adblockEnabled,
  adblockCount,
  glassStyle,
  pinnedExpanded,
  onToggleExpand,
  onHoverExpandChange,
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
}) => {
  const [quickMenuOpen, setQuickMenuOpen] = useState(false);
  const [hovered, setHovered] = useState(false);
  const leaveTimerRef = useRef<number | null>(null);
  const dockRef = useRef<HTMLDivElement>(null);

  const setHoverExpanded = useCallback((next: boolean) => {
    setHovered(next);
    onHoverExpandChange?.(next);
  }, [onHoverExpandChange]);

  const handleMouseEnter = () => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
    setHoverExpanded(true);
  };

  const handleMouseLeave = () => {
    if (quickMenuOpen) return;
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
    }
    leaveTimerRef.current = window.setTimeout(() => {
      leaveTimerRef.current = null;
      setHoverExpanded(false);
    }, 180);
  };

  useEffect(() => {
    return () => {
      if (leaveTimerRef.current !== null) {
        window.clearTimeout(leaveTimerRef.current);
      }
    };
  }, []);

  const setMenuOpen = useCallback((next: boolean) => {
    setQuickMenuOpen(next);
    onQuickMenuOpenChange?.(next);
    if (!next) {
      setHoverExpanded(false);
    }
  }, [onQuickMenuOpenChange, setHoverExpanded]);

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

  return (
    <aside
      ref={dockRef}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      className={clsx(
        'vision-dock-shell',
        pinnedExpanded && 'is-expanded',
        (hovered || quickMenuOpen) && 'is-hovered',
        !isWebTab && 'allow-hover-expand'
      )}
      aria-label="Vision Pro Navigation Dock"
    >
      <div className="vision-dock">
        {/* Top Glowing '+' Orb Action */}
        <div className="vision-dock-top">
          <button
            type="button"
            className={clsx('vision-plus-orb', quickMenuOpen && 'is-open')}
            onClick={() => setMenuOpen(!quickMenuOpen)}
            title="Быстрое меню создания"
            aria-label="Quick actions"
          >
            <i className="fa-solid fa-plus" aria-hidden="true" />
          </button>

          {quickMenuOpen && (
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
                <span>Стекло: {GLASS_LABELS[glassStyle] || 'Frosted'}</span>
              </button>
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
        </div>

        {/* Main Navigation Items */}
        <nav className="vision-dock-nav">
          <button
            type="button"
            className={clsx('vision-dock-item', isHomeActive && !sidebarOpen && 'active')}
            onClick={onHome}
            title="Домой"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-house" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Домой</span>
          </button>

          <button
            type="button"
            className={clsx('vision-dock-item', sidebarOpen && sidebarPanel === 'tabs' && 'active')}
            onClick={() => onOpenSidebarPanel('tabs')}
            title={`Открытые вкладки (${tabs.length})`}
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-layer-group" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Вкладки</span>
            <span className="vision-dock-badge">{tabs.length}</span>
          </button>

          <button
            type="button"
            className={clsx('vision-dock-item', sidebarOpen && sidebarPanel === 'bookmarks' && 'active')}
            onClick={() => onOpenSidebarPanel('bookmarks')}
            title="Закладки"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-bookmark" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Закладки</span>
          </button>

          <button
            type="button"
            className={clsx('vision-dock-item', sidebarOpen && sidebarPanel === 'history' && 'active')}
            onClick={() => onOpenSidebarPanel('history')}
            title="История"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-clock-rotate-left" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">История</span>
          </button>

          <button
            type="button"
            className={clsx('vision-dock-item', adblockEnabled && 'is-shield-active')}
            onClick={onToggleAdblock}
            title={
              adblockEnabled
                ? `AdBlock активен (заблокировано: ${adblockCount})`
                : 'AdBlock выключен — нажмите чтобы включить'
            }
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-shield-halved" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">AdBlock</span>
            {adblockEnabled && adblockCount > 0 && (
              <span className="vision-dock-badge is-emerald">
                {adblockCount > 99 ? '99+' : adblockCount}
              </span>
            )}
          </button>

          <button
            type="button"
            className="vision-dock-item"
            onClick={onOpenThemes}
            title="Темы, стекло и свечение"
          >
            <span className="vision-dock-icon">
              <i className="fa-solid fa-wand-magic-sparkles" aria-hidden="true" />
            </span>
            <span className="vision-dock-label">Стиль</span>
          </button>

          {onOpenExtensions && (
            <button
              type="button"
              className="vision-dock-item"
              onClick={onOpenExtensions}
              title="Плагины и расширения"
            >
              <span className="vision-dock-icon">
                <i className="fa-solid fa-puzzle-piece" aria-hidden="true" />
              </span>
              <span className="vision-dock-label">Плагины</span>
            </button>
          )}

          {onToggleSplitView && (
            <button
              type="button"
              className={clsx('vision-dock-item', splitEnabled && 'active')}
              onClick={onToggleSplitView}
              title="Разделённый экран (Split View)"
            >
              <span className="vision-dock-icon">
                <i className="fa-solid fa-table-columns" aria-hidden="true" />
              </span>
              <span className="vision-dock-label">Split</span>
            </button>
          )}

          {onOpenCommandPalette && (
            <button
              type="button"
              className="vision-dock-item"
              onClick={onOpenCommandPalette}
              title="Палитра команд (Ctrl+K)"
            >
              <span className="vision-dock-icon">
                <i className="fa-solid fa-magnifying-glass" aria-hidden="true" />
              </span>
              <span className="vision-dock-label">Поиск</span>
            </button>
          )}
        </nav>

        {workspaces.length > 0 && onSelectWorkspace && (
          <>
            <div className="vision-dock-divider" />
            <div className="vision-workspaces-nav" aria-label="Workspaces">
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

        <div className="vision-dock-divider" />

        {/* Bottom Utility Actions */}
        <div className="vision-dock-footer">
          <button
            type="button"
            className={clsx('vision-dock-item', pinnedExpanded && 'active')}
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
    </aside>
  );
};

export default VisionDock;
