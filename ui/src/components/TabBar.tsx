// ============================================================================
// Tab Bar Component
// Beautiful, draggable tabs with favicons, close buttons, and loading indicators
// ============================================================================

import React from 'react';
import {
  X,
  Plus,
  Volume2,
  VolumeX,
  Pin,
  ShieldOff,
  Moon,
} from 'lucide-react';
import clsx from 'clsx';
import { useTabDragReorder } from '../hooks/useTabDragReorder';
import { localMonogramFavicon, pickDisplayFavicon } from '../utils/favicon';
import { buildTabStripEntries } from '../utils/tabGroups';
import { Tab, TabGroup, Workspace } from '../types/browser';

interface TabBarProps {
  tabs: Tab[];
  tabGroups?: TabGroup[];
  activeTabId: string | null;
  onTabClick: (id: string) => void;
  onTabClose: (id: string, e: React.MouseEvent) => void;
  onTabPin: (id: string, e: React.MouseEvent) => void;
  onTabMute: (id: string, e: React.MouseEvent) => void;
  onTabReorder?: (fromIndex: number, toIndex: number) => void;
  onTabContextMenu?: (tabId: string, e: React.MouseEvent) => void;
  onToggleGroupCollapse?: (groupId: string) => void;
  onToggleMaximize?: () => void;
  onNewTab: () => void;
  incognito: boolean;
  compact?: boolean;
  vertical?: boolean;
  windowControls?: React.ReactNode;
  workspaces?: Workspace[];
  activeWorkspaceId?: string;
  onSelectWorkspace?: (id: string) => void;
}

export const TabBar: React.FC<TabBarProps> = ({
  tabs,
  tabGroups = [],
  activeTabId,
  onTabClick,
  onTabClose,
  onTabPin,
  onTabMute,
  onTabReorder,
  onTabContextMenu,
  onToggleGroupCollapse,
  onToggleMaximize,
  onNewTab,
  incognito,
  compact = false,
  vertical = false,
  windowControls,
  workspaces = [],
  activeWorkspaceId,
  onSelectWorkspace,
}) => {
  const entries = buildTabStripEntries(tabs, tabGroups, activeTabId);
  const {
    containerRef: tabsRef,
    draggedTabId: draggedTab,
    dropTargetIndex: dropTarget,
    shouldSuppressClick,
    handlePointerDown,
  } = useTabDragReorder({
    orientation: vertical ? 'vertical' : 'horizontal',
    onReorder: onTabReorder,
    tabs, activeTabId, scope: activeWorkspaceId,
  });

  const getFavicon = (tab: Tab) => {
    if (tab.incognito) return localMonogramFavicon(tab.url, 32);
    return pickDisplayFavicon(tab.url, tab.favicon, undefined, 32);
  };

  const getDisplayUrl = (url: string) => {
    try {
      const urlObj = new URL(url);
      return urlObj.hostname + urlObj.pathname;
    } catch {
      return url;
    }
  };

  if (vertical) {
    return (
      <div className="tab-bar-vertical" ref={tabsRef}>
        <div className="tab-bar-vertical-header">
          <span className="tab-bar-title">Вкладки</span>
          <button className="new-tab-btn-small" onClick={onNewTab} title="Новая вкладка (Ctrl+T)">
            <Plus className="w-4 h-4" />
          </button>
        </div>

        <div className="tab-list-vertical">
          {entries.map(entry => {
            if (entry.kind === 'group-header') {
              return (
                <button
                  key={`grp-${entry.group.id}`}
                  type="button"
                  className={clsx('tab-group-pill is-vertical', entry.group.collapsed && 'is-collapsed')}
                  style={{ '--group-color': entry.group.color } as React.CSSProperties}
                  onClick={() => onToggleGroupCollapse?.(entry.group.id)}
                  title={entry.group.collapsed ? 'Развернуть группу' : 'Свернуть группу'}
                >
                  <span className="tab-group-dot" style={{ backgroundColor: entry.group.color }} />
                  <span className="tab-group-name">{entry.group.title}</span>
                  <span className="tab-group-count">{entry.count}</span>
                </button>
              );
            }
            const { tab, index, group } = entry;
            return (
            <div
              key={tab.id}
              data-tab-id={tab.id}
              data-tab-index={index}
              className={clsx('tab-vertical', {
                active: tab.id === activeTabId,
                pinned: tab.pinned,
                incognito: tab.incognito,
                loading: tab.loading,
                'has-group': Boolean(group),
                dragging: draggedTab === tab.id,
                'drop-target': dropTarget === index && draggedTab !== tab.id,
              })}
              style={group ? ({ '--group-color': group.color } as React.CSSProperties) : undefined}
              onPointerDown={e => handlePointerDown(e, tab.id, index)}
              onContextMenu={e => {
                if (onTabContextMenu) {
                  e.preventDefault();
                  e.stopPropagation();
                  onTabContextMenu(tab.id, e);
                }
              }}
              onClick={() => {
                if (!shouldSuppressClick()) onTabClick(tab.id);
              }}
              aria-label={tab.title || 'Новая вкладка'}
            >
              <div className="tab-vertical-content">
                {tab.pinned && <Pin className="w-3 h-3 tab-pin-icon" />}
                <img
                  className="tab-favicon"
                  src={getFavicon(tab) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>'}
                  alt=""
                  onError={e => {
                    e.currentTarget.src = 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>';
                  }}
                />
                <span className="tab-title">{tab.title || 'Новая вкладка'}</span>
                {tab.loading && <div className="tab-loading-indicator" />}
                <div className="tab-actions">
                  {tab.muted ? (
                    <button
                      className="tab-action-btn"
                      onClick={e => {
                        e.stopPropagation();
                        onTabMute(tab.id, e);
                      }}
                      title="Включить звук"
                    >
                      <VolumeX className="w-3 h-3" />
                    </button>
                  ) : (
                    <button
                      className="tab-action-btn"
                      onClick={e => {
                        e.stopPropagation();
                        onTabMute(tab.id, e);
                      }}
                      title="Выключить звук"
                    >
                      <Volume2 className="w-3 h-3" />
                    </button>
                  )}
                  <button
                    className={clsx('tab-action-btn', tab.pinned && 'text-accent')}
                    onClick={e => {
                      e.stopPropagation();
                      onTabPin(tab.id, e);
                    }}
                    title={tab.pinned ? 'Открепить' : 'Закрепить'}
                  >
                    <Pin className="w-3 h-3" />
                  </button>
                  <button
                    className="tab-action-btn close-btn"
                    onClick={e => {
                      e.stopPropagation();
                      onTabClose(tab.id, e);
                    }}
                    title="Закрыть вкладку"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              </div>
              <div className="tab-url">{getDisplayUrl(tab.url)}</div>
            </div>
            );
          })}
        </div>

        {incognito && (
          <div className="incognito-indicator">
            <ShieldOff className="w-4 h-4 text-warning" />
            <span>Режим инкогнито</span>
          </div>
        )}
      </div>
    );
  }

  return (
    <div className={clsx('tab-bar', compact && 'tab-bar-compact')} ref={tabsRef}>
      {workspaces.length > 0 && onSelectWorkspace && (
        <div className="workspace-pill-strip" aria-label="Пространства">
          {workspaces.map(ws => (
            <button
              key={ws.id}
              type="button"
              className={clsx('workspace-pill', ws.id === activeWorkspaceId && 'active')}
              onClick={() => onSelectWorkspace(ws.id)}
              title={`Пространство: ${ws.name}`}
            >
              <span className="workspace-dot" style={{ backgroundColor: ws.color }} />
              <span>{ws.name}</span>
            </button>
          ))}
        </div>
      )}
      <div className="tab-list" onWheel={event => {
        const list = event.currentTarget;
        if (list.scrollWidth > list.clientWidth && !event.deltaX) list.scrollLeft += event.deltaY;
      }}>
        {entries.map(entry => {
          if (entry.kind === 'group-header') {
            return (
              <button
                key={`grp-${entry.group.id}`}
                type="button"
                className={clsx('tab-group-pill', entry.group.collapsed && 'is-collapsed')}
                style={{ '--group-color': entry.group.color } as React.CSSProperties}
                onClick={() => onToggleGroupCollapse?.(entry.group.id)}
                title={entry.group.collapsed ? 'Развернуть группу' : 'Свернуть группу'}
              >
                <span className="tab-group-dot" style={{ backgroundColor: entry.group.color }} />
                <span className="tab-group-name">{entry.group.title}</span>
                <span className="tab-group-count">{entry.count}</span>
              </button>
            );
          }
          const { tab, index, group } = entry;
          return (
          <div
            key={tab.id}
            data-tab-id={tab.id}
            data-tab-index={index}
            className={clsx('tab', {
              active: tab.id === activeTabId,
              pinned: tab.pinned,
              incognito: tab.incognito,
              loading: tab.loading,
              sleeping: tab.sleeping,
              'has-group': Boolean(group),
              dragging: draggedTab === tab.id,
              'drop-target': dropTarget === index && draggedTab !== tab.id,
            })}
            style={group ? ({ '--group-color': group.color } as React.CSSProperties) : undefined}
            onPointerDown={e => handlePointerDown(e, tab.id, index)}
            onContextMenu={e => {
              if (onTabContextMenu) {
                e.preventDefault();
                e.stopPropagation();
                onTabContextMenu(tab.id, e);
              }
            }}
            onClick={() => {
              if (!shouldSuppressClick()) onTabClick(tab.id);
            }}
            onMouseDown={e => {
              if (e.button === 1) {
                e.preventDefault();
                onTabClose(tab.id, e);
              }
            }}
            aria-label={tab.title || 'Новая вкладка'}
          >
            {tab.pinned && <Pin className="tab-pin-icon" />}
            {tab.loading ? (
              <span className="tab-spinner-ring" aria-hidden="true" />
            ) : tab.sleeping ? (
              <Moon className="tab-favicon text-muted" />
            ) : (
              <img
                className="tab-favicon"
                src={getFavicon(tab) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>'}
                alt=""
                onError={e => {
                  e.currentTarget.src = 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>';
                }}
              />
            )}
            {!tab.pinned && <span className="tab-title">{tab.title || 'Новая вкладка'}</span>}
            <div className="tab-actions">
              <button
                className={clsx('tab-action-btn tab-action-mute', tab.muted && 'is-muted')}
                onClick={e => {
                  e.stopPropagation();
                  onTabMute(tab.id, e);
                }}
                title={tab.muted ? 'Включить звук во вкладке' : 'Выключить звук во вкладке'}
                aria-label={tab.muted ? 'Включить звук' : 'Выключить звук'}
              >
                {tab.muted ? (
                  <VolumeX className="w-3.5 h-3.5 text-warning" />
                ) : (
                  <Volume2 className="w-3.5 h-3.5" />
                )}
              </button>
              <button
                className={clsx('tab-action-btn tab-action-pin', tab.pinned && 'text-accent is-pinned')}
                onClick={e => {
                  e.stopPropagation();
                  onTabPin(tab.id, e);
                }}
                title={tab.pinned ? 'Открепить вкладку' : 'Закрепить вкладку'}
              >
                <Pin className="w-3 h-3" />
              </button>
              <button
                className="tab-action-btn close-btn"
                onClick={e => {
                  e.stopPropagation();
                  onTabClose(tab.id, e);
                }}
                title="Закрыть вкладку"
              >
                <X className="w-3 h-3" />
              </button>
            </div>
          </div>
          );
        })}

      </div>
      <button className="new-tab-btn" onClick={onNewTab} title="Новая вкладка (Ctrl+T)">
        <Plus className="w-5 h-5" />
      </button>

      {incognito && (
        <div className="incognito-badge">
          <ShieldOff className="w-4 h-4" />
          <span>Инкогнито</span>
        </div>
      )}
      <div className="tab-bar-drag-region" data-tauri-drag-region onDoubleClick={onToggleMaximize} />
      {windowControls}
    </div>
  );
};

export default TabBar;
