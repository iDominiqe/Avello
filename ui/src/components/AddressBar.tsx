// ============================================================================
// Address Bar Component
// Beautiful, functional address bar with search suggestions and security info
// ============================================================================

import React, { useState, useEffect, useRef, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Search,
  Lock,
  Unlock,
  Wifi,
  Copy,
  X,
  Star,
  StarOff,
  Globe,
  Clock,
  Zap,
  Info,
  ExternalLink,
  BookOpen,
  Shield,
  ShieldCheck,
  KeyRound,
} from 'lucide-react';
import clsx from 'clsx';
import { SiteCredentialSummary } from '../types/browser';

interface Tab {
  id: string;
  url: string;
  title: string;
  loading: boolean;
}

interface BookmarkRef {
  id: string;
  title: string;
  url: string;
}

interface HistoryRef {
  id: string;
  title: string;
  url: string;
}

interface AddressBarProps {
  tab: Tab | null;
  onNavigate: (url: string) => void;
  onAddBookmark?: () => void;
  isBookmarked?: boolean;
  bookmarks?: BookmarkRef[];
  history?: HistoryRef[];
  onDropdownOpenChange?: (open: boolean) => void;
  readerModeActive?: boolean;
  onToggleReaderMode?: () => void;
  onReloadTab?: () => void;
  className?: string;
}

interface SiteShieldsSnapshot {
  enabled: boolean;
  blocked_total: number;
  blocked_tab: number;
  whitelisted: boolean;
  hostname: string;
  https_only: boolean;
  trackers_blocked: boolean;
  fingerprinting_blocked: boolean;
}

interface SearchSuggestion {
  id: string;
  type: 'url' | 'search' | 'bookmark' | 'history';
  title: string;
  url: string;
  favicon?: string;
  subtitle?: string;
}

export const AddressBar: React.FC<AddressBarProps> = ({
  tab,
  onNavigate,
  onAddBookmark,
  isBookmarked = false,
  bookmarks = [],
  history = [],
  onDropdownOpenChange,
  readerModeActive = false,
  onToggleReaderMode,
  onReloadTab,
  className,
}) => {
  const [inputValue, setInputValue] = useState('');
  const [focused, setFocused] = useState(false);
  const [suggestions, setSuggestions] = useState<SearchSuggestion[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(-1);
  const [shieldsOpen, setShieldsOpen] = useState(false);
  const [shieldsInfo, setShieldsInfo] = useState<SiteShieldsSnapshot | null>(null);
  const [autofillOpen, setAutofillOpen] = useState(false);
  const [siteCreds, setSiteCreds] = useState<SiteCredentialSummary[]>([]);
  const inputRef = useRef<HTMLInputElement>(null);
  const suggestionsRef = useRef<HTMLDivElement>(null);
  const shieldsRef = useRef<HTMLDivElement>(null);

  // Sync input with tab URL and fetch matching vault credential summaries
  useEffect(() => {
    if (tab && !focused) {
      const isNewTab = tab.url === 'about:newtab' || tab.url === 'about:blank';
      setInputValue(isNewTab ? '' : tab.url);
    }
    setShieldsOpen(false);
    setAutofillOpen(false);
    if (tab?.url && (tab.url.startsWith('https://') || tab.url.startsWith('http://'))) {
      invoke<SiteCredentialSummary[]>('get_credentials_summary_for_url', { url: tab.url })
        .then(setSiteCreds)
        .catch(() => setSiteCreds([]));
    } else {
      setSiteCreds([]);
    }
  }, [tab, focused]);

  // Notify parent when dropdown or popover visibility changes so native webview doesn't overlap it
  useEffect(() => {
    onDropdownOpenChange?.((focused && suggestions.length > 0) || shieldsOpen || autofillOpen);
  }, [focused, suggestions.length, shieldsOpen, autofillOpen, onDropdownOpenChange]);

  useEffect(() => {
    if (!shieldsOpen && !autofillOpen) return;
    const handleOutside = (e: MouseEvent) => {
      if (shieldsRef.current && !shieldsRef.current.contains(e.target as Node)) {
        setShieldsOpen(false);
        setAutofillOpen(false);
      }
    };
    window.addEventListener('mousedown', handleOutside);
    return () => window.removeEventListener('mousedown', handleOutside);
  }, [shieldsOpen, autofillOpen]);

  // Generate suggestions based on input
  useEffect(() => {
    if (!inputValue || !focused) {
      setSuggestions([]);
      return;
    }

    const q = inputValue.toLowerCase();
    const newSuggestions: SearchSuggestion[] = [];

    // Matching bookmarks
    bookmarks
      .filter(b => b.url && (b.title.toLowerCase().includes(q) || b.url.toLowerCase().includes(q)))
      .slice(0, 2)
      .forEach(b => {
        newSuggestions.push({
          id: `bm-${b.id}`,
          type: 'bookmark',
          title: b.title,
          url: b.url,
          subtitle: `Закладка • ${b.url}`,
        });
      });

    // Matching history
    history
      .filter(h => h.title.toLowerCase().includes(q) || h.url.toLowerCase().includes(q))
      .slice(0, 2)
      .forEach(h => {
        if (!newSuggestions.some(s => s.url === h.url)) {
          newSuggestions.push({
            id: `hist-${h.id}`,
            type: 'history',
            title: h.title || h.url,
            url: h.url,
            subtitle: `История • ${h.url}`,
          });
        }
      });

    // URL suggestions
    if (inputValue.includes('.') && !inputValue.includes(' ')) {
      newSuggestions.push({
        id: 'url-current',
        type: 'url',
        title: inputValue,
        url: inputValue.startsWith('http') ? inputValue : `https://${inputValue}`,
        favicon: undefined,
        subtitle: 'Перейти на сайт',
      });
    }

    // Search suggestions
    const searchEngines = [
      { id: 'google', name: 'Google', url: 'https://www.google.com/search?q=' },
      { id: 'duckduckgo', name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q=' },
      { id: 'bing', name: 'Bing', url: 'https://www.bing.com/search?q=' },
    ];

    searchEngines.forEach(engine => {
      newSuggestions.push({
        id: `search-${engine.id}`,
        type: 'search',
        title: `${inputValue} — ${engine.name}`,
        url: `${engine.url}${encodeURIComponent(inputValue)}`,
        favicon: undefined,
        subtitle: `Искать в ${engine.name}`,
      });
    });

    setSuggestions(newSuggestions.slice(0, 6));
    setSelectedIndex(-1);
  }, [inputValue, focused, bookmarks, history]);

  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (selectedIndex >= 0 && suggestions[selectedIndex]) {
        onNavigate(suggestions[selectedIndex].url);
      } else {
        onNavigate(inputValue);
      }
      inputRef.current?.blur();
    } else if (e.key === 'Escape') {
      const isNewTab = tab?.url === 'about:newtab' || tab?.url === 'about:blank';
      setInputValue(isNewTab ? '' : (tab?.url || ''));
      setSuggestions([]);
      inputRef.current?.blur();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex(prev => Math.min(prev + 1, suggestions.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex(prev => Math.max(prev - 1, -1));
    }
  }, [inputValue, suggestions, selectedIndex, tab, onNavigate]);

  const handleFocus = () => {
    setFocused(true);
    inputRef.current?.select();
  };

  const handleBlur = () => {
    // Delay to allow clicking on suggestions
    setTimeout(() => {
      setFocused(false);
      setSuggestions([]);
    }, 200);
  };

  const handleSuggestionClick = (suggestion: SearchSuggestion) => {
    onNavigate(suggestion.url);
    setInputValue(suggestion.url);
    setSuggestions([]);
    inputRef.current?.blur();
  };

  const isSecure = tab?.url.startsWith('https://');
  const isLocal = tab?.url.startsWith('http://localhost') || tab?.url.startsWith('http://127.0.0.1');
  const isInternal = tab?.url.startsWith('about:') || tab?.url.startsWith('browser:');

  const getSuggestionIcon = (type: SearchSuggestion['type']) => {
    switch (type) {
      case 'url':
        return <Globe className="w-4 h-4 text-accent" />;
      case 'search':
        return <Search className="w-4 h-4 text-accent" />;
      case 'bookmark':
        return <Star className="w-4 h-4 text-warning" />;
      case 'history':
        return <Clock className="w-4 h-4 text-muted" />;
      default:
        return <Zap className="w-4 h-4 text-accent" />;
    }
  };

  const handleOpenShieldsPopover = async () => {
    if (!tab || isInternal) return;
    const nextOpen = !shieldsOpen;
    setShieldsOpen(nextOpen);
    if (nextOpen) {
      try {
        const info = await invoke<SiteShieldsSnapshot>('get_site_shields', {
          tabId: tab.id,
          url: tab.url,
        });
        setShieldsInfo(info);
      } catch {
        setShieldsInfo(null);
      }
    }
  };

  const handleToggleSiteWhitelist = async () => {
    if (!shieldsInfo?.hostname || !tab) return;
    try {
      await invoke('toggle_adblock_whitelist', { host: shieldsInfo.hostname });
      const updated = await invoke<SiteShieldsSnapshot>('get_site_shields', {
        tabId: tab.id,
        url: tab.url,
      });
      setShieldsInfo(updated);
      onReloadTab?.();
    } catch {
      // ignore
    }
  };

  return (
    <div className={clsx('address-bar-wrapper', className)} ref={shieldsRef}>
      <div className={clsx('address-bar', focused && 'focused', tab?.loading && 'loading')}>
        {/* Security / Avello Shields Button */}
        <button
          type="button"
          className="address-bar-icon security-icon"
          onClick={handleOpenShieldsPopover}
          title={
            isInternal
              ? 'Внутренняя страница Avello'
              : isSecure
                ? 'Защищённое HTTPS-соединение и Щиты Avello'
                : isLocal
                  ? 'Локальное соединение и Щиты Avello'
                  : 'Небезопасный HTTP — нажмите для настройки защиты'
          }
          aria-label={isSecure ? 'Secure connection and site shields' : 'Site info and shields'}
        >
          {isSecure ? (
            <Lock className="w-4 h-4 text-success" />
          ) : isLocal ? (
            <Wifi className="w-4 h-4 text-info" />
          ) : isInternal ? (
            <Info className="w-4 h-4 text-accent" />
          ) : (
            <Unlock className="w-4 h-4 text-warning" />
          )}
        </button>

        {/* Input */}
        <input
          ref={inputRef}
          className="address-bar-input"
          type="text"
          value={inputValue}
          onChange={e => setInputValue(e.target.value)}
          onKeyDown={handleKeyDown}
          onFocus={handleFocus}
          onBlur={handleBlur}
          placeholder="Введите адрес сайта или поисковый запрос..."
          aria-label="Адресная строка и поиск"
          spellCheck={false}
          autoComplete="off"
        />

        {/* Loading Indicator */}
        {tab?.loading && (
          <div className="address-bar-icon">
            <span className="tab-spinner-ring" aria-hidden="true" />
          </div>
        )}

        {/* Site Saved Passwords Autofill Trigger */}
        {!isInternal && siteCreds.length > 0 && (
          <button
            type="button"
            className="address-bar-autofill-btn"
            onClick={() => {
              setShieldsOpen(false);
              setAutofillOpen(v => !v);
            }}
            title={`Автозаполнение Avello Vault (логинов: ${siteCreds.length})`}
            aria-label="Автозаполнение паролей"
          >
            <KeyRound className="w-3.5 h-3.5" />
            <span>{siteCreds.length}</span>
          </button>
        )}

        {/* Reader Mode Button */}
        {!isInternal && onToggleReaderMode && (
          <button
            type="button"
            className={clsx('address-bar-icon', readerModeActive && 'text-accent active')}
            onClick={onToggleReaderMode}
            title="Режим чтения (Alt+R)"
            aria-label="Переключить режим чтения"
          >
            <BookOpen className="w-4 h-4" />
          </button>
        )}

        {/* Bookmark Star */}
        {!isInternal && (
          <button
            className={clsx('address-bar-icon', isBookmarked && 'bookmarked')}
            onClick={onAddBookmark}
            title={isBookmarked ? 'Редактировать закладку' : 'Добавить в закладки'}
            aria-label={isBookmarked ? 'Редактировать закладку' : 'Добавить в закладки'}
          >
            {isBookmarked ? (
              <Star className="w-4 h-4 text-warning fill-warning" />
            ) : (
              <StarOff className="w-4 h-4" />
            )}
          </button>
        )}

        {/* Copy URL Button */}
        {!tab?.loading && !isInternal && (
          <button
            className="address-bar-icon"
            onClick={() => {
              if (tab?.url) {
                navigator.clipboard.writeText(tab.url);
              }
            }}
            title="Копировать ссылку"
            aria-label="Копировать ссылку"
          >
            <Copy className="w-4 h-4" />
          </button>
        )}

        {/* Clear Button */}
        {focused && inputValue && (
          <button
            className="address-bar-icon"
            onClick={() => {
              setInputValue('');
              inputRef.current?.focus();
            }}
            title="Очистить поле"
            aria-label="Очистить поле"
          >
            <X className="w-4 h-4" />
          </button>
        )}
      </div>

      {/* Search Suggestions Dropdown */}
      {focused && suggestions.length > 0 && (
        <div className="search-suggestions" ref={suggestionsRef}>
          {suggestions.map((suggestion, index) => (
            <button
              key={suggestion.id}
              className={clsx('suggestion-item', index === selectedIndex && 'selected')}
              onClick={() => handleSuggestionClick(suggestion)}
              onMouseEnter={() => setSelectedIndex(index)}
            >
              <span className="suggestion-icon">{getSuggestionIcon(suggestion.type)}</span>
              <div className="suggestion-content">
                <div className="suggestion-title">{suggestion.title}</div>
                {suggestion.subtitle && (
                  <div className="suggestion-subtitle">{suggestion.subtitle}</div>
                )}
              </div>
              {suggestion.type === 'url' && (
                <ExternalLink className="w-4 h-4 text-muted ml-auto" />
              )}
            </button>
          ))}
        </div>
      )}

      {/* Site Password Autofill Popover */}
      {autofillOpen && tab && siteCreds.length > 0 && (
        <div className="autofill-popover" role="dialog" aria-label="Автозаполнение паролей">
          <div className="privacy-section-header" style={{ marginBottom: 4 }}>
            <span className="vision-card-title" style={{ fontSize: '0.82rem' }}>
              <KeyRound className="w-3.5 h-3.5 text-success" />
              <span>Автозаполнение ({siteCreds.length})</span>
            </span>
          </div>
          {siteCreds.map((cred, idx) => (
            <button
              key={cred.id}
              type="button"
              className="autofill-cred-row"
              onClick={async () => {
                await invoke('trigger_tab_autofill', {
                  tabId: tab.id,
                  url: tab.url,
                  index: idx,
                }).catch(() => {});
                setAutofillOpen(false);
              }}
            >
              <div style={{ minWidth: 0 }}>
                <div className="text-sm font-semibold truncate">{cred.username || '(без логина)'}</div>
                <div className="text-xs text-muted truncate">{cred.name || cred.origin_url}</div>
              </div>
              <span className="vision-tag-pill is-accent">Вставить</span>
            </button>
          ))}
        </div>
      )}

      {/* Site Security & Avello Shields Popover */}
      {shieldsOpen && tab && !isInternal && (
        <div className="shields-popover" role="dialog" aria-label="Щиты Avello">
          <div className="shields-popover-header">
            <div className="shields-popover-host">
              {shieldsInfo && !shieldsInfo.whitelisted ? (
                <ShieldCheck className="w-5 h-5 text-success" />
              ) : (
                <Shield className="w-5 h-5 text-warning" />
              )}
              <div>
                <div className="shields-host-name">{shieldsInfo?.hostname || tab.title}</div>
                <div className="shields-conn-badge">
                  {isSecure ? '🔒 HTTPS зашифровано' : isLocal ? '🖥 Локальный узел' : '⚠ Незащищённый HTTP'}
                </div>
              </div>
            </div>
          </div>

          {shieldsInfo && (
            <div className="shields-popover-body">
              <div className="shields-stat-row">
                <span>Заблокировано на вкладке</span>
                <strong>{shieldsInfo.blocked_tab}</strong>
              </div>
              <div className="shields-stat-row">
                <span>Всего за сессию</span>
                <strong>{shieldsInfo.blocked_total}</strong>
              </div>
              <div className="shields-flags">
                <span className={clsx('shield-chip', shieldsInfo.trackers_blocked && 'on')}>
                  Трекеры {shieldsInfo.trackers_blocked ? 'ON' : 'OFF'}
                </span>
                <span className={clsx('shield-chip', shieldsInfo.fingerprinting_blocked && 'on')}>
                  Фингерпринт {shieldsInfo.fingerprinting_blocked ? 'ON' : 'OFF'}
                </span>
                <span className={clsx('shield-chip', shieldsInfo.https_only && 'on')}>
                  HTTPS-Only {shieldsInfo.https_only ? 'ON' : 'OFF'}
                </span>
              </div>
              {shieldsInfo.hostname && (
                <button
                  type="button"
                  className={clsx(
                    'btn btn-sm w-full',
                    shieldsInfo.whitelisted ? 'btn-primary' : 'btn-secondary'
                  )}
                  onClick={handleToggleSiteWhitelist}
                >
                  {shieldsInfo.whitelisted
                    ? `Включить защиту для ${shieldsInfo.hostname}`
                    : `Отключить защиту на ${shieldsInfo.hostname}`}
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export default AddressBar;