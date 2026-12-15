// ============================================================================
// Bookmarks Panel Component
// Beautiful bookmarks bar with folders, favorites, and quick access
// ============================================================================

import React, { useState } from 'react';
import {
  Bookmark,
  FolderOpen,
  FolderClosed,
  Star,
  Plus,
  ChevronDown,
  ChevronRight,
  Edit2,
  Trash2,
  ExternalLink,
  FolderPlus,
} from 'lucide-react';
import clsx from 'clsx';
import { pickDisplayFavicon, usePrivacyFavicons } from '../utils/favicon';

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

interface BookmarksPanelProps {
  bookmarks: BookmarkItem[];
  onAddBookmark: (bookmark: BookmarkItem) => void;
  onRemoveBookmark: (id: string) => void;
  onUpdateBookmark?: (id: string, title: string, url: string) => void;
  onQuickAddActive?: () => void;
  onNavigate: (url: string) => void;
  compact?: boolean;
}

export const BookmarksPanel: React.FC<BookmarksPanelProps> = ({
  bookmarks,
  onAddBookmark,
  onRemoveBookmark,
  onUpdateBookmark,
  onQuickAddActive,
  onNavigate,
  compact = false,
}) => {
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(new Set());
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const [editingBookmark, setEditingBookmark] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState('');
  const [editUrl, setEditUrl] = useState('');

  const toggleFolder = (folderId: string) => {
    setExpandedFolders(prev => {
      const next = new Set(prev);
      if (next.has(folderId)) {
        next.delete(folderId);
      } else {
        next.add(folderId);
      }
      return next;
    });
  };

  const handleContextMenu = (e: React.MouseEvent, id: string) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY, id });
  };

  const handleEdit = (bookmark: BookmarkItem) => {
    setEditingBookmark(bookmark.id);
    setEditTitle(bookmark.title);
    setEditUrl(bookmark.url);
  };

  const handleSaveEdit = (id: string) => {
    if (editTitle.trim() && editUrl.trim()) {
      onUpdateBookmark?.(id, editTitle.trim(), editUrl.trim());
    }
    setEditingBookmark(null);
  };

  const faviconMap = usePrivacyFavicons(bookmarks.slice(0, 16).map(b => b.url));

  const getFavicon = (bookmark: BookmarkItem) =>
    pickDisplayFavicon(bookmark.url, bookmark.favicon, faviconMap, 16);

  const renderBookmark = (bookmark: BookmarkItem, depth = 0) => {
    const isFolder = bookmark.type === 'folder';
    const isExpanded = expandedFolders.has(bookmark.id);

    if (isFolder) {
      return (
        <div key={bookmark.id} className="bookmark-folder" style={{ marginLeft: depth * 16 }}>
          <button
            className="bookmark-folder-btn"
            onClick={() => toggleFolder(bookmark.id)}
            onContextMenu={e => handleContextMenu(e, bookmark.id)}
          >
            {isExpanded ? (
              <FolderOpen className="w-4 h-4 text-accent" />
            ) : (
              <FolderClosed className="w-4 h-4 text-accent" />
            )}
            <span className="bookmark-folder-title">{bookmark.title}</span>
            {isExpanded ? (
              <ChevronDown className="w-4 h-4 text-muted" />
            ) : (
              <ChevronRight className="w-4 h-4 text-muted" />
            )}
          </button>

          {isExpanded && bookmark.children && (
            <div className="bookmark-folder-children">
              {bookmark.children.map(child => renderBookmark(child, depth + 1))}
            </div>
          )}
        </div>
      );
    }

    return (
      <button
        key={bookmark.id}
        className={clsx('bookmark-btn', compact && 'bookmark-btn-compact')}
        onClick={() => onNavigate(bookmark.url)}
        onContextMenu={e => handleContextMenu(e, bookmark.id)}
        title={bookmark.title}
        style={{ marginLeft: depth * 16 }}
      >
        <img
          className="bookmark-favicon"
          src={getFavicon(bookmark) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>'}
          alt=""
          onError={e => {
            e.currentTarget.src = 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>';
          }}
        />
        <span className="bookmark-title">{bookmark.title}</span>
        <ExternalLink className="w-3 h-3 bookmark-external" />
      </button>
    );
  };

  if (compact) {
    return (
      <div className="bookmarks-bar-strip">
        <div className="bookmarks-bar-items">
          {bookmarks
            .filter(b => b.type === 'bookmark')
            .map(bookmark => (
              <button
                key={bookmark.id}
                className="bookmark-pill"
                onClick={() => onNavigate(bookmark.url)}
                onContextMenu={e => handleContextMenu(e, bookmark.id)}
                title={bookmark.url}
              >
                <img
                  className="bookmark-favicon"
                  src={getFavicon(bookmark) || 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>'}
                  alt=""
                  onError={e => {
                    e.currentTarget.src = 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect fill="%23666" width="16" height="16" rx="2"/></svg>';
                  }}
                />
                <span className="bookmark-title">{bookmark.title}</span>
              </button>
            ))}
        </div>
        <button
          className="bookmark-pill bookmark-pill-add"
          onClick={onQuickAddActive}
          title="Добавить текущую страницу в закладки"
        >
          <Plus className="w-3 h-3" />
          <span>Добавить</span>
        </button>

        {contextMenu && (
          <div
            className="bookmark-context-menu"
            style={{ left: contextMenu.x, top: contextMenu.y }}
            onMouseLeave={() => setContextMenu(null)}
          >
            <button onClick={() => {
              const b = bookmarks.find(item => item.id === contextMenu.id);
              if (b) handleEdit(b);
              setContextMenu(null);
            }}>
              <Edit2 className="w-4 h-4" />
              Изменить
            </button>
            <button onClick={() => {
              onRemoveBookmark(contextMenu.id);
              setContextMenu(null);
            }}>
              <Trash2 className="w-4 h-4" />
              Удалить
            </button>
          </div>
        )}

        {editingBookmark && (
          <div className="bookmark-edit-modal" onClick={() => setEditingBookmark(null)}>
            <div className="bookmark-edit-content" onClick={e => e.stopPropagation()}>
              <h3>Редактировать закладку</h3>
              <input
                type="text"
                value={editTitle}
                onChange={e => setEditTitle(e.target.value)}
                placeholder="Название"
                className="input"
              />
              <input
                type="text"
                value={editUrl}
                onChange={e => setEditUrl(e.target.value)}
                placeholder="URL"
                className="input"
              />
              <div className="bookmark-edit-actions">
                <button className="btn btn-primary" onClick={() => handleSaveEdit(editingBookmark)}>
                  Сохранить
                </button>
                <button className="btn btn-secondary" onClick={() => setEditingBookmark(null)}>
                  Отмена
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="bookmarks-panel">
      <div className="bookmarks-header">
        <div className="bookmarks-title">
          <Bookmark className="w-4 h-4" />
          <span>Закладки</span>
        </div>
        <div className="bookmarks-actions">
          <button className="bookmarks-action-btn" title="Добавить закладку" onClick={() => {
            const newBookmark: BookmarkItem = {
              id: crypto.randomUUID(),
              title: 'Новая закладка',
              url: 'https://example.com',
              created_at: Date.now(),
              order: bookmarks.length,
              type: 'bookmark',
            };
            onAddBookmark(newBookmark);
          }}>
            <Plus className="w-4 h-4" />
          </button>
          <button className="bookmarks-action-btn" title="Новая папка" onClick={() => {
            const newFolder: BookmarkItem = {
              id: crypto.randomUUID(),
              title: 'Новая папка',
              url: '',
              created_at: Date.now(),
              order: bookmarks.length,
              type: 'folder',
              children: [],
            };
            onAddBookmark(newFolder);
          }}>
            <FolderPlus className="w-4 h-4" />
          </button>
        </div>
      </div>

      <div className="bookmarks-list">
        {bookmarks.length === 0 ? (
          <div className="bookmarks-empty">
            <Star className="w-8 h-8 text-muted" />
            <p>No bookmarks yet</p>
            <p className="text-sm text-muted">Click the star icon in the address bar to add bookmarks</p>
          </div>
        ) : (
          bookmarks.map(bookmark => renderBookmark(bookmark))
        )}
      </div>

      {contextMenu && (
        <div
          className="bookmark-context-menu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onClick={() => setContextMenu(null)}
        >
          <button onClick={() => handleEdit(bookmarks.find(b => b.id === contextMenu.id)!)}>
            <Edit2 className="w-4 h-4" />
            Edit
          </button>
          <button onClick={() => {
            onRemoveBookmark(contextMenu.id);
            setContextMenu(null);
          }}>
            <Trash2 className="w-4 h-4" />
            Удалить
          </button>
          <button onClick={() => {
            const bookmark = bookmarks.find(b => b.id === contextMenu.id);
            if (bookmark) {
              navigator.clipboard.writeText(bookmark.url);
            }
            setContextMenu(null);
          }}>
            <ExternalLink className="w-4 h-4" />
            Копировать ссылку
          </button>
        </div>
      )}

      {editingBookmark && (
        <div className="bookmark-edit-modal">
          <div className="bookmark-edit-content">
            <h3>Редактировать закладку</h3>
            <input
              type="text"
              value={editTitle}
              onChange={e => setEditTitle(e.target.value)}
              placeholder="Название"
              className="input"
            />
            <input
              type="text"
              value={editUrl}
              onChange={e => setEditUrl(e.target.value)}
              placeholder="URL"
              className="input"
            />
            <div className="bookmark-edit-actions">
              <button className="btn btn-primary" onClick={() => handleSaveEdit(editingBookmark)}>
                Сохранить
              </button>
              <button className="btn btn-secondary" onClick={() => setEditingBookmark(null)}>
                Отмена
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export default BookmarksPanel;
