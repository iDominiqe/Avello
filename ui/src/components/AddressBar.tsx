// ============================================================================
// Address Bar Component
// Beautiful, functional address bar with search suggestions and security info
// ============================================================================

import React, { useState, useEffect, useRef, useCallback } from 'react';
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
} from 'lucide-react';
import clsx from 'clsx';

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
  className?: string;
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
  className,
}) => {
  const [inputValue, setInputValue] = useState('');
  const [focused, setFocused] = useState(false);
  const [suggestions, setSuggestions] = useState<SearchSuggestion[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(-1);
  const inputRef = useRef<HTMLInputElement>(null);
  const suggestionsRef = useRef<HTMLDivElement>(null);

  // Sync input with tab URL
  useEffect(() => {
    if (tab && !focused) {
      const isNewTab = tab.url === 'about:newtab' || tab.url === 'about:blank';
      setInputValue(isNewTab ? '' : tab.url);
    }
  }, [tab, focused]);

  // Notify parent when dropdown visibility changes so native webview doesn't overlap it
  useEffect(() => {
    onDropdownOpenChange?.(focused && suggestions.length > 0);
  }, [focused, suggestions.length, onDropdownOpenChange]);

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

  return (
    <div className={clsx('address-bar-wrapper', className)}>
      <div className={clsx('address-bar', focused && 'focused', tab?.loading && 'loading')}>
        {/* Security Icon */}
        <button
          className="address-bar-icon security-icon"
          title={isSecure ? 'Secure connection' : isLocal ? 'Local connection' : 'Not secure'}
          aria-label={isSecure ? 'Secure connection' : isLocal ? 'Local connection' : 'Not secure'}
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
          aria-label="Address and search bar"
          spellCheck={false}
          autoComplete="off"
        />

        {/* Loading Indicator */}
        {tab?.loading && (
          <div className="address-bar-icon">
            <span className="tab-spinner-ring" aria-hidden="true" />
          </div>
        )}

        {/* Reader Mode Button */}
        {!isInternal && onToggleReaderMode && (
          <button
            type="button"
            className={clsx('address-bar-icon', readerModeActive && 'text-accent active')}
            onClick={onToggleReaderMode}
            title="Режим чтения (Alt+R)"
            aria-label="Toggle Reader Mode"
          >
            <BookOpen className="w-4 h-4" />
          </button>
        )}

        {/* Bookmark Star */}
        {!isInternal && (
          <button
            className={clsx('address-bar-icon', isBookmarked && 'bookmarked')}
            onClick={onAddBookmark}
            title={isBookmarked ? 'Edit bookmark' : 'Bookmark this page'}
            aria-label={isBookmarked ? 'Edit bookmark' : 'Bookmark this page'}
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
            title="Copy URL"
            aria-label="Copy URL"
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
            title="Clear"
            aria-label="Clear input"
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
    </div>
  );
};

export default AddressBar;