// ============================================================================
// Sidebar Component
// Beautiful sidebar with bookmarks, history, downloads, and vertical tabs
// ============================================================================

import React, { useEffect, useState } from 'react';
import { switchProfile } from '../hooks/useLibrary';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import {
  Bookmark,
  History,
  Download,
  Users,
  Layers,
  Settings,
  X,
  Plus,
  Search,
  Clock,
  Trash2,
  ShieldOff,
  FolderOpen,
  CheckCircle,
  Code2,
} from 'lucide-react';
import clsx from 'clsx';
import { BookmarksPanel } from './BookmarksPanel';
import { TabBar } from './TabBar';
import { DownloadItem, TabGroup, Userscript } from '../types/browser';
import { tr } from '../i18n';

interface Tab {
  id: string;
  windowId: string;
  url: string;
  title: string;
  favicon?: string;
  loading: boolean;
  pinned: boolean;
  muted: boolean;
  incognito: boolean;
  index: number;
}

interface BookmarkItem {
  id: string;
  title: string;
  url: string;
  favicon?: string;
  folder_id?: string;
  created_at: number;
  order: number;
  type: 'bookmark' | 'folder';
  children?: BookmarkItem[];
  expanded?: boolean;
}

interface Profile {
  id: string;
  name: string;
  path: string;
  is_default: boolean;
  incognito: boolean;
  created_at: number;
  last_used: number;
  settings: any;
  extensions: string[];
}

interface HistoryEntry {
  id: string;
  url: string;
  title: string;
  visitedAt: number;
}

interface SidebarProps {
  activePanel: string;
  onPanelChange: (panel: string) => void;
  onClose?: () => void;
  onOpenSettings?: (section?: string) => void;
  profiles: Profile[];
  activeProfile: Profile | null;
  bookmarks: BookmarkItem[];
  onAddBookmark: (bookmark: BookmarkItem) => void;
  onRemoveBookmark: (id: string) => void;
  onUpdateBookmark?: (id: string, title: string, url: string) => void;
  history?: HistoryEntry[];
  onClearHistory?: () => void;
  onNavigate: (url: string) => void;
  tabs?: Tab[];
  tabGroups?: TabGroup[];
  activeTabId?: string | null;
  onTabClick?: (id: string) => void;
  onTabClose?: (id: string, e: React.MouseEvent) => void;
  onTabPin?: (id: string, e: React.MouseEvent) => void;
  onTabMute?: (id: string, e: React.MouseEvent) => void;
  onTabReorder?: (fromIndex: number, toIndex: number) => void;
  onTabContextMenu?: (tabId: string, e: React.MouseEvent) => void;
  onToggleGroupCollapse?: (groupId: string) => void;
  onNewTab?: () => void;
  verticalTabs?: boolean;
  language?: string;
  onRefreshProfiles?: () => Promise<void> | void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activePanel,
  onPanelChange,
  onClose,
  onOpenSettings,
  profiles,
  activeProfile,
  bookmarks,
  onAddBookmark,
  onRemoveBookmark,
  onUpdateBookmark,
  history = [],
  onClearHistory,
  onNavigate,
  tabs = [],
  tabGroups = [],
  activeTabId = null,
  onTabClick = () => {},
  onTabClose = () => {},
  onTabPin = () => {},
  onTabMute = () => {},
  onTabReorder,
  onTabContextMenu,
  onToggleGroupCollapse,
  onNewTab = () => {},
  verticalTabs = false,
  language = 'ru',
  onRefreshProfiles,
}) => {
  const [searchQuery, setSearchQuery] = useState('');
  const [pageSize, setPageSize] = useState(80);
  useEffect(() => setPageSize(80), [searchQuery, activePanel]);
  const [downloads, setDownloads] = useState<DownloadItem[]>([]);
  const [userscripts, setUserscripts] = useState<Userscript[]>([]);
  const [creatingProfile, setCreatingProfile] = useState(false);
  const [newProfileName, setNewProfileName] = useState('');
  const [editingScript, setEditingScript] = useState<Userscript | null>(null);
  const [scriptName, setScriptName] = useState('');
  const [scriptMatches, setScriptMatches] = useState('*://*/*');
  const [scriptCode, setScriptCode] = useState('');
  const [addingScript, setAddingScript] = useState(false);

  useEffect(() => {
    invoke<DownloadItem[]>('list_downloads')
      .then(setDownloads)
      .catch(() => {});
    invoke<Userscript[]>('list_userscripts')
      .then(setUserscripts)
      .catch(() => {});

    let unlistenDl: UnlistenFn | null = null;
    listen<DownloadItem>('download-updated', ev => {
      if (!ev.payload) return;
      setDownloads(prev => {
        const rest = prev.filter(d => d.id !== ev.payload.id);
        return [ev.payload, ...rest];
      });
    }).then(fn => {
      unlistenDl = fn;
    });

    return () => {
      if (unlistenDl) unlistenDl();
    };
  }, [activePanel]);

  const handleCreateProfile = async () => {
    const trimmed = newProfileName.trim();
    if (!trimmed) return;
    try {
      await invoke('create_profile', { name: trimmed });
      setNewProfileName('');
      setCreatingProfile(false);
      await onRefreshProfiles?.();
    } catch {
      // ignore
    }
  };

  const handleSwitchProfile = switchProfile;

  const handleDeleteProfile = async (id: string) => {
    try {
      await invoke('delete_profile', { id });
      await onRefreshProfiles?.();
    } catch {
      // ignore
    }
  };

  const handleSaveUserscript = async () => {
    if (!scriptName.trim() || !scriptCode.trim()) return;
    try {
      const payload: Userscript = {
        id: editingScript?.id || '',
        name: scriptName.trim(),
        matches: scriptMatches
          .split(',')
          .map(s => s.trim())
          .filter(Boolean),
        enabled: editingScript ? editingScript.enabled : true,
        code: scriptCode,
        run_at: editingScript?.run_at || 'document-end',
        created_at: editingScript?.created_at || Date.now(),
      };
      await invoke('save_userscript', { script: payload });
      const updated = await invoke<Userscript[]>('list_userscripts');
      setUserscripts(updated);
      setAddingScript(false);
      setEditingScript(null);
      setScriptName('');
      setScriptMatches('*://*/*');
      setScriptCode('');
    } catch {
      // ignore
    }
  };

  const panels = [
    { id: 'tabs', label: tr(language, 'tabs'), icon: <Layers className="w-5 h-5" /> },
    { id: 'bookmarks', label: tr(language, 'bookmarks'), icon: <Bookmark className="w-5 h-5" /> },
    { id: 'history', label: tr(language, 'history'), icon: <History className="w-5 h-5" /> },
    { id: 'downloads', label: tr(language, 'downloads'), icon: <Download className="w-5 h-5" /> },
    { id: 'profiles', label: tr(language, 'profiles'), icon: <Users className="w-5 h-5" /> },
    { id: 'extensions', label: tr(language, 'extensions'), icon: <i className="fa-solid fa-puzzle-piece" /> },
  ];

  const filteredBookmarks = bookmarks.filter(b =>
    b.title.toLowerCase().includes(searchQuery.toLowerCase()) ||
    b.url.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const filteredHistory = activePanel !== 'history' ? [] : history.filter(h =>
    h.title.toLowerCase().includes(searchQuery.toLowerCase()) ||
    h.url.toLowerCase().includes(searchQuery.toLowerCase())
  );

  if (verticalTabs) {
    return (
      <div className="sidebar sidebar-vertical-tabs">
        <TabBar
          tabs={tabs}
          activeTabId={activeTabId}
          onTabClick={onTabClick}
          onTabClose={onTabClose}
          onTabPin={onTabPin}
          onTabMute={onTabMute}
          onTabReorder={onTabReorder}
          onTabContextMenu={onTabContextMenu}
          onNewTab={onNewTab}
          incognito={false}
          vertical
        />
      </div>
    );
  }

  return (
    <div className="sidebar">
      <div className="sidebar-header">
        <div className="sidebar-tabs">
          {panels.map(panel => (
            <button
              key={panel.id}
              className={clsx('sidebar-tab', activePanel === panel.id && 'active')}
              onClick={() => onPanelChange(panel.id)}
              title={panel.label}
            >
              {panel.icon}
            </button>
          ))}
        </div>
        <button className="sidebar-close" onClick={() => (onClose ? onClose() : onPanelChange(''))} title="Закрыть панель">
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="sidebar-search">
        <Search className="w-4 h-4 text-muted" />
        <input
          type="text"
          placeholder={
            activePanel === 'bookmarks'
              ? 'Поиск в закладках...'
              : activePanel === 'history'
              ? 'Поиск в истории...'
              : activePanel === 'tabs'
              ? 'Поиск по вкладкам...'
              : 'Поиск...'
          }
          value={searchQuery}
          onChange={e => setSearchQuery(e.target.value)}
          className="sidebar-search-input"
        />
      </div>

      <div className="sidebar-content">
        {activePanel === 'tabs' && (
          <TabBar
            tabs={tabs}
            tabGroups={tabGroups}
            activeTabId={activeTabId}
            onTabClick={onTabClick}
            onTabClose={onTabClose}
            onTabPin={onTabPin}
            onTabMute={onTabMute}
            onTabReorder={onTabReorder}
            onTabContextMenu={onTabContextMenu}
            onToggleGroupCollapse={onToggleGroupCollapse}
            onNewTab={onNewTab}
            incognito={false}
            vertical
          />
        )}

        {activePanel === 'bookmarks' && (
          <BookmarksPanel
            bookmarks={filteredBookmarks}
            onAddBookmark={onAddBookmark}
            onRemoveBookmark={onRemoveBookmark}
            onUpdateBookmark={onUpdateBookmark}
            onNavigate={onNavigate}
          />
        )}

        {activePanel === 'history' && (
          <div className="history-panel">
            {filteredHistory.length === 0 ? (
              <div className="history-empty">
                <Clock className="w-12 h-12 text-muted" />
                <h3>История пуста</h3>
                <p className="text-muted">Посещённые сайты появятся здесь</p>
              </div>
            ) : (
              <>
                <div className="history-header">
                  <span>Посещения ({filteredHistory.length})</span>
                  {onClearHistory && (
                    <button className="btn btn-secondary btn-xs" onClick={onClearHistory}>
                      Очистить
                    </button>
                  )}
                </div>
                <div className="history-list">
                  {filteredHistory.slice(0, pageSize).map(item => (
                    <button
                      key={item.id}
                      className="history-item"
                      onClick={() => onNavigate(item.url)}
                      title={item.url}
                    >
                      <div className="history-item-title">{item.title || item.url}</div>
                      <div className="history-item-meta">
                        <span className="truncate">{item.url}</span>
                        <span>{new Date(item.visitedAt).toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })}</span>
                      </div>
                    </button>
                  ))}
                  {filteredHistory.length > pageSize && (
                    <button className="btn btn-secondary" onClick={() => setPageSize(n => n + 80)}>Показать ещё</button>
                  )}
                </div>
              </>
            )}
          </div>
        )}

        {activePanel === 'downloads' && (
          <div className="downloads-panel">
            {downloads.length > 0 && (
              <div className="history-header">
                <span>{tr(language, 'downloads')} ({downloads.length})</span>
                <button
                  type="button"
                  className="btn btn-secondary btn-xs"
                  onClick={async () => {
                    await invoke('clear_completed_downloads');
                    setDownloads(prev => prev.filter(d => d.state === 'in_progress'));
                  }}
                >
                  {tr(language, 'clearCompleted')}
                </button>
              </div>
            )}
            {downloads.length === 0 ? (
              <div className="downloads-empty">
                <Download className="w-12 h-12 text-muted" />
                <h3>{tr(language, 'noDownloads')}</h3>
                <p className="text-muted">{tr(language, 'noDownloadsSub')}</p>
              </div>
            ) : (
              <div className="sidebar-cards-list">
                {downloads
                  .filter(d =>
                    d.filename.toLowerCase().includes(searchQuery.toLowerCase()) ||
                    d.url.toLowerCase().includes(searchQuery.toLowerCase())
                  )
                  .map(dl => (
                    <div key={dl.id} className="sidebar-card-item">
                      <div className="sidebar-card-head">
                        <strong className="truncate">{dl.filename}</strong>
                        <span className={clsx('sidebar-state-pill', `state-${dl.state}`)}>
                          {dl.state === 'completed'
                            ? '✓'
                            : dl.state === 'in_progress'
                              ? '…'
                              : '!'}
                        </span>
                      </div>
                      <div className="sidebar-card-sub truncate">{dl.url}</div>
                      <div className="sidebar-card-actions">
                        {dl.total_bytes > 0 && (
                          <span className="text-xs text-muted">
                            {(dl.total_bytes / (1024 * 1024)).toFixed(2)} MB
                          </span>
                        )}
                        <div className="flex gap-1 ml-auto">
                          <button
                            type="button"
                            className="btn btn-secondary btn-xs"
                            onClick={() => invoke('reveal_download', { path: dl.path })}
                            title={tr(language, 'showInFolder')}
                          >
                            <FolderOpen className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            className="btn btn-secondary btn-xs"
                            onClick={async () => {
                              await invoke('remove_download', { id: dl.id });
                              setDownloads(prev => prev.filter(x => x.id !== dl.id));
                            }}
                            title="Удалить"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                    </div>
                  ))}
              </div>
            )}
          </div>
        )}

        {activePanel === 'profiles' && (
          <div className="profiles-panel">
            <div className="profiles-header">
              <h3>{tr(language, 'profiles')}</h3>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => setCreatingProfile(p => !p)}
              >
                <Plus className="w-4 h-4 mr-1" />
                {tr(language, 'addProfile')}
              </button>
            </div>
            {creatingProfile && (
              <div className="sidebar-inline-form">
                <input
                  type="text"
                  className="input"
                  placeholder="Название профиля..."
                  value={newProfileName}
                  onChange={e => setNewProfileName(e.target.value)}
                  onKeyDown={e => {
                    if (e.key === 'Enter') handleCreateProfile();
                  }}
                />
                <div className="flex gap-2">
                  <button
                    type="button"
                    className="btn btn-primary btn-xs"
                    onClick={handleCreateProfile}
                  >
                    Создать
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-xs"
                    onClick={() => setCreatingProfile(false)}
                  >
                    {tr(language, 'cancel')}
                  </button>
                </div>
              </div>
            )}
            <div className="profiles-list">
              {profiles.map(profile => {
                const isActive = activeProfile?.id === profile.id;
                return (
                  <div
                    key={profile.id}
                    className={clsx('profile-card', isActive && 'active')}
                  >
                    <div className="profile-avatar">
                      {profile.incognito ? <ShieldOff className="w-6 h-6" /> : <Users className="w-6 h-6" />}
                    </div>
                    <div className="profile-info">
                      <div className="profile-name">
                        {profile.name}{' '}
                        {isActive && (
                          <span className="sidebar-state-pill state-completed">
                            {tr(language, 'activeProfile')}
                          </span>
                        )}
                      </div>
                      <div className="profile-meta">
                        {profile.incognito ? 'Инкогнито' : 'Обычный'} • {profile.is_default ? 'Основной' : 'Пользовательский'}
                      </div>
                    </div>
                    <div className="profile-actions flex gap-1">
                      {!isActive && (
                        <button
                          type="button"
                          className="btn btn-secondary btn-xs"
                          onClick={() => handleSwitchProfile(profile.id)}
                          title={tr(language, 'switchProfile')}
                        >
                          <CheckCircle className="w-3.5 h-3.5" />
                        </button>
                      )}
                      {!profile.is_default && !isActive && (
                        <button
                          type="button"
                          className="profile-action-btn"
                          onClick={() => handleDeleteProfile(profile.id)}
                          title={tr(language, 'deleteProfile')}
                        >
                          <Trash2 className="w-4 h-4" />
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {activePanel === 'extensions' && (
          <div className="extensions-panel">
            <div className="profiles-header">
              <h3>{tr(language, 'extensions')}</h3>
              <div className="flex gap-1.5">
                {onOpenSettings && (
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => onOpenSettings('extensions')}
                    title="Установить .zip / .crx или из Chrome/Edge/Opera"
                  >
                    <i className="fa-solid fa-puzzle-piece mr-1" aria-hidden="true" />
                    Магазин
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={() => {
                    setEditingScript(null);
                    setScriptName('');
                    setScriptMatches('*://*/*');
                    setScriptCode("console.log('Avello script active on', location.href);");
                    setAddingScript(s => !s);
                  }}
                >
                  <Plus className="w-4 h-4 mr-1" />
                  {tr(language, 'addUserscript')}
                </button>
              </div>
            </div>

            {addingScript && (
              <div className="sidebar-inline-form">
                <input
                  type="text"
                  className="input"
                  value={scriptName}
                  onChange={e => setScriptName(e.target.value)}
                  placeholder="Название (напр. Dark GitHub)..."
                />
                <input
                  type="text"
                  className="input"
                  value={scriptMatches}
                  onChange={e => setScriptMatches(e.target.value)}
                  placeholder="Паттерны URL (*://*.github.com/*, *://*/*)"
                />
                <textarea
                  className="input"
                  rows={4}
                  value={scriptCode}
                  onChange={e => setScriptCode(e.target.value)}
                  placeholder="document.body.style.filter = 'contrast(1.03)';"
                />
                <div className="flex gap-2">
                  <button
                    type="button"
                    className="btn btn-primary btn-xs"
                    onClick={handleSaveUserscript}
                  >
                    {tr(language, 'saveScript')}
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-xs"
                    onClick={() => {
                      setAddingScript(false);
                      setEditingScript(null);
                    }}
                  >
                    {tr(language, 'cancel')}
                  </button>
                </div>
              </div>
            )}

            {userscripts.length === 0 && !addingScript ? (
              <div className="extensions-empty">
                <Code2 className="w-12 h-12 text-muted" />
                <h3>{tr(language, 'userscriptsEmpty')}</h3>
                <p className="text-muted">{tr(language, 'userscriptsEmptySub')}</p>
              </div>
            ) : (
              <div className="sidebar-cards-list">
                {userscripts.map(sc => (
                  <div key={sc.id} className="sidebar-card-item">
                    <div className="sidebar-card-head">
                      <strong className="truncate">{sc.name}</strong>
                      <input
                        type="checkbox"
                        checked={sc.enabled}
                        onChange={async e => {
                          await invoke('toggle_userscript', {
                            id: sc.id,
                            enabled: e.target.checked,
                          });
                          setUserscripts(prev =>
                            prev.map(x => (x.id === sc.id ? { ...x, enabled: e.target.checked } : x))
                          );
                        }}
                      />
                    </div>
                    <div className="sidebar-card-sub truncate">
                      {sc.matches.join(', ')}
                    </div>
                    <div className="sidebar-card-actions">
                      <button
                        type="button"
                        className="btn btn-secondary btn-xs"
                        onClick={() => {
                          setEditingScript(sc);
                          setScriptName(sc.name);
                          setScriptMatches(sc.matches.join(', '));
                          setScriptCode(sc.code);
                          setAddingScript(true);
                        }}
                      >
                        Изменить
                      </button>
                      <button
                        type="button"
                        className="btn btn-secondary btn-xs"
                        onClick={async () => {
                          await invoke('delete_userscript', { id: sc.id });
                          setUserscripts(prev => prev.filter(x => x.id !== sc.id));
                        }}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>

      <div className="sidebar-footer">
        <button className="sidebar-footer-btn" onClick={() => (onOpenSettings ? onOpenSettings() : onPanelChange('settings'))}>
          <Settings className="w-4 h-4" />
          <span>{tr(language, 'settings')}</span>
        </button>
      </div>
    </div>
  );
};

export default Sidebar;
