// ============================================================================
// Sidebar Component
// Beautiful sidebar with bookmarks, history, downloads, and vertical tabs
// ============================================================================

import React, { useState } from 'react';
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
} from 'lucide-react';
import clsx from 'clsx';
import { BookmarksPanel } from './BookmarksPanel';
import { TabBar } from './TabBar';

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
  onOpenSettings?: () => void;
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
  activeTabId?: string | null;
  onTabClick?: (id: string) => void;
  onTabClose?: (id: string, e: React.MouseEvent) => void;
  onTabPin?: (id: string, e: React.MouseEvent) => void;
  onTabMute?: (id: string, e: React.MouseEvent) => void;
  onTabReorder?: (fromIndex: number, toIndex: number) => void;
  onTabContextMenu?: (tabId: string, e: React.MouseEvent) => void;
  onNewTab?: () => void;
  verticalTabs?: boolean;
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
  activeTabId = null,
  onTabClick = () => {},
  onTabClose = () => {},
  onTabPin = () => {},
  onTabMute = () => {},
  onTabReorder,
  onTabContextMenu,
  onNewTab = () => {},
  verticalTabs = false,
}) => {
  const [searchQuery, setSearchQuery] = useState('');

  const panels = [
    { id: 'tabs', label: 'Вкладки', icon: <Layers className="w-5 h-5" /> },
    { id: 'bookmarks', label: 'Закладки', icon: <Bookmark className="w-5 h-5" /> },
    { id: 'history', label: 'История', icon: <History className="w-5 h-5" /> },
    { id: 'downloads', label: 'Загрузки', icon: <Download className="w-5 h-5" /> },
    { id: 'profiles', label: 'Профили', icon: <Users className="w-5 h-5" /> },
    { id: 'extensions', label: 'Расширения', icon: <i className="fa-solid fa-puzzle-piece" /> },
  ];

  const filteredBookmarks = bookmarks.filter(b =>
    b.title.toLowerCase().includes(searchQuery.toLowerCase()) ||
    b.url.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const filteredHistory = history.filter(h =>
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
          placeholder={`Search ${activePanel}...`}
          value={searchQuery}
          onChange={e => setSearchQuery(e.target.value)}
          className="sidebar-search-input"
        />
      </div>

      <div className="sidebar-content">
        {activePanel === 'tabs' && (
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
                  {filteredHistory.map(item => (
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
                </div>
              </>
            )}
          </div>
        )}

        {activePanel === 'downloads' && (
          <div className="downloads-panel">
            <div className="downloads-empty">
              <Download className="w-12 h-12 text-muted" />
              <h3>No downloads yet</h3>
              <p className="text-muted">Your downloads will appear here</p>
            </div>
          </div>
        )}

        {activePanel === 'profiles' && (
          <div className="profiles-panel">
            <div className="profiles-header">
              <h3>Profiles</h3>
              <button className="btn btn-primary btn-sm" onClick={() => {
                // Add profile logic
              }}>
                <Plus className="w-4 h-4 mr-1" />
                Add Profile
              </button>
            </div>
            <div className="profiles-list">
              {profiles.map(profile => (
                <div
                  key={profile.id}
                  className={clsx('profile-card', activeProfile?.id === profile.id && 'active')}
                >
                  <div className="profile-avatar">
                    {profile.incognito ? <ShieldOff className="w-6 h-6" /> : <Users className="w-6 h-6" />}
                  </div>
                  <div className="profile-info">
                    <div className="profile-name">{profile.name}</div>
                    <div className="profile-meta">
                      {profile.incognito ? 'Incognito' : 'Regular'} • {profile.is_default ? 'Default' : 'Custom'}
                    </div>
                  </div>
                  <div className="profile-actions">
                    {!profile.is_default && (
                      <button className="profile-action-btn" title="Delete profile">
                        <Trash2 className="w-4 h-4" />
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {activePanel === 'extensions' && (
          <div className="extensions-panel">
            <div className="extensions-empty">
              <Layers className="w-12 h-12 text-muted" />
              <h3>No extensions installed</h3>
              <p className="text-muted">Install extensions to customize your browser</p>
            </div>
          </div>
        )}
      </div>

      <div className="sidebar-footer">
        <button className="sidebar-footer-btn" onClick={() => (onOpenSettings ? onOpenSettings() : onPanelChange('settings'))}>
          <Settings className="w-4 h-4" />
          <span>Настройки</span>
        </button>
      </div>
    </div>
  );
};

export default Sidebar;