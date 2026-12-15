// ============================================================================
// Menu Bar Component
// Beautiful toolbar with navigation, address bar, and action buttons
// ============================================================================

import React from 'react';
import {
  ChevronLeft,
  ChevronRight,
  RotateCcw,
  Home,
  Menu,
  Shield,
  ShieldCheck,
  ShieldOff,
  History,
  Bookmark,
  Palette,
  Columns,
  Search,
} from 'lucide-react';
import clsx from 'clsx';
import { AddressBar } from './AddressBar';
import { ExtensionsToolbarMenu } from './ExtensionsPopover';

interface Tab {
  id: string;
  url: string;
  title: string;
  loading: boolean;
}

interface BookmarkItem {
  id: string;
  title: string;
  url: string;
}

interface HistoryEntry {
  id: string;
  url: string;
  title: string;
}

interface MenuBarProps {
  activeTab: Tab | null;
  onNavigate: (url: string) => void;
  onGoBack: () => void;
  onGoForward: () => void;
  onReload: () => void;
  onHome: () => void;
  onSettings: (section?: string) => void;
  onIncognito: () => void;
  incognito: boolean;
  onOpenSidebarPanel: (panel: string) => void;
  sidebarOpen: boolean;
  sidebarPanel: string;
  isBookmarked: boolean;
  onToggleBookmark: () => void;
  bookmarks: BookmarkItem[];
  history: HistoryEntry[];
  onDropdownOpenChange?: (open: boolean) => void;
  adblockEnabled?: boolean;
  adblockCount?: number;
  onToggleAdblock?: () => void;
  visionMode?: boolean;
  onToggleVisionMode?: () => void;
  splitEnabled?: boolean;
  onToggleSplitView?: () => void;
  onOpenCommandPalette?: () => void;
  extensionsRefreshSignal?: number;
  onExtensionsMenuOpenChange?: (open: boolean) => void;
  onOpenExtensionsSubTab?: (subTab?: 'installed' | 'cws') => void;
}

export const MenuBar: React.FC<MenuBarProps> = ({
  activeTab,
  onNavigate,
  onGoBack,
  onGoForward,
  onReload,
  onHome,
  onSettings,
  onIncognito,
  incognito,
  onOpenSidebarPanel,
  sidebarOpen,
  sidebarPanel,
  isBookmarked,
  onToggleBookmark,
  bookmarks,
  history,
  onDropdownOpenChange,
  adblockEnabled = true,
  adblockCount = 0,
  onToggleAdblock,
  visionMode = false,
  onToggleVisionMode,
  splitEnabled = false,
  onToggleSplitView,
  onOpenCommandPalette,
  extensionsRefreshSignal = 0,
  onExtensionsMenuOpenChange,
  onOpenExtensionsSubTab,
}) => {
  return (
    <div className="menu-bar">
      <div className="menu-bar-left">
        <button
          className="toolbar-btn"
          onClick={onGoBack}
          disabled={!activeTab || activeTab.url.startsWith('about:')}
          title="Назад (Alt+Left)"
          aria-label="Назад"
        >
          <ChevronLeft className="w-5 h-5" />
        </button>
        <button
          className="toolbar-btn"
          onClick={onGoForward}
          disabled={!activeTab || activeTab.url.startsWith('about:')}
          title="Вперёд (Alt+Right)"
          aria-label="Вперёд"
        >
          <ChevronRight className="w-5 h-5" />
        </button>
        <button
          className="toolbar-btn"
          onClick={onReload}
          disabled={!activeTab || activeTab.url.startsWith('about:')}
          title="Обновить (Ctrl+R)"
          aria-label="Обновить страницу"
        >
          <RotateCcw className={clsx('w-5 h-5', activeTab?.loading && 'animate-spin')} />
        </button>
        <button
          className="toolbar-btn"
          onClick={onHome}
          title="Домашняя страница"
          aria-label="Домашняя страница"
        >
          <Home className="w-5 h-5" />
        </button>
      </div>

      <div className="menu-bar-center">
        <div className="toolbar-url-wrapper">
          <AddressBar
            tab={activeTab}
            onNavigate={onNavigate}
            onAddBookmark={onToggleBookmark}
            isBookmarked={isBookmarked}
            bookmarks={bookmarks}
            history={history}
            onDropdownOpenChange={onDropdownOpenChange}
            onReloadTab={onReload}
          />
        </div>
      </div>

      <div className="menu-bar-right">
        {onOpenCommandPalette && (
          <button
            className="toolbar-btn"
            onClick={onOpenCommandPalette}
            title="Палитра команд (Ctrl+K)"
            aria-label="Палитра команд"
          >
            <Search className="w-4 h-4" />
          </button>
        )}
        {onToggleSplitView && (
          <button
            className={clsx('toolbar-btn', splitEnabled && 'active')}
            onClick={onToggleSplitView}
            title="Разделение экрана / Split View"
            aria-label="Разделение экрана"
          >
            <Columns className="w-4 h-4" />
          </button>
        )}
        <button
          className={clsx('toolbar-btn toolbar-btn-adblock', adblockEnabled && 'is-enabled')}
          onClick={onToggleAdblock}
          title={
            adblockEnabled
              ? `Блокировка рекламы включена (заблокировано: ${adblockCount})`
              : 'Блокировка рекламы отключена — нажмите чтобы включить'
          }
          aria-label="Переключить блокировщик рекламы"
        >
          {adblockEnabled ? (
            <ShieldCheck className="w-5 h-5" />
          ) : (
            <Shield className="w-5 h-5" />
          )}
          {adblockEnabled && adblockCount > 0 && (
            <span className="adblock-badge">
              {adblockCount > 99 ? '99+' : adblockCount}
            </span>
          )}
        </button>
        <button
          className={clsx('toolbar-btn toolbar-btn-vision', visionMode && 'active')}
          onClick={onToggleVisionMode}
          title="Режим Vision Pro (Spatial Glass)"
          aria-label="Режим Vision Pro"
        >
          <i className="fa-solid fa-glasses" aria-hidden="true" />
        </button>
        <button
          className="toolbar-btn toolbar-btn-theme"
          onClick={() => onSettings('appearance')}
          title="Темы, цвета и обои"
          aria-label="Настроить тему"
        >
          <Palette className="w-5 h-5" />
        </button>
        <ExtensionsToolbarMenu
          activeTabId={activeTab?.id}
          isWebTab={Boolean(activeTab && !activeTab.url.startsWith('about:') && !activeTab.url.startsWith('browser:'))}
          refreshSignal={extensionsRefreshSignal}
          variant="classic"
          onOpenChange={onExtensionsMenuOpenChange}
          onNavigateUrl={onNavigate}
          onOpenExtensionsSettings={sub => {
            if (onOpenExtensionsSubTab) onOpenExtensionsSubTab(sub);
            else onSettings('extensions');
          }}
        />
        <button
          className={clsx('toolbar-btn', sidebarOpen && sidebarPanel === 'bookmarks' && 'active')}
          onClick={() => onOpenSidebarPanel('bookmarks')}
          title="Закладки (Ctrl+Shift+B)"
          aria-label="Закладки"
        >
          <Bookmark className="w-5 h-5" />
        </button>
        <button
          className={clsx('toolbar-btn', sidebarOpen && sidebarPanel === 'history' && 'active')}
          onClick={() => onOpenSidebarPanel('history')}
          title="История (Ctrl+H)"
          aria-label="История"
        >
          <History className="w-5 h-5" />
        </button>
        <button
          className={clsx('toolbar-btn', incognito && 'active')}
          onClick={onIncognito}
          title="Окно инкогнито (Ctrl+Shift+N)"
          aria-label="Новое окно инкогнито"
        >
          <ShieldOff className="w-5 h-5" />
        </button>
        <button
          className="toolbar-btn"
          onClick={() => onSettings('general')}
          title="Настройки"
          aria-label="Открыть настройки"
        >
          <Menu className="w-5 h-5" />
        </button>
      </div>
    </div>
  );
};

export default MenuBar;