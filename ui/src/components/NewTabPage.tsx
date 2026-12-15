// ============================================================================
// New Tab Page Component
// Beautiful new tab page with speed dial, search, and quick links
// ============================================================================

import React, { useState, useEffect } from 'react';
import {
  Star,
  TrendingUp,
  Plus,
  X,
  Edit2,
  Trash2,
  ExternalLink,
} from 'lucide-react';
import { AvelloLogo } from './AvelloLogo';
import { pickDisplayFavicon, usePrivacyFavicons } from '../utils/favicon';
import { speedDialKey } from '../hooks/useLibrary';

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

interface NewTabPageProps {
  config: any;
  bookmarks: BookmarkItem[];
  privateTab?: boolean;
  onNavigate: (url: string) => void;
  onAddBookmark: (bookmark: BookmarkItem) => void;
  onOpenCustomize?: () => void;
  onOpenSidebarPanel?: (panel: string) => void;
  onOpenSettings?: (section?: string) => void;
  visionMode?: boolean;
  onToggleVisionMode?: () => void;
}

interface SpeedDialSite {
  id: string;
  title: string;
  url: string;
  favicon?: string;
  color?: string;
}

const DEFAULT_SPEED_DIAL: SpeedDialSite[] = [
  { id: '1', title: 'Google', url: 'https://www.google.com', color: '#4285f4' },
  { id: '2', title: 'YouTube', url: 'https://www.youtube.com', color: '#ef4444' },
  { id: '3', title: 'Wikipedia', url: 'https://www.wikipedia.org', color: '#64748b' },
  { id: '4', title: 'GitHub', url: 'https://github.com', color: '#334155' },
  { id: '5', title: 'DuckDuckGo', url: 'https://duckduckgo.com', color: '#de5833' },
  { id: '6', title: 'MDN Docs', url: 'https://developer.mozilla.org', color: '#0ea5e9' },
];

function getGreeting(hour: number): string {
  if (hour >= 5 && hour < 12) return 'Доброе утро';
  if (hour >= 12 && hour < 18) return 'Добрый день';
  if (hour >= 18 && hour < 23) return 'Добрый вечер';
  return 'Доброй ночи';
}

export const NewTabPage: React.FC<NewTabPageProps> = ({
  config,
  bookmarks,
  privateTab = false,
  onNavigate,
  onAddBookmark: _onAddBookmark,
  onOpenCustomize,
  onOpenSidebarPanel,
  onOpenSettings,
  visionMode = false,
  onToggleVisionMode,
}) => {
  const [searchQuery, setSearchQuery] = useState('');
  const [now, setNow] = useState(() => new Date());
  const [speedDialSites, setSpeedDialSites] = useState<SpeedDialSite[]>(() => {
    try {
      const saved = localStorage.getItem(speedDialKey());
      return saved ? JSON.parse(saved) : DEFAULT_SPEED_DIAL;
    } catch {
      return DEFAULT_SPEED_DIAL;
    }
  });
  const [editingSite, setEditingSite] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState('');
  const [editUrl, setEditUrl] = useState('');
  const [editColor, setEditColor] = useState('#3b82f6');

  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 15000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem(speedDialKey(), JSON.stringify(speedDialSites));
    } catch {
      // ignore storage errors
    }
  }, [speedDialSites]);

  const handleSearch = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = searchQuery.trim();
    if (!trimmed) return;
    if (trimmed.includes('://') || (trimmed.includes('.') && !trimmed.includes(' '))) {
      onNavigate(trimmed);
      return;
    }
    const searchEngine = config.advanced.search_engine || 'google';
    const searchUrls: Record<string, string> = {
      duckduckgo: 'https://duckduckgo.com/?q=',
      google: 'https://www.google.com/search?q=',
      bing: 'https://www.bing.com/search?q=',
      brave: 'https://search.brave.com/search?q=',
      startpage: 'https://www.startpage.com/sp/search?query=',
    };
    const searchUrl = searchUrls[searchEngine] || searchUrls.google;
    onNavigate(`${searchUrl}${encodeURIComponent(trimmed)}`);
  };

  const faviconMap = usePrivacyFavicons([
    ...speedDialSites.map(s => s.url),
    ...bookmarks.slice(0, 6).map(b => b.url),
  ], privateTab);

  const getFavicon = (url: string) =>
    pickDisplayFavicon(url, undefined, faviconMap, 64);

  const handleEditSite = (site: SpeedDialSite) => {
    setEditingSite(site.id);
    setEditTitle(site.title);
    setEditUrl(site.url);
    setEditColor(site.color || '#3b82f6');
  };

  const handleSaveEdit = () => {
    if (editingSite) {
      const normalizedUrl =
        editUrl.trim().includes('://') ? editUrl.trim() : `https://${editUrl.trim()}`;
      setSpeedDialSites(prev =>
        prev.map(site =>
          site.id === editingSite
            ? { ...site, title: editTitle.trim() || site.title, url: normalizedUrl, color: editColor }
            : site
        )
      );
      setEditingSite(null);
    }
  };

  const handleDeleteSite = (id: string) => {
    setSpeedDialSites(prev => prev.filter(site => site.id !== id));
  };

  const handleAddSite = () => {
    const newSite: SpeedDialSite = {
      id: crypto.randomUUID(),
      title: 'Новый сайт',
      url: 'https://example.com',
      color: '#3b82f6',
    };
    setSpeedDialSites(prev => [...prev, newSite]);
    handleEditSite(newSite);
  };

  const bgValue: string | undefined = config.theme.background_image;
  const isGradient =
    bgValue?.startsWith('linear-gradient') || bgValue?.startsWith('radial-gradient');
  const timeStr = now.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' });
  const dateStr = now.toLocaleDateString('ru-RU', {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
  });

  return (
    <div className="new-tab-shell">
      {/* Pinned Background (stays full-screen when content scrolls) */}
      {bgValue && (
        <div
          className="new-tab-background"
          style={{
            backgroundImage: isGradient ? bgValue : `url("${bgValue}")`,
            opacity: config.theme.background_opacity ?? 0.2,
            filter: `blur(${config.theme.background_blur ?? 0}px)`,
          }}
        />
      )}

      <div className="new-tab-page">
        <div className="new-tab-top-actions">
          {onToggleVisionMode && (
            <button
              className="btn btn-secondary btn-sm ntp-customize-btn"
              onClick={onToggleVisionMode}
            >
              <i className="fa-solid fa-glasses mr-1" aria-hidden="true" />
              {visionMode ? 'Классический стиль' : 'Стиль Vision Pro'}
            </button>
          )}
          <button className="btn btn-secondary btn-sm ntp-customize-btn" onClick={onOpenCustomize}>
            <i className="fa-solid fa-wand-magic-sparkles mr-1" aria-hidden="true" />
            Настроить оформление
          </button>
        </div>

        <div className="new-tab-content">
          {/* Avello Brand + Clock & Greeting */}
          <div className="new-tab-header">
            <div className="avello-hero-brand">
              <AvelloLogo size={54} className="avello-hero-logo" />
              <span className="avello-hero-wordmark">Avello</span>
            </div>
            <div className="new-tab-clock">{timeStr}</div>
            <h1 className="new-tab-title">{getGreeting(now.getHours())}</h1>
            <p className="new-tab-subtitle">{dateStr}</p>
          </div>

        {/* Search Bar */}
        <form className="new-tab-search" onSubmit={handleSearch}>
          <div className="search-input-wrapper">
            <i className="fa-solid fa-magnifying-glass search-icon" aria-hidden="true" />
            <input
              type="text"
              className="search-input"
              placeholder="Поиск в интернете или введите адрес сайта..."
              value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)}
              autoFocus
            />
            <button type="submit" className="search-submit" title="Найти">
              <i className="fa-solid fa-arrow-right" aria-hidden="true" />
            </button>
          </div>
        </form>

        {/* Speed Dial */}
        <div className="speed-dial-section">
          <div className="speed-dial-header">
            <h2 className="speed-dial-title">
              <Star className="w-5 h-5 text-accent" />
              Быстрый доступ
            </h2>
            <button className="speed-dial-add" onClick={handleAddSite} title="Добавить сайт">
              <Plus className="w-5 h-5" />
            </button>
          </div>

          <div className="speed-dial-grid">
            {speedDialSites.map(site => {
              let host = site.url;
              try {
                host = new URL(site.url).hostname;
              } catch {
                // keep raw
              }
              return (
                <div key={site.id} className="speed-dial-item">
                  <button
                    className="speed-dial-card"
                    onClick={() => onNavigate(site.url)}
                    style={{ borderColor: site.color }}
                  >
                    <div className="speed-dial-favicon" style={{ backgroundColor: site.color }}>
                      <img
                        src={getFavicon(site.url) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect fill="%23666" width="64" height="64" rx="8"/></svg>'}
                        alt={site.title}
                        onError={e => {
                          e.currentTarget.src = 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect fill="%23666" width="64" height="64" rx="8"/></svg>';
                        }}
                      />
                    </div>
                    <div className="speed-dial-info">
                      <div className="speed-dial-title">{site.title}</div>
                      <div className="speed-dial-url">{host}</div>
                    </div>
                  </button>
                  <div className="speed-dial-actions">
                    <button
                      className="speed-dial-action"
                      onClick={() => handleEditSite(site)}
                      title="Изменить"
                    >
                      <Edit2 className="w-3 h-3" />
                    </button>
                    <button
                      className="speed-dial-action"
                      onClick={() => handleDeleteSite(site.id)}
                      title="Удалить"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Quick Links */}
        <div className="quick-links-section">
          <h2 className="quick-links-title">
            <TrendingUp className="w-5 h-5 text-accent" />
            Панели браузера
          </h2>
          <div className="quick-links-grid">
            <button className="quick-link-card" onClick={() => onOpenSidebarPanel?.('bookmarks')}>
              <i className="fa-solid fa-bookmark text-accent fa-lg" aria-hidden="true" />
              <span>Закладки</span>
            </button>
            <button className="quick-link-card" onClick={() => onOpenSidebarPanel?.('history')}>
              <i className="fa-solid fa-clock-rotate-left text-accent fa-lg" aria-hidden="true" />
              <span>История</span>
            </button>
            <button className="quick-link-card" onClick={() => onOpenSettings?.('extensions')}>
              <i className="fa-solid fa-puzzle-piece text-accent fa-lg" aria-hidden="true" />
              <span>Плагины</span>
            </button>
            <button className="quick-link-card" onClick={() => onOpenSettings?.('import_export')}>
              <i className="fa-solid fa-key text-accent fa-lg" aria-hidden="true" />
              <span>Импорт и пароли</span>
            </button>
            <button className="quick-link-card" onClick={onOpenCustomize}>
              <i className="fa-solid fa-wand-magic-sparkles text-accent fa-lg" aria-hidden="true" />
              <span>Темы VisionOS</span>
            </button>
            <button className="quick-link-card" onClick={() => onOpenSettings?.('appearance')}>
              <i className="fa-solid fa-gear text-accent fa-lg" aria-hidden="true" />
              <span>Настройки</span>
            </button>
          </div>
        </div>

        {/* Recent Bookmarks */}
        {bookmarks.length > 0 && (
          <div className="recent-bookmarks-section">
            <h2 className="recent-bookmarks-title">
              <i className="fa-solid fa-bookmark text-accent" aria-hidden="true" />
              Закладки
            </h2>
            <div className="recent-bookmarks-list">
              {bookmarks.slice(0, 6).map(bookmark => (
                <button
                  key={bookmark.id}
                  className="recent-bookmark-item"
                  onClick={() => onNavigate(bookmark.url)}
                >
                  <img
                    className="recent-bookmark-favicon"
                    src={getFavicon(bookmark.url) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>'}
                    alt=""
                  />
                  <div className="recent-bookmark-info">
                    <div className="recent-bookmark-title">{bookmark.title}</div>
                    <div className="recent-bookmark-url">{bookmark.url}</div>
                  </div>
                  <ExternalLink className="w-4 h-4 text-muted" />
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Edit Site Modal */}
      {editingSite && (
        <div className="modal-overlay" onClick={() => setEditingSite(null)}>
          <div className="modal" onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h3 className="modal-title">Редактировать карточку</h3>
              <button className="modal-close" onClick={() => setEditingSite(null)}>
                <X className="w-5 h-5" />
              </button>
            </div>
            <div className="modal-content">
              <div className="form-group">
                <label>Название</label>
                <input
                  type="text"
                  className="input"
                  value={editTitle}
                  onChange={e => setEditTitle(e.target.value)}
                  placeholder="Название сайта"
                />
              </div>
              <div className="form-group">
                <label>URL</label>
                <input
                  type="text"
                  className="input"
                  value={editUrl}
                  onChange={e => setEditUrl(e.target.value)}
                  placeholder="https://example.com"
                />
              </div>
              <div className="form-group">
                <label>Цвет акцента</label>
                <input
                  type="color"
                  value={editColor}
                  onChange={e => setEditColor(e.target.value)}
                />
              </div>
            </div>
            <div className="modal-footer">
              <button className="btn btn-secondary" onClick={() => setEditingSite(null)}>
                Отмена
              </button>
              <button className="btn btn-primary" onClick={handleSaveEdit}>
                Сохранить
              </button>
            </div>
          </div>
        </div>
      )}
      </div>
    </div>
  );
};

export default NewTabPage;
