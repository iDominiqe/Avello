import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Search,
  Globe,
  Bookmark,
  History,
  Layers,
  Zap,
  Columns,
  BookOpen,
  RotateCcw,
  Shield,
  Settings,
  EyeOff,
  Plus,
} from 'lucide-react';
import clsx from 'clsx';
import { BookmarkItem, HistoryEntry, Tab, Workspace } from '../types/browser';

export interface CommandPaletteAction {
  id: string;
  label: string;
  subtitle?: string;
  shortcut?: string;
  icon: 'newtab' | 'incognito' | 'split-h' | 'split-v' | 'split-close' | 'reader' | 'find' | 'reopen' | 'adblock' | 'bookmarks' | 'zen' | 'settings' | 'privacy';
  run: () => void;
}

interface CommandItem {
  id: string;
  kind: 'action' | 'tab' | 'workspace' | 'bookmark' | 'history' | 'search';
  title: string;
  subtitle?: string;
  shortcut?: string;
  color?: string;
  action?: CommandPaletteAction;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  tabs: Tab[];
  workspaces: Workspace[];
  activeWorkspaceId: string;
  bookmarks: BookmarkItem[];
  history: HistoryEntry[];
  actions: CommandPaletteAction[];
  onSelectTab: (tabId: string) => void;
  onSelectWorkspace: (workspaceId: string) => void;
  onNavigate: (url: string) => void;
}

function scoreMatch(query: string, text: string): number {
  if (!query) return 1;
  const q = query.toLowerCase();
  const t = text.toLowerCase();
  if (t.startsWith(q)) return 100;
  const idx = t.indexOf(q);
  if (idx !== -1) return Math.max(20, 80 - idx);

  let qi = 0;
  let score = 0;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      score += 2;
      qi++;
    }
  }
  return qi === q.length ? score : 0;
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  onClose,
  tabs,
  workspaces,
  activeWorkspaceId,
  bookmarks,
  history,
  actions,
  onSelectTab,
  onSelectWorkspace,
  onNavigate,
}) => {
  const [query, setQuery] = useState('');
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setSelectedIndex(0);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  const items = useMemo<CommandItem[]>(() => {
    if (!open) return [];
    const q = query.trim();
    const candidates: Array<{ score: number; item: CommandItem }> = [];

    for (const action of actions) {
      const s = scoreMatch(q, `${action.label} ${action.subtitle || ''}`);
      if (s > 0) {
        candidates.push({
          score: s + 12,
          item: {
            id: `act-${action.id}`,
            kind: 'action',
            title: action.label,
            subtitle: action.subtitle,
            shortcut: action.shortcut,
            action,
            run: action.run,
          },
        });
      }
    }

    for (const ws of workspaces) {
      const s = scoreMatch(q, `${ws.name} workspace пространство`);
      if (s > 0) {
        const count = tabs.filter(t => (t.workspaceId || 'personal') === ws.id).length;
        candidates.push({
          score: s + 8,
          item: {
            id: `ws-${ws.id}`,
            kind: 'workspace',
            title: ws.name,
            subtitle: ws.id === activeWorkspaceId ? `Активное пространство · ${count} вкл.` : `Переключить пространство · ${count} вкл.`,
            color: ws.color,
            run: () => onSelectWorkspace(ws.id),
          },
        });
      }
    }

    for (const tab of tabs) {
      const s = scoreMatch(q, `${tab.title} ${tab.url}`);
      if (s > 0) {
        const ws = workspaces.find(w => w.id === (tab.workspaceId || 'personal'));
        candidates.push({
          score: s + 10,
          item: {
            id: `tab-${tab.id}`,
            kind: 'tab',
            title: tab.title || 'Новая вкладка',
            subtitle: `${ws ? `[${ws.name}] ` : ''}${tab.url}`,
            color: ws?.color,
            run: () => onSelectTab(tab.id),
          },
        });
      }
    }

    for (const bm of bookmarks) {
      if (bm.type !== 'bookmark') continue;
      const s = scoreMatch(q, `${bm.title} ${bm.url}`);
      if (s > 0) {
        candidates.push({
          score: s + 4,
          item: {
            id: `bm-${bm.id}`,
            kind: 'bookmark',
            title: bm.title,
            subtitle: bm.url,
            run: () => onNavigate(bm.url),
          },
        });
      }
    }

    const seenUrls = new Set<string>();
    for (const h of q ? history : history.slice(0, 40)) {
      if (seenUrls.has(h.url)) continue;
      seenUrls.add(h.url);
      const s = scoreMatch(q, `${h.title} ${h.url}`);
      if (s > 0) {
        candidates.push({
          score: s,
          item: {
            id: `hist-${h.id}`,
            kind: 'history',
            title: h.title || h.url,
            subtitle: h.url,
            run: () => onNavigate(h.url),
          },
        });
      }
    }

    candidates.sort((a, b) => b.score - a.score);
    const top = candidates.slice(0, 14).map(c => c.item);

    if (q) {
      top.push({
        id: 'search-direct',
        kind: 'search',
        title: `Открыть или найти "${q}"`,
        subtitle: 'Перейти по URL или выполнить поиск',
        shortcut: 'Enter',
        run: () => onNavigate(q),
      });
    }

    return top;
  }, [
    open,
    query,
    actions,
    workspaces,
    tabs,
    activeWorkspaceId,
    bookmarks,
    history,
    onSelectWorkspace,
    onSelectTab,
    onNavigate,
  ]);

  useEffect(() => {
    if (selectedIndex >= items.length) {
      setSelectedIndex(0);
    }
  }, [items.length, selectedIndex]);

  if (!open) return null;

  const renderIcon = (item: CommandItem) => {
    if (item.kind === 'workspace') {
      return <Layers className="w-4 h-4" style={item.color ? { color: item.color } : undefined} />;
    }
    if (item.kind === 'tab') return <Globe className="w-4 h-4 text-accent" />;
    if (item.kind === 'bookmark') return <Bookmark className="w-4 h-4 text-warning" />;
    if (item.kind === 'history') return <History className="w-4 h-4 text-muted" />;
    if (item.kind === 'search') return <Search className="w-4 h-4 text-accent" />;
    switch (item.action?.icon) {
      case 'split-h':
      case 'split-v':
      case 'split-close':
        return <Columns className="w-4 h-4 text-accent" />;
      case 'reader':
        return <BookOpen className="w-4 h-4 text-accent" />;
      case 'reopen':
        return <RotateCcw className="w-4 h-4 text-accent" />;
      case 'adblock':
      case 'privacy':
        return <Shield className="w-4 h-4 text-success" />;
      case 'incognito':
        return <EyeOff className="w-4 h-4 text-muted" />;
      case 'newtab':
        return <Plus className="w-4 h-4 text-accent" />;
      case 'settings':
        return <Settings className="w-4 h-4 text-secondary" />;
      default:
        return <Zap className="w-4 h-4 text-accent" />;
    }
  };

  const executeItem = (item?: CommandItem) => {
    if (!item) return;
    onClose();
    item.run();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex(i => (items.length ? (i + 1) % items.length : 0));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex(i => (items.length ? (i - 1 + items.length) % items.length : 0));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      executeItem(items[selectedIndex]);
    }
  };

  return (
    <div className="command-palette-backdrop" onClick={onClose}>
      <div
        className="command-palette-modal"
        onClick={e => e.stopPropagation()}
        onKeyDown={handleKeyDown}
        role="dialog"
        aria-label="Палитра команд Avello"
      >
        <div className="command-palette-input-row">
          <Search className="w-4 h-4 text-accent" />
          <input
            ref={inputRef}
            type="text"
            className="command-palette-input"
            value={query}
            onChange={e => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
            placeholder="Поиск вкладок, пространств, закладок или команды (Split View, Reader...)"
          />
          <span className="command-palette-hint">Esc</span>
        </div>

        <div className="command-palette-list">
          {items.length === 0 ? (
            <div className="command-palette-empty">Ничего не найдено</div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                className={clsx('command-palette-item', idx === selectedIndex && 'selected')}
                onMouseEnter={() => setSelectedIndex(idx)}
                onClick={() => executeItem(item)}
              >
                <span className="command-palette-item-icon">{renderIcon(item)}</span>
                <span className="command-palette-item-body">
                  <span className="command-palette-item-title">{item.title}</span>
                  {item.subtitle && (
                    <span className="command-palette-item-sub">{item.subtitle}</span>
                  )}
                </span>
                {item.shortcut && (
                  <kbd className="command-palette-kbd">{item.shortcut}</kbd>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};

export default CommandPalette;
