import React, { useEffect, useRef } from 'react';
import {
  Copy,
  Columns,
  Pin,
  Volume2,
  VolumeX,
  Moon,
  Terminal,
  X,
  Layers,
} from 'lucide-react';
import { Tab, Workspace } from '../types/browser';

interface TabContextMenuProps {
  tab: Tab | null;
  position: { x: number; y: number } | null;
  workspaces: Workspace[];
  canSplitWithActive: boolean;
  onCloseMenu: () => void;
  onDuplicateTab: (tabId: string) => void;
  onSplitWithTab: (tabId: string) => void;
  onTogglePin: (tabId: string) => void;
  onToggleMute: (tabId: string) => void;
  onSleepTab: (tabId: string) => void;
  onMoveToWorkspace: (tabId: string, workspaceId: string) => void;
  onOpenDevTools: (tabId: string) => void;
  onCloseOtherTabs: (tabId: string) => void;
  onCloseTab: (tabId: string) => void;
}

export const TabContextMenu: React.FC<TabContextMenuProps> = ({
  tab,
  position,
  workspaces,
  canSplitWithActive,
  onCloseMenu,
  onDuplicateTab,
  onSplitWithTab,
  onTogglePin,
  onToggleMute,
  onSleepTab,
  onMoveToWorkspace,
  onOpenDevTools,
  onCloseOtherTabs,
  onCloseTab,
}) => {
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!tab || !position) return;
    const handleOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onCloseMenu();
      }
    };
    const handleEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onCloseMenu();
    };
    window.addEventListener('mousedown', handleOutside);
    window.addEventListener('keydown', handleEsc);
    return () => {
      window.removeEventListener('mousedown', handleOutside);
      window.removeEventListener('keydown', handleEsc);
    };
  }, [tab, position, onCloseMenu]);

  if (!tab || !position) return null;

  const left = Math.min(position.x, Math.max(12, window.innerWidth - 250));
  const top = Math.min(position.y, Math.max(12, window.innerHeight - 340));

  return (
    <div
      ref={menuRef}
      className="avello-context-menu"
      style={{ left, top }}
      role="menu"
    >
      <button
        type="button"
        className="avello-context-item"
        onClick={() => {
          onDuplicateTab(tab.id);
          onCloseMenu();
        }}
      >
        <Copy className="w-3.5 h-3.5" />
        <span>Дублировать вкладку</span>
      </button>

      {canSplitWithActive && (
        <button
          type="button"
          className="avello-context-item"
          onClick={() => {
            onSplitWithTab(tab.id);
            onCloseMenu();
          }}
        >
          <Columns className="w-3.5 h-3.5" />
          <span>Открыть в Split View рядом</span>
        </button>
      )}

      <button
        type="button"
        className="avello-context-item"
        onClick={() => {
          onTogglePin(tab.id);
          onCloseMenu();
        }}
      >
        <Pin className="w-3.5 h-3.5" />
        <span>{tab.pinned ? 'Открепить вкладку' : 'Закрепить вкладку'}</span>
      </button>

      <button
        type="button"
        className="avello-context-item"
        onClick={() => {
          onToggleMute(tab.id);
          onCloseMenu();
        }}
      >
        {tab.muted ? <Volume2 className="w-3.5 h-3.5" /> : <VolumeX className="w-3.5 h-3.5" />}
        <span>{tab.muted ? 'Включить звук' : 'Выключить звук'}</span>
      </button>

      {!tab.url.startsWith('about:') && !tab.sleeping && (
        <button
          type="button"
          className="avello-context-item"
          onClick={() => {
            onSleepTab(tab.id);
            onCloseMenu();
          }}
        >
          <Moon className="w-3.5 h-3.5" />
          <span>Усыпить вкладку (освободить ОЗУ)</span>
        </button>
      )}

      {workspaces.length > 1 && (
        <>
          <div className="avello-context-divider" />
          <div className="avello-context-section-title">
            <Layers className="w-3 h-3" />
            <span>Переместить в пространство</span>
          </div>
          {workspaces.map(ws => (
            <button
              key={ws.id}
              type="button"
              className="avello-context-item"
              disabled={(tab.workspaceId || 'personal') === ws.id}
              onClick={() => {
                onMoveToWorkspace(tab.id, ws.id);
                onCloseMenu();
              }}
            >
              <span
                className="workspace-dot"
                style={{ backgroundColor: ws.color }}
              />
              <span>{ws.name}</span>
            </button>
          ))}
        </>
      )}

      {!tab.url.startsWith('about:') && (
        <>
          <div className="avello-context-divider" />
          <button
            type="button"
            className="avello-context-item"
            onClick={() => {
              onOpenDevTools(tab.id);
              onCloseMenu();
            }}
          >
            <Terminal className="w-3.5 h-3.5" />
            <span>Инспектор (DevTools)</span>
          </button>
        </>
      )}

      <div className="avello-context-divider" />

      <button
        type="button"
        className="avello-context-item"
        onClick={() => {
          onCloseOtherTabs(tab.id);
          onCloseMenu();
        }}
      >
        <X className="w-3.5 h-3.5" />
        <span>Закрыть остальные вкладки</span>
      </button>

      <button
        type="button"
        className="avello-context-item danger"
        onClick={() => {
          onCloseTab(tab.id);
          onCloseMenu();
        }}
      >
        <X className="w-3.5 h-3.5" />
        <span>Закрыть вкладку</span>
      </button>
    </div>
  );
};

export default TabContextMenu;
