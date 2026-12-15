import React, { useEffect, useRef, useState } from 'react';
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
  Eye,
  FolderPlus,
  FolderMinus,
} from 'lucide-react';
import { Tab, TabGroup, Workspace } from '../types/browser';
import { GROUP_COLORS } from '../utils/tabGroups';

interface TabContextMenuProps {
  tab: Tab | null;
  position: { x: number; y: number } | null;
  workspaces: Workspace[];
  tabGroups?: TabGroup[];
  canSplitWithActive: boolean;
  onCloseMenu: () => void;
  onDuplicateTab: (tabId: string) => void;
  onSplitWithTab: (tabId: string) => void;
  onTogglePin: (tabId: string) => void;
  onToggleMute: (tabId: string) => void;
  onSleepTab: (tabId: string) => void;
  onPeekTab?: (url: string) => void;
  onAssignGroup?: (tabId: string, groupId: string | undefined) => void;
  onCreateGroupForTab?: (tabId: string, title: string, color: string) => void;
  onToggleGroupCollapse?: (groupId: string) => void;
  onCloseGroup?: (groupId: string) => void;
  onMoveToWorkspace: (tabId: string, workspaceId: string) => void;
  onOpenDevTools: (tabId: string) => void;
  onCloseOtherTabs: (tabId: string) => void;
  onCloseTab: (tabId: string) => void;
}

export const TabContextMenu: React.FC<TabContextMenuProps> = ({
  tab,
  position,
  workspaces,
  tabGroups = [],
  canSplitWithActive,
  onCloseMenu,
  onDuplicateTab,
  onSplitWithTab,
  onTogglePin,
  onToggleMute,
  onSleepTab,
  onPeekTab,
  onAssignGroup,
  onCreateGroupForTab,
  onToggleGroupCollapse,
  onCloseGroup,
  onMoveToWorkspace,
  onOpenDevTools,
  onCloseOtherTabs,
  onCloseTab,
}) => {
  const menuRef = useRef<HTMLDivElement>(null);
  const [creatingGroup, setCreatingGroup] = useState(false);
  const [groupTitle, setGroupTitle] = useState('');
  const [groupColor, setGroupColor] = useState(GROUP_COLORS[0].hex);

  useEffect(() => {
    if (!tab || !position) return;
    setCreatingGroup(false);
    setGroupTitle('');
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

  const isWeb = tab.url.startsWith('http://') || tab.url.startsWith('https://');
  const currentGroup = tab.groupId ? tabGroups.find(g => g.id === tab.groupId) : undefined;
  const wsGroups = tabGroups.filter(
    g => g.workspace_id === (tab.workspaceId || 'personal') && g.id !== tab.groupId
  );

  const left = Math.min(position.x, Math.max(12, window.innerWidth - 270));
  const top = Math.min(position.y, Math.max(12, window.innerHeight - 440));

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

      {isWeb && onPeekTab && (
        <button
          type="button"
          className="avello-context-item"
          onClick={() => {
            onPeekTab(tab.url);
            onCloseMenu();
          }}
        >
          <Eye className="w-3.5 h-3.5" />
          <span>Быстрый просмотр (Avello Peek)</span>
        </button>
      )}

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

      {/* Tab Grouping Controls */}
      {(onCreateGroupForTab || onAssignGroup) && (
        <>
          <div className="avello-context-divider" />
          <div className="avello-context-section-title">
            <FolderPlus className="w-3 h-3" />
            <span>Группировка вкладок</span>
          </div>

          {currentGroup ? (
            <>
              {onToggleGroupCollapse && (
                <button
                  type="button"
                  className="avello-context-item"
                  onClick={() => {
                    onToggleGroupCollapse(currentGroup.id);
                    onCloseMenu();
                  }}
                >
                  <span className="workspace-dot" style={{ backgroundColor: currentGroup.color }} />
                  <span>{currentGroup.collapsed ? 'Развернуть группу' : 'Свернуть группу'}</span>
                </button>
              )}
              {onAssignGroup && (
                <button
                  type="button"
                  className="avello-context-item"
                  onClick={() => {
                    onAssignGroup(tab.id, undefined);
                    onCloseMenu();
                  }}
                >
                  <FolderMinus className="w-3.5 h-3.5" />
                  <span>Убрать из группы «{currentGroup.title}»</span>
                </button>
              )}
              {onCloseGroup && (
                <button
                  type="button"
                  className="avello-context-item danger"
                  onClick={() => {
                    onCloseGroup(currentGroup.id);
                    onCloseMenu();
                  }}
                >
                  <X className="w-3.5 h-3.5" />
                  <span>Закрыть группу «{currentGroup.title}»</span>
                </button>
              )}
            </>
          ) : (
            <>
              {wsGroups.map(g => (
                <button
                  key={g.id}
                  type="button"
                  className="avello-context-item"
                  onClick={() => {
                    onAssignGroup?.(tab.id, g.id);
                    onCloseMenu();
                  }}
                >
                  <span className="workspace-dot" style={{ backgroundColor: g.color }} />
                  <span>В группу: {g.title}</span>
                </button>
              ))}
              {creatingGroup ? (
                <form
                  className="context-group-form"
                  onSubmit={e => {
                    e.preventDefault();
                    onCreateGroupForTab?.(tab.id, groupTitle.trim() || 'Группа', groupColor);
                    onCloseMenu();
                  }}
                >
                  <input
                    type="text"
                    className="input"
                    value={groupTitle}
                    onChange={e => setGroupTitle(e.target.value)}
                    placeholder="Название группы..."
                    autoFocus
                  />
                  <div className="context-group-colors">
                    {GROUP_COLORS.map(c => (
                      <button
                        key={c.id}
                        type="button"
                        className={c.hex === groupColor ? 'color-dot active' : 'color-dot'}
                        style={{ backgroundColor: c.hex }}
                        onClick={() => setGroupColor(c.hex)}
                        title={c.label}
                      />
                    ))}
                  </div>
                  <button type="submit" className="vision-pill-btn sm primary" style={{ width: '100%' }}>
                    Создать группу
                  </button>
                </form>
              ) : (
                <button
                  type="button"
                  className="avello-context-item"
                  onClick={() => setCreatingGroup(true)}
                >
                  <FolderPlus className="w-3.5 h-3.5" />
                  <span>Добавить в новую группу</span>
                </button>
              )}
            </>
          )}
        </>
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
