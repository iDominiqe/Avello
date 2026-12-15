// ============================================================================
// Browser App - Beautiful, Customizable Browser UI
// Modern design with full theme customization, bookmarks, address bar, tabs
// ============================================================================

import React, {
  useState,
  useEffect,
  useCallback,
  useRef,
  Fragment,
} from 'react';
import { invoke } from '@tauri-apps/api/core';
import { emit, listen, UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import clsx from 'clsx';
import './styles/browser.scss';
import { BookmarksPanel } from './components/BookmarksPanel';
import { TabBar } from './components/TabBar';
import { Sidebar } from './components/Sidebar';
import { StatusBar } from './components/StatusBar';
import { MenuBar } from './components/MenuBar';
import { NewTabPage } from './components/NewTabPage';
const SettingsModal = React.lazy(() => import('./components/SettingsModal').then(m => ({ default: m.SettingsModal })));
import { PageLoadIndicator } from './components/PageLoadIndicator';
import { AddressBar } from './components/AddressBar';
import { VisionDock } from './components/VisionDock';
import { ExtensionsToolbarMenu } from './components/ExtensionsPopover';
import { AvelloLogo } from './components/AvelloLogo';
import { CommandPalette, CommandPaletteAction } from './components/CommandPalette';
import { FindBar } from './components/FindBar';
import { ReaderView } from './components/ReaderView';
import { TabContextMenu } from './components/TabContextMenu';
import { TaskManagerModal } from './components/TaskManagerModal';
import { AvelloIsland, IslandNotice } from './components/AvelloIsland';
import { reorderTabs } from './utils/tabOrder';
import {
  assignTabGroup,
  buildTabStripEntries,
  createGroupRecord,
  pruneEmptyGroups,
  toggleGroupCollapsed,
} from './utils/tabGroups';
import { ambientAudio, AudioTrack } from './utils/ambientAudio';
import { useTabDragReorder } from './hooks/useTabDragReorder';
import { useTabPreviews } from './hooks/useTabPreviews';
import { fetchPrivacyFavicon, pickDisplayFavicon } from './utils/favicon';
import { speedDialKey, useCloseGuard, useLibrary, useWriter } from './hooks/useLibrary';
import { useSessionSave } from './hooks/useSessionSave';
import { useTabSleep } from './hooks/useTabSleep';
import { recordVisit } from './utils/tabPolicy';
import {
  READY_THEMES,
  AppConfig as Config,
  Tab,
  TabGroup,
  BookmarkItem,
  WindowState,
  HistoryEntry,
  Profile,
  Workspace,
  SplitPaneLayout,
  ClosedTabEntry,
  SessionData,
  TabViewSpec,
  ReaderArticle,
  FindState,
  ImportedBookmark,
  ImportedHistoryEntry,
  DownloadItem,
  PowerStatus,
} from './types/browser';

const DEFAULT_WORKSPACES: Workspace[] = [
  { id: 'personal', name: 'Основное', icon: 'fa-solid fa-compass', color: '#a855f7', created_at: Date.now() },
  { id: 'work', name: 'Работа', icon: 'fa-solid fa-briefcase', color: '#06b6d4', created_at: Date.now() },
  { id: 'gaming', name: 'Игры', icon: 'fa-solid fa-gamepad', color: '#10b981', created_at: Date.now() },
  { id: 'media', name: 'Отдых', icon: 'fa-solid fa-mug-hot', color: '#ec4899', created_at: Date.now() },
];

// ============================================================================
// Hooks
// ============================================================================

function useConfig() {
  const [config, setConfig] = useState<Config | null>(null);
  const [loading, setLoading] = useState(true);
  const unlistenRef = useRef<UnlistenFn | null>(null);

  const loadConfig = useCallback(async () => {
    try {
      const cfg = await invoke<Config>('get_config');
      setConfig(cfg);
    } catch (e) {
      console.error('Failed to load config:', e);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadConfig();

    const setupListener = async () => {
      try {
        unlistenRef.current = await listen('config-changed', () => {
          loadConfig();
        });
      } catch (e) {
        console.warn('Failed to set up config listener:', e);
      }
    };

    setupListener();

    return () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }
    };
  }, [loadConfig]);

  const changes = useRef(new Map<string, unknown>());
  const writeTimer = useRef<number>();
  const inflight = useRef(Promise.resolve());
  const flushConfig = useCallback(() => {
    window.clearTimeout(writeTimer.current);
    const task = inflight.current.catch(() => {}).then(async () => {
      if (!changes.current.size) return;
      const batch = new Map(changes.current);
      await invoke('update_config_batch', { changes: Object.fromEntries(batch) });
      for (const [key, value] of batch) {
        if (changes.current.get(key) === value) changes.current.delete(key);
      }
    });
    inflight.current = task;
    return task;
  }, []);
  useWriter(flushConfig);

  const updateConfig = useCallback(async (key: string, value: any) => {
    setConfig(prev => {
      if (!prev) return prev;
      const parts = key.split('.');
      const next: any = { ...prev };
      let cursor = next;
      for (let i = 0; i < parts.length - 1; i++) {
        cursor[parts[i]] = { ...cursor[parts[i]] };
        cursor = cursor[parts[i]];
      }
      cursor[parts[parts.length - 1]] = value;
      return next;
    });
    changes.current.set(key, value);
    window.clearTimeout(writeTimer.current);
    writeTimer.current = window.setTimeout(() => {
      flushConfig().catch(e => console.error('Ошибка записи настроек', e));
    }, 180);
  }, [flushConfig]);

  useEffect(() => { if (config) applyTheme(config); }, [config]);

  const resetConfig = useCallback(async () => {
    try {
      await flushConfig();
      await invoke('reset_config');
      await loadConfig();
    } catch (e) {
      console.error('Failed to reset config:', e);
    }
  }, [loadConfig, flushConfig]);

  return { config, loading, updateConfig, resetConfig, loadConfig };
}

function useWindowState() {
  const [windowState, setWindowState] = useState<WindowState | null>(null);
  const [, setWindows] = useState<WindowState[]>([]);
  const unlistenRef = useRef<UnlistenFn | null>(null);

  const loadWindows = useCallback(async () => {
    try {
      const ws = await invoke<WindowState[]>('list_windows');
      setWindows(ws);
      if (ws.length > 0 && !windowState) {
        setWindowState(ws[0]);
      }
    } catch (e) {
      console.error('Failed to load windows:', e);
    }
  }, [windowState]);

  useEffect(() => {
    loadWindows();

    const setupListener = async () => {
      try {
        unlistenRef.current = await listen('window-updated', (event: any) => {
          setWindows(prev => prev.map(w => w.id === event.payload.id ? event.payload : w));
        });
      } catch (e) {
        console.warn('Failed to set up window listener:', e);
      }
    };

    setupListener();

    return () => {
      if (unlistenRef.current) {
        unlistenRef.current();
      }
    };
  }, [loadWindows]);

  return { windowState, loadWindows };
}

function useProfiles(activeProfileId?: string) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfile, setActiveProfile] = useState<Profile | null>(null);

  const loadProfiles = useCallback(async () => {
    try {
      const ps = await invoke<Profile[]>('list_profiles');
      setProfiles(ps);
      const active =
        ps.find(p => p.id === activeProfileId) ||
        ps.find(p => p.is_default) ||
        ps[0] ||
        null;
      setActiveProfile(active);
    } catch (e) {
      console.error('Failed to load profiles:', e);
    }
  }, [activeProfileId]);

  useEffect(() => {
    loadProfiles();
    let unlisten: UnlistenFn | null = null;
    listen('active-profile-changed', () => {
      loadProfiles();
    }).then(fn => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [loadProfiles]);

  return { profiles, activeProfile, refreshProfiles: loadProfiles };
}

// ============================================================================
// Theme Application
// ============================================================================

function hexToRgb(hex: string): [number, number, number] | null {
  const clean = hex.trim().replace('#', '');
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

let lastAppliedBgKey = '';

function applyTheme(config: Config) {
  const root = document.documentElement;
  const theme = config.theme;

  root.setAttribute('data-theme', theme.mode);
  root.setAttribute('data-layout', config.layout.tab_position || 'top');
  root.setAttribute('data-performance', config.advanced?.performance_mode || 'optimal');
  root.setAttribute('data-glass', (theme.glass_enabled ?? true) ? 'on' : 'off');
  root.setAttribute('data-glass-style', theme.glass_style || 'frosted');
  root.setAttribute('data-glow', (theme.glow_enabled ?? true) ? 'on' : 'off');
  const density = theme.density || 'standard';
  root.setAttribute('data-density', density);
  root.setAttribute('data-bold-focus', theme.bold_focus_rings ? 'on' : 'off');
  root.setAttribute('data-compact-sidebar', theme.compact_sidebar_icons ? 'on' : 'off');
  root.setAttribute('data-grid-lines', (theme.show_grid_lines ?? true) ? 'on' : 'off');
  root.style.setProperty(
    '--density-scale',
    density === 'relaxed' ? '1.15' : density === 'tight' ? '0.86' : '1'
  );
  root.style.setProperty('--accent', theme.accent_hex);
  const effectiveAccent = (theme.mode === 'custom' && theme.custom_theme?.accent_hex) || theme.accent_hex;
  const accentRgb = hexToRgb(effectiveAccent) || [59, 130, 246];
  root.style.setProperty('--accent-rgb', `${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}`);
  root.style.setProperty('--glass-alpha', (theme.glass_opacity ?? 0.78).toString());
  root.style.setProperty('--glass-blur', `${theme.glass_blur ?? 16}px`);
  root.style.setProperty('--glow-strength', (theme.glow_intensity ?? 0.6).toString());
  root.style.setProperty('--radius', `${theme.border_radius_px}px`);
  root.style.setProperty('--ui-scale', theme.ui_scale.toString());
  root.style.setProperty('--font-family', theme.font_family);
  root.style.setProperty('--font-size-base', `${theme.font_size_base}px`);
  root.style.setProperty('--tab-bar-height', `${config.layout.tab_bar_height}px`);
  root.style.setProperty('--sidebar-width', `${config.layout.sidebar_width}px`);

  // Apply custom theme if set, otherwise clear inline overrides
  const customVars = [
    '--bg-primary',
    '--bg-secondary',
    '--bg-tertiary',
    '--text-primary',
    '--text-secondary',
    '--text-muted',
    '--border-color',
  ];
  let hostBgRgb: [number, number, number] = [17, 24, 39];
  if (theme.mode === 'custom' && theme.custom_theme) {
    const ct = theme.custom_theme;
    root.style.setProperty('--bg-primary', ct.bg_primary);
    root.style.setProperty('--bg-secondary', ct.bg_secondary);
    root.style.setProperty('--bg-tertiary', ct.bg_tertiary);
    root.style.setProperty('--text-primary', ct.text_primary);
    root.style.setProperty('--text-secondary', ct.text_secondary);
    root.style.setProperty('--text-muted', ct.text_muted);
    root.style.setProperty('--border-color', ct.border_color);
    if (ct.accent_hex) root.style.setProperty('--accent', ct.accent_hex);
    hostBgRgb = hexToRgb(ct.bg_primary) || hostBgRgb;
  } else {
    customVars.forEach(v => root.style.removeProperty(v));
    if (theme.mode === 'light') hostBgRgb = [255, 255, 255];
    else if (theme.mode === 'amoled') hostBgRgb = [0, 0, 0];
  }
  const nextBgKey = `${hostBgRgb[0]},${hostBgRgb[1]},${hostBgRgb[2]}`;
  if (nextBgKey !== lastAppliedBgKey) {
    lastAppliedBgKey = nextBgKey;
    invoke('set_window_bg_color', { r: hostBgRgb[0], g: hostBgRgb[1], b: hostBgRgb[2] }).catch(() => {});
  }

  // Apply background image or gradient
  if (theme.background_image) {
    const isGradient =
      theme.background_image.startsWith('linear-gradient') ||
      theme.background_image.startsWith('radial-gradient');
    root.style.setProperty(
      '--bg-image',
      isGradient ? theme.background_image : `url("${theme.background_image}")`
    );
    root.style.setProperty('--bg-image-opacity', (theme.background_opacity ?? 0.15).toString());
    root.style.setProperty('--bg-image-blur', `${theme.background_blur ?? 0}px`);
  } else {
    root.style.setProperty('--bg-image', 'none');
  }

  // Apply custom CSS variables
  Object.entries(theme.custom_css).forEach(([key, value]) => {
    root.style.setProperty(key, value);
  });
}

// ============================================================================
// Window Controls
// ============================================================================

const WindowControls: React.FC<{
  position: 'left' | 'right';
  isMaximized: boolean;
  onToggleMaximize: () => void;
}> = ({ position, isMaximized, onToggleMaximize }) => {
  const appWindow = getCurrentWindow();

  const minimize = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.currentTarget.blur();
    appWindow.minimize();
  };
  const close = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.currentTarget.blur();
    appWindow.close();
  };

  return (
    <div className={clsx('window-controls', position === 'left' ? 'window-controls-left' : 'window-controls-right')}>
      <button type="button" className="window-control-btn minimize" onClick={minimize} aria-label="Свернуть" title="Свернуть">
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1 5h8" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>
      <button
        type="button"
        className="window-control-btn maximize"
        onClick={e => {
          e.currentTarget.blur();
          onToggleMaximize();
        }}
        aria-label={isMaximized ? 'Восстановить' : 'Развернуть'}
        title={isMaximized ? 'Восстановить' : 'Развернуть'}
      >
        {isMaximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M3 1h6v6M1 3h6v6H1z" fill="none" stroke="currentColor" strokeWidth="1.1" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <rect x="1.5" y="1.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1.1" />
          </svg>
        )}
      </button>
      <button className="window-control-btn close" onClick={close} aria-label="Закрыть" title="Закрыть">
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
};

// ============================================================================
// Main App Component
// ============================================================================

const DEFAULT_BOOKMARKS: BookmarkItem[] = [
  { id: 'bm-1', title: 'DuckDuckGo', url: 'https://duckduckgo.com', created_at: Date.now(), order: 0, type: 'bookmark' },
  { id: 'bm-2', title: 'Wikipedia', url: 'https://www.wikipedia.org', created_at: Date.now(), order: 1, type: 'bookmark' },
  { id: 'bm-3', title: 'MDN Web Docs', url: 'https://developer.mozilla.org', created_at: Date.now(), order: 2, type: 'bookmark' },
  { id: 'bm-4', title: 'GitHub', url: 'https://github.com', created_at: Date.now(), order: 3, type: 'bookmark' },
];

export const App: React.FC = () => {
  const { config, loading: configLoading, updateConfig, resetConfig, loadConfig } = useConfig();
  const { windowState } = useWindowState();
  const { profiles, activeProfile, refreshProfiles } = useProfiles(config?.profile.active_profile);

  const initialTabId = useRef(crypto.randomUUID());
  const viewportRef = useRef<HTMLDivElement>(null);
  const [activeTabId, setActiveTabId] = useState<string | null>(initialTabId.current);
  const [tabs, setTabs] = useState<Tab[]>([
    {
      id: initialTabId.current,
      windowId: 'main',
      url: 'about:newtab',
      title: 'Новая вкладка',
      loading: false,
      pinned: false,
      muted: false,
      incognito: false,
      workspaceId: 'personal',
      index: 0,
    },
  ]);
  const [workspaces, setWorkspaces] = useState<Workspace[]>(DEFAULT_WORKSPACES);
  const [activeWorkspaceId, setActiveWorkspaceId] = useState<string>('personal');
  const [tabGroups, setTabGroups] = useState<TabGroup[]>([]);
  const [splitLayout, setSplitLayout] = useState<SplitPaneLayout | null>(null);
  const [closedTabs, setClosedTabs] = useState<ClosedTabEntry[]>([]);
  const [sessionReady, setSessionReady] = useState(false);
  useEffect(() => {
    if (sessionReady && '__AVELLO_SELF_TEST__' in window && viewportRef.current) {
      void Promise.all([invoke('resource_usage'), invoke('list_downloads')])
        .then(() => emit('avello-ready'));
    }
  }, [sessionReady]);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [sidebarPanel, setSidebarPanel] = useState('bookmarks');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState('appearance');
  const [addressDropdownOpen, setAddressDropdownOpen] = useState(false);
  const [zenMode, setZenMode] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [zoom, setZoom] = useState(1);
  const profileId = config?.profile.active_profile;
  const marks = useLibrary<BookmarkItem>(profileId, 'bookmarks', DEFAULT_BOOKMARKS);
  const visits = useLibrary<HistoryEntry>(profileId, 'history', [], config?.privacy.clear_on_exit);
  const { items: bookmarks, setItems: setBookmarks } = marks;
  const { items: history, setItems: setHistory } = visits;
  const ready = marks.ready && visits.ready;
  useCloseGuard();
  const [showBookmarksBar, setShowBookmarksBar] = useState(true);
  const [visionDockExpanded, setVisionDockExpanded] = useState(false);
  const [visionDockHovered, setVisionDockHovered] = useState(false);
  const [visionMenuOpen, setVisionMenuOpen] = useState(false);
  const [extensionsPopoverOpen, setExtensionsPopoverOpen] = useState(false);
  const [extensionsSubTab, setExtensionsSubTab] = useState<'installed' | 'cws'>('installed');
  const [extRefreshSignal, setExtRefreshSignal] = useState(0);
  const [adblockStats, setAdblockStats] = useState<{ enabled: boolean; blocked_count: number }>({
    enabled: true,
    blocked_count: 0,
  });
  const [availableUpdate, setAvailableUpdate] = useState<{
    latest_version: string;
    message: string;
    asset_url?: string | null;
  } | null>(null);
  const [updatePercent, setUpdatePercent] = useState<number | null>(null);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [findState, setFindState] = useState<FindState>({
    open: false,
    query: '',
    activeMatch: 0,
    totalMatches: 0,
  });
  const [readerArticle, setReaderArticle] = useState<ReaderArticle | null>(null);
  const [tabContextMenu, setTabContextMenu] = useState<{
    tabId: string;
    x: number;
    y: number;
  } | null>(null);
  const [workspaceModalOpen, setWorkspaceModalOpen] = useState(false);
  const [newWorkspaceName, setNewWorkspaceName] = useState('');
  const [newWorkspaceColor, setNewWorkspaceColor] = useState('#a855f7');
  const [splitDragging, setSplitDragging] = useState(false);
  const [zenHoverPeek, setZenHoverPeek] = useState(false);
  const [taskManagerOpen, setTaskManagerOpen] = useState(false);
  const [islandDrawerOpen, setIslandDrawerOpen] = useState(false);
  const [islandNotice, setIslandNotice] = useState<IslandNotice | null>(null);
  const [focusMode, setFocusMode] = useState(false);
  const [focusSecondsLeft, setFocusSecondsLeft] = useState<number | null>(null);
  const [boostActive, setBoostActive] = useState(false);
  const [powerStatus, setPowerStatus] = useState<PowerStatus | null>(null);
  const [gameDetected, setGameDetected] = useState(false);
  const [adaptiveLowFx, setAdaptiveLowFx] = useState(false);
  const [downloads, setDownloads] = useState<DownloadItem[]>([]);
  const [, setPeekOpen] = useState(false);
  const autoBoostTriggeredRef = useRef(false);
  const islandNoticeTimerRef = useRef<number | null>(null);

  const showIslandNotice = useCallback(
    (text: string, tone: IslandNotice['tone'] = 'info') => {
      if (islandNoticeTimerRef.current !== null) {
        window.clearTimeout(islandNoticeTimerRef.current);
      }
      setIslandNotice({ id: String(Date.now()), text, tone });
      islandNoticeTimerRef.current = window.setTimeout(() => {
        setIslandNotice(null);
      }, 3600);
    },
    []
  );

  useEffect(() => {
    let unlistenAvail: UnlistenFn | null = null;
    let unlistenProg: UnlistenFn | null = null;

    listen<{ update_available: boolean; latest_version: string; message: string; asset_url?: string | null }>(
      'update-available',
      ev => {
        if (ev.payload?.update_available) {
          setAvailableUpdate(ev.payload);
        }
      }
    ).then(fn => {
      unlistenAvail = fn;
    });

    listen<{ status: string; percent: number }>('update-progress', ev => {
      if (ev.payload) {
        if (ev.payload.status === 'downloading' || ev.payload.status === 'installing') {
          setUpdatePercent(ev.payload.percent);
        } else if (ev.payload.status === 'error') {
          setUpdatePercent(null);
        }
      }
    }).then(fn => {
      unlistenProg = fn;
    });

    return () => {
      if (unlistenAvail) unlistenAvail();
      if (unlistenProg) unlistenProg();
    };
  }, []);

  useEffect(() => {
    invoke<{ enabled: boolean; blocked_count: number }>('get_adblock_stats')
      .then(stats => setAdblockStats(stats))
      .catch(() => {});

    let unlistenAdblock: UnlistenFn | null = null;
    listen<{ enabled: boolean; blocked_count: number }>('adblock-stats', event => {
      if (event.payload) {
        setAdblockStats({
          enabled: Boolean(event.payload.enabled),
          blocked_count: Number(event.payload.blocked_count || 0),
        });
      }
    }).then(fn => {
      unlistenAdblock = fn;
    });

    return () => {
      if (unlistenAdblock) unlistenAdblock();
    };
  }, []);

  useEffect(() => {
    const onClear = () => { setHistory([]); setClosedTabs([]); };
    window.addEventListener('avello-clear-history', onClear);
    return () => window.removeEventListener('avello-clear-history', onClear);
  }, [setHistory]);

  // Sync initial fullscreen state only (never clobber user's open tabs)
  const initialWindowId = windowState?.id;
  const initialWindowFullscreen = windowState?.fullscreen;
  useEffect(() => {
    if (initialWindowId !== undefined && initialWindowFullscreen !== undefined) {
      setZenMode(initialWindowFullscreen);
    }
  }, [initialWindowId, initialWindowFullscreen]);

  // Apply config changes
  useEffect(() => {
    if (config) {
      setZenMode(config.layout.zen_mode);
      setShowBookmarksBar(config.layout.show_bookmarks_bar);
    }
  }, [config]);

  const workspaceTabs = tabs.filter(t => (t.workspaceId || 'personal') === activeWorkspaceId);
  const activeTab = tabs.find(t => t.id === activeTabId) || null;
  const incognito = !!activeTab?.incognito;
  const liveTabs = useRef(tabs);
  liveTabs.current = tabs;
  const currentSpace = useRef(activeWorkspaceId);
  currentSpace.current = activeWorkspaceId;
  const activeSplit = Boolean(
    splitLayout?.enabled &&
      tabs.some(t => t.id === splitLayout.paneIds[0]) &&
      tabs.some(t => t.id === splitLayout.paneIds[1]) &&
      (splitLayout.paneIds[0] === activeTabId || splitLayout.paneIds[1] === activeTabId)
  );
  const visibleTabs = activeSplit && splitLayout
    ? splitLayout.paneIds.map(id => tabs.find(t => t.id === id)).filter((t): t is Tab => Boolean(t))
    : activeTab
      ? [activeTab]
      : [];
  const isWebTab = visibleTabs.some(
    t => !t.url.startsWith('about:') && !t.url.startsWith('browser:')
  );
  const overlayOpen =
    settingsOpen ||
    addressDropdownOpen ||
    extensionsPopoverOpen ||
    commandPaletteOpen ||
    taskManagerOpen ||
    readerArticle !== null ||
    tabContextMenu !== null ||
    workspaceModalOpen ||
    splitDragging;

  useTabPreviews(tabs, activeTab, profileId, overlayOpen);

  const getViewportRect = useCallback(() => {
    const el = viewportRef.current;
    if (!el) return { x: 0, y: 0, width: 0, height: 0 };
    const rect = el.getBoundingClientRect();
    // Native child windows ignore CSS clipping. Round both edges inward.
    const x = Math.max(0, Math.ceil(rect.left));
    const y = Math.max(0, Math.ceil(rect.top));
    return {
      x, y,
      width: Math.max(0, Math.floor(Math.min(rect.right, window.innerWidth)) - x),
      height: Math.max(0, Math.floor(Math.min(rect.bottom, window.innerHeight)) - y),
    };
  }, []);

  const getKeepVisibleTabIds = useCallback(() => {
    if (!activeSplit || !splitLayout) return undefined;
    return splitLayout.paneIds;
  }, [activeSplit, splitLayout]);

  const computePaneRect = useCallback(
    (tabId: string, fullRect: { x: number; y: number; width: number; height: number }) => {
      if (!activeSplit || !splitLayout) return fullRect;
      const paneIdx = splitLayout.paneIds[0] === tabId ? 0 : splitLayout.paneIds[1] === tabId ? 1 : -1;
      if (paneIdx === -1) return fullRect;
      const gap = 8;
      const ratio = Math.min(0.78, Math.max(0.22, splitLayout.ratio));
      if (splitLayout.orientation === 'horizontal') {
        const w0 = Math.max(0, Math.round((fullRect.width - gap) * ratio));
        const w1 = Math.max(0, fullRect.width - gap - w0);
        return paneIdx === 0
          ? { x: fullRect.x, y: fullRect.y, width: w0, height: fullRect.height }
          : { x: fullRect.x + w0 + gap, y: fullRect.y, width: w1, height: fullRect.height };
      }
      const h0 = Math.max(0, Math.round((fullRect.height - gap) * ratio));
      const h1 = Math.max(0, fullRect.height - gap - h0);
      return paneIdx === 0
        ? { x: fullRect.x, y: fullRect.y, width: fullRect.width, height: h0 }
        : { x: fullRect.x, y: fullRect.y + h0 + gap, width: fullRect.width, height: h1 };
    },
    [activeSplit, splitLayout]
  );

  const lastViewportSigRef = useRef<string>('');
  const syncRafRef = useRef<number | null>(null);

  // Sync native child webviews position/size/visibility (supports Split View panes cleanly)
  const syncViewport = useCallback(() => {
    if (syncRafRef.current !== null) {
      cancelAnimationFrame(syncRafRef.current);
    }
    syncRafRef.current = requestAnimationFrame(() => {
      syncRafRef.current = null;
      const rect = getViewportRect();
      const panes: TabViewSpec[] = [];

      if (activeSplit && splitLayout) {
        for (const paneId of splitLayout.paneIds) {
          const paneTab = tabs.find(t => t.id === paneId);
          const paneIsWeb = Boolean(
            paneTab && !paneTab.url.startsWith('about:') && !paneTab.url.startsWith('browser:')
          );
          const paneRect = computePaneRect(paneId, rect);
          panes.push({
            tab_id: paneId,
            x: paneRect.x,
            y: paneRect.y,
            width: paneRect.width,
            height: paneRect.height,
            visible: paneIsWeb && !overlayOpen,
            zoom,
          });
        }
      } else if (activeTabId) {
        const singleWeb = Boolean(
          activeTab && !activeTab.url.startsWith('about:') && !activeTab.url.startsWith('browser:')
        );
        panes.push({
          tab_id: activeTabId,
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
          visible: singleWeb && !overlayOpen,
          zoom,
        });
      }

      const sig =
        panes
          .map(p => `${p.tab_id}:${p.x},${p.y},${p.width},${p.height},${p.visible},${p.zoom}`)
          .join(';') || `empty:${overlayOpen}`;
      if (sig === lastViewportSigRef.current) return;
      lastViewportSigRef.current = sig;
      invoke('sync_tab_views', { panes }).catch(err =>
        console.warn('sync_tab_views failed:', err)
      );
    });
  }, [activeSplit, splitLayout, tabs, activeTabId, activeTab, overlayOpen, zoom, getViewportRect, computePaneRect]);

  useEffect(() => {
    return () => {
      if (syncRafRef.current !== null) cancelAnimationFrame(syncRafRef.current);
    };
  }, []);

  const onResize = useRef(syncViewport);
  onResize.current = syncViewport;

  useEffect(() => {
    syncViewport();
  }, [
    syncViewport,
    sidebarOpen,
    showBookmarksBar,
    zenMode,
    visionDockExpanded,
    visionDockHovered,
    config?.layout.tab_position,
    config?.layout.dock_position,
  ]);

  useEffect(() => {
    if (!ready) return;
    const el = viewportRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => onResize.current());
    ro.observe(el);

    const handleDomResize = () => {
      onResize.current();
    };
    const handleVisibilityOrFocus = () => {
      document.documentElement.dataset.hidden = String(document.hidden);
      if (document.visibilityState === 'visible') {
        lastViewportSigRef.current = '';
        onResize.current();
      }
    };
    window.addEventListener('resize', handleDomResize);
    document.addEventListener('visibilitychange', handleVisibilityOrFocus);

    getCurrentWindow().isMaximized().then(setIsMaximized).catch(() => {});
    const stop = listen<boolean>('window-maximized-changed', event => {
      setIsMaximized(Boolean(event.payload));
      handleDomResize();
    });
    const stopRestore = listen<boolean>('avello-window-restored', () => {
      lastViewportSigRef.current = '';
      onResize.current();
    });

    return () => {
      ro.disconnect();
      window.removeEventListener('resize', handleDomResize);
      document.removeEventListener('visibilitychange', handleVisibilityOrFocus);
      void stop.then(unlisten => unlisten());
      void stopRestore.then(unlisten => unlisten());
    };
  }, [ready]);

  const { sleep: handleSleepTab, restorePosition } = useTabSleep(tabs, setTabs, visibleTabs, config?.advanced);
  const startup = useRef(config);
  if (ready && !startup.current) startup.current = config;

  // Apply startup behavior (restore / homepage / tabs / blank) once config loads
  useEffect(() => {
    const config = startup.current;
    if (!ready || !config) return;
    let cancelled = false;

    const boot = async () => {
      const behavior = config.startup.behavior || 'restore';
      const now = Date.now();
      const fullRect = getViewportRect();

      if (behavior === 'restore' && !config.privacy.clear_on_exit) {
        try {
          const saved = await invoke<SessionData | null>('load_session');
          if (!cancelled && saved && saved.tabs.length > 0) {
            const restoredWorkspaces =
              saved.workspaces?.length > 0 ? saved.workspaces : DEFAULT_WORKSPACES;
            const restoredWsId =
              restoredWorkspaces.some(w => w.id === saved.active_workspace_id)
                ? saved.active_workspace_id
                : restoredWorkspaces[0].id;
            const restoredActiveId =
              saved.active_tab_id && saved.tabs.some(t => t.id === saved.active_tab_id)
                ? saved.active_tab_id
                : saved.tabs[0].id;
            const validSplit =
              saved.split?.enabled && Array.isArray(saved.split.pane_ids) &&
              saved.split.pane_ids.includes(restoredActiveId) &&
              saved.tabs.some(t => t.id === saved.split?.pane_ids[0]) &&
              saved.tabs.some(t => t.id === saved.split?.pane_ids[1])
                ? {
                    enabled: true,
                    orientation: saved.split.orientation,
                    paneIds: saved.split.pane_ids,
                    ratio: saved.split.ratio,
                    focusedPane: 0 as const,
                  }
                : null;
            const visibleOnBoot = new Set<string>([restoredActiveId]);
            if (validSplit) {
              visibleOnBoot.add(validSplit.paneIds[0]);
              visibleOnBoot.add(validSplit.paneIds[1]);
            }

            const restoredTabs: Tab[] = saved.tabs.map((pt, idx) => {
              const isWeb = !pt.url.startsWith('about:') && !pt.url.startsWith('browser:');
              const wakeNow = visibleOnBoot.has(pt.id);
              return {
                id: pt.id,
                windowId: 'main',
                url: pt.url,
                title: pt.title || 'Новая вкладка',
                favicon: pt.favicon || undefined,
                loading: isWeb && wakeNow,
                pinned: pt.pinned,
                muted: pt.muted,
                incognito: false,
                sleeping: isWeb && !wakeNow,
                lastAccessedAt: wakeNow ? now : now - 60_000,
                workspaceId: pt.workspace_id || restoredWsId,
                index: typeof pt.index === 'number' ? pt.index : idx,
              };
            });

            setWorkspaces(restoredWorkspaces);
            setActiveWorkspaceId(restoredWsId);
            setTabs(restoredTabs.map((t, i) => ({
              ...t,
              groupId: saved.tabs[i]?.group_id ?? undefined,
            })));
            setTabGroups(Array.isArray(saved.groups) ? saved.groups : []);
            setActiveTabId(restoredActiveId);
            setSplitLayout(validSplit);

            const keepIds = validSplit ? validSplit.paneIds : undefined;
            for (const tab of restoredTabs) {
              if (visibleOnBoot.has(tab.id) && !tab.url.startsWith('about:')) {
                invoke('navigate_tab', {
                  tabId: tab.id,
                  url: tab.url,
                  x: fullRect.x,
                  y: fullRect.y,
                  width: fullRect.width,
                  height: fullRect.height,
                  visible: true,
                  zoom: config.advanced.default_zoom || 1,
                  incognito: false,
                  keepVisibleTabIds: keepIds,
                }).catch(() => {});
              }
            }
            return;
          }
        } catch (err) {
          console.warn('load_session failed:', err);
        }
      }

      if (behavior === 'homepage' && config.startup.homepage && config.startup.homepage !== 'about:newtab') {
        const homeUrl = config.startup.homepage;
        const tabId = initialTabId.current;
        setTabs([
          {
            id: tabId,
            windowId: 'main',
            url: homeUrl,
            title: homeUrl,
            loading: !homeUrl.startsWith('about:'),
            pinned: false,
            muted: false,
            incognito: false,
            workspaceId: 'personal',
            lastAccessedAt: now,
            index: 0,
          },
        ]);
        setActiveTabId(tabId);
        if (!homeUrl.startsWith('about:')) {
          invoke('navigate_tab', {
            tabId,
            url: homeUrl,
            x: fullRect.x,
            y: fullRect.y,
            width: fullRect.width,
            height: fullRect.height,
            visible: true,
            zoom: config.advanced.default_zoom || 1,
            incognito: false,
          }).catch(() => {});
        }
        return;
      }

      if (behavior === 'tabs' && config.startup.startup_tabs?.length > 0) {
        const startupTabs: Tab[] = config.startup.startup_tabs.map((rawUrl, idx) => {
          const tabId = idx === 0 ? initialTabId.current : crypto.randomUUID();
          const isWeb = !rawUrl.startsWith('about:');
          return {
            id: tabId,
            windowId: 'main',
            url: rawUrl,
            title: rawUrl,
            loading: isWeb && idx === 0,
            pinned: false,
            muted: false,
            incognito: false,
            sleeping: isWeb && idx !== 0,
            workspaceId: 'personal',
            lastAccessedAt: now,
            index: idx,
          };
        });
        setTabs(startupTabs);
        setActiveTabId(startupTabs[0].id);
        if (!startupTabs[0].url.startsWith('about:')) {
          invoke('navigate_tab', {
            tabId: startupTabs[0].id,
            url: startupTabs[0].url,
            x: fullRect.x,
            y: fullRect.y,
            width: fullRect.width,
            height: fullRect.height,
            visible: true,
            zoom: config.advanced.default_zoom || 1,
            incognito: false,
          }).catch(() => {});
        }
        return;
      }

      if (behavior === 'blank') {
        setTabs(prev =>
          prev.map(t => (t.id === initialTabId.current ? { ...t, url: 'about:blank', title: 'Новая вкладка' } : t))
        );
      }
    };

    void boot().finally(() => { if (!cancelled) setSessionReady(true); });
    return () => { cancelled = true; };
  }, [ready, getViewportRect]);

  useSessionSave(sessionReady && !config?.privacy.clear_on_exit, profileId, tabs, activeTabId,
    workspaces, activeWorkspaceId, splitLayout, tabGroups);

  // Listen to native child webview page load, document title, and new-tab link events
  useEffect(() => {
    let unlistenLoad: UnlistenFn | null = null;
    let unlistenTitle: UnlistenFn | null = null;
    let unlistenOpenUrl: UnlistenFn | null = null;

    listen<{ tab_id: string; url: string; loading: boolean }>('tab-page-load', event => {
      const { tab_id, url, loading } = event.payload;
      setTabs(prev =>
        prev.map(t => (t.id === tab_id ? { ...t, url, loading } : t))
      );
      if (loading || !/^https?:/.test(url)) return;
      restorePosition(tab_id, url);
      const tab = liveTabs.current.find(t => t.id === tab_id);
      if (!tab || tab.incognito) return;
      fetchPrivacyFavicon(url).then(icon => {
        if (icon) setTabs(prev => prev.map(t =>
          t.id === tab_id && t.url === url ? { ...t, favicon: icon } : t));
      });
      const entry = { id: crypto.randomUUID(), url, title: tab.title || url, visitedAt: Date.now() };
      setHistory(prev => recordVisit(prev, entry));
    }).then(fn => {
      unlistenLoad = fn;
    });

    listen<{ tab_id: string; title: string }>('tab-title-changed', event => {
      const { tab_id, title } = event.payload;
      if (!title) return;
      const target = liveTabs.current.find(t => t.id === tab_id);
      if (target && !target.incognito && target.url.startsWith('http')) {
        setHistory(hist => {
          const idx = hist.findIndex(h => h.url === target.url);
          if (idx === -1 || hist[idx].title === title) return hist;
          const copy = [...hist];
          copy[idx] = { ...copy[idx], title };
          return copy;
        });
      }
      setTabs(prev => prev.map(t => t.id === tab_id ? { ...t, title } : t));
    }).then(fn => {
      unlistenTitle = fn;
    });

    listen<{ url: string; incognito: boolean; opener: string }>('tab-open-url', event => {
      const targetUrl = event.payload?.url;
      if (!targetUrl) return;
      const newTabId = crypto.randomUUID();
      let title = targetUrl;
      try {
        title = new URL(targetUrl).hostname;
      } catch {
        // fallback to url
      }
      const inheritIncognito = event.payload.incognito;
      const workspaceId = liveTabs.current.find(t => t.id === event.payload.opener)?.workspaceId || currentSpace.current;
      setActiveWorkspaceId(workspaceId);
      setTabs(prev => [
        ...prev,
        {
          id: newTabId,
          windowId: 'main',
          url: targetUrl,
          title,
          loading: true,
          pinned: false,
          muted: false,
          incognito: inheritIncognito, workspaceId,
          lastAccessedAt: Date.now(),
          index: prev.length,
        },
      ]);
      setActiveTabId(newTabId);
      const rect = getViewportRect();
      invoke('navigate_tab', {
        tabId: newTabId,
        url: targetUrl,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
        zoom: 1,
        incognito: inheritIncognito,
      }).catch(err => console.warn('tab-open-url navigate failed:', err));
    }).then(fn => {
      unlistenOpenUrl = fn;
    });

    return () => {
      if (unlistenLoad) unlistenLoad();
      if (unlistenTitle) unlistenTitle();
      if (unlistenOpenUrl) unlistenOpenUrl();
    };
  }, [getViewportRect, restorePosition, setHistory]);

  // Handlers
  const handleNewTab = useCallback(async () => {
    const newTab: Tab = {
      id: crypto.randomUUID(),
      windowId: windowState?.id || 'main',
      url: 'about:newtab',
      title: 'Новая вкладка',
      loading: false,
      pinned: false,
      muted: false,
      incognito: false,
      workspaceId: activeWorkspaceId,
      index: tabs.length,
    };
    setTabs(prev => [...prev, newTab]);
    setActiveTabId(newTab.id);
  }, [windowState, activeWorkspaceId, tabs.length]);

  const handleTabClick = useCallback((id: string) => {
    const now = Date.now();
    const target = tabs.find(t => t.id === id);
    setActiveTabId(id);
    if (target?.sleeping && target.url && !target.url.startsWith('about:')) {
      setTabs(prev =>
        prev.map(t => (t.id === id ? { ...t, sleeping: false, loading: true, lastAccessedAt: now } : t))
      );
      const rect = computePaneRect(id, getViewportRect());
      invoke('navigate_tab', {
        tabId: id,
        url: target.url,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: !overlayOpen,
        zoom,
        incognito: target.incognito,
        keepVisibleTabIds: getKeepVisibleTabIds(),
      }).catch(err => console.error('Failed to wake sleeping tab:', err));
    } else {
      if (target && !target.url.startsWith('about:') && !target.url.startsWith('browser:') && !overlayOpen && !activeSplit) {
        const rect = getViewportRect();
        invoke('sync_active_tab_view', {
          activeTabId: id,
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
          visible: true,
          zoom,
        }).catch(() => {});
      }
      setTabs(prev =>
        prev.map(t => (t.id === id ? { ...t, lastAccessedAt: now } : t))
      );
    }
  }, [tabs, computePaneRect, getViewportRect, getKeepVisibleTabIds, overlayOpen, activeSplit, zoom]);

  const handleToggleMaximize = useCallback(async () => {
    const win = getCurrentWindow();
    const maximized = await win.isMaximized();
    if (maximized) {
      await win.unmaximize();
      setIsMaximized(false);
    } else {
      await win.maximize();
      setIsMaximized(true);
    }
    setTimeout(() => syncViewport(), 60);
  }, [syncViewport]);

  const handleTabClose = useCallback((id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    invoke('close_tab_webview', { tabId: id }).catch(() => {});
    setTabs(prev => {
      const idx = prev.findIndex(t => t.id === id);
      const closing = prev[idx];
      if (closing && !closing.incognito && !closing.url.startsWith('about:')) {
        setClosedTabs(stack =>
          [
            {
              url: closing.url,
              title: closing.title,
              favicon: closing.favicon,
              pinned: closing.pinned,
              workspaceId: closing.workspaceId,
              closedAt: Date.now(),
            },
            ...stack,
          ].slice(0, 25)
        );
      }
      if (splitLayout?.enabled && splitLayout.paneIds.includes(id)) {
        setSplitLayout(null);
      }
      const next = prev.filter(t => t.id !== id);
      if (activeTabId === id) {
        const sameWsNext = next.filter(t => (t.workspaceId || activeWorkspaceId) === activeWorkspaceId);
        const pool = sameWsNext.length > 0 ? sameWsNext : next;
        const slot = sameWsNext.length
          ? prev.slice(0, idx).filter(t => (t.workspaceId || activeWorkspaceId) === activeWorkspaceId).length
          : idx;
        const newActive = pool[slot] || pool[slot - 1] || pool[0] || null;
        if (newActive?.workspaceId) setActiveWorkspaceId(newActive.workspaceId);
        setActiveTabId(newActive?.id || null);
      }
      return next;
    });
  }, [activeTabId, activeWorkspaceId, splitLayout]);

  const handleReopenClosedTab = useCallback(() => {
    if (closedTabs.length === 0) return;
    const [latest, ...rest] = closedTabs;
    setClosedTabs(rest);
    const tabId = crypto.randomUUID();
    const now = Date.now();
    const newTab: Tab = {
      id: tabId,
      windowId: windowState?.id || 'main',
      url: latest.url,
      title: latest.title,
      favicon: latest.favicon,
      loading: !latest.url.startsWith('about:'),
      pinned: latest.pinned,
      muted: false,
      incognito: false,
      sleeping: false,
      lastAccessedAt: now,
      workspaceId: latest.workspaceId || activeWorkspaceId,
      index: tabs.length,
    };
    setTabs(prev => [...prev, newTab]);
    setActiveTabId(tabId);
    if (latest.workspaceId) setActiveWorkspaceId(latest.workspaceId);
    if (!latest.url.startsWith('about:')) {
      const rect = getViewportRect();
      invoke('navigate_tab', {
        tabId,
        url: latest.url,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: !overlayOpen,
        zoom,
        incognito: false,
        keepVisibleTabIds: getKeepVisibleTabIds(),
      }).catch(err => console.warn('Failed to reopen closed tab:', err));
    }
  }, [closedTabs, windowState, activeWorkspaceId, tabs.length, getViewportRect, overlayOpen, zoom, getKeepVisibleTabIds]);

  const handleTabReorder = (from: number, to: number) => {
    const ids = tabs.map(tab => tab.id);
    setTabs(prev => reorderTabs(prev, ids, from, to));
  };

  const reorderWorkspaceTabs = (from: number, to: number) => {
    const ids = workspaceTabs.map(tab => tab.id);
    setTabs(prev => reorderTabs(prev, ids, from, to));
  };

  const {
    containerRef: visionTabsRef,
    draggedTabId: visionDraggedTab,
    dropTargetIndex: visionDropTarget,
    shouldSuppressClick: shouldSuppressVisionClick,
    handlePointerDown: handleVisionTabPointerDown,
  } = useTabDragReorder({
    orientation: 'horizontal',
    onReorder: reorderWorkspaceTabs,
    tabs: workspaceTabs,
    activeTabId,
    scope: activeWorkspaceId + ':' + config?.layout.tab_position + ':' + zenMode + ':' + zenHoverPeek,
  });

  const handleNavigate = useCallback(async (url: string, overrideTabId?: string) => {
    const trimmed = url.trim();
    if (!trimmed) return;

    let finalUrl = trimmed;
    if (trimmed === 'about:newtab' || trimmed === 'about:blank') {
      finalUrl = trimmed;
    } else if (!trimmed.includes('://')) {
      if (trimmed.includes('.') && !trimmed.includes(' ')) {
        finalUrl = `https://${trimmed}`;
      } else {
        const engine = config?.advanced.search_engine || 'google';
        const searchUrls: Record<string, string> = {
          google: 'https://www.google.com/search?q=',
          duckduckgo: 'https://duckduckgo.com/?q=',
          bing: 'https://www.bing.com/search?q=',
          brave: 'https://search.brave.com/search?q=',
          startpage: 'https://www.startpage.com/sp/search?query=',
        };
        finalUrl = `${searchUrls[engine] || searchUrls.google}${encodeURIComponent(trimmed)}`;
      }
    }

    let title = 'Новая вкладка';
    if (finalUrl !== 'about:newtab' && finalUrl !== 'about:blank') {
      try {
        title = new URL(finalUrl).hostname;
      } catch {
        title = finalUrl;
      }
    }

    const isInternal = finalUrl.startsWith('about:');
    const now = Date.now();
    let targetTabId = overrideTabId || activeTabId;
    if (!targetTabId) {
      targetTabId = crypto.randomUUID();
      const newTab: Tab = {
        id: targetTabId,
        windowId: windowState?.id || 'main',
        url: finalUrl,
        title,
        loading: !isInternal,
        pinned: false,
        muted: false,
        incognito,
        sleeping: false,
        lastAccessedAt: now,
        workspaceId: activeWorkspaceId,
        index: tabs.length,
      };
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(targetTabId);
    } else {
      setTabs(prev =>
        prev.map(t =>
          t.id === targetTabId
            ? { ...t, url: finalUrl, title, loading: !isInternal, sleeping: false, lastAccessedAt: now }
            : t
        )
      );
    }

    const fullRect = getViewportRect();
    const rect = computePaneRect(targetTabId, fullRect);
    const targetTab = tabs.find(t => t.id === targetTabId);
    const useIncognito = targetTab ? targetTab.incognito : incognito;
    try {
      await invoke('navigate_tab', {
        tabId: targetTabId,
        url: finalUrl,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: !isInternal && !overlayOpen,
        zoom,
        incognito: useIncognito,
        keepVisibleTabIds: getKeepVisibleTabIds(),
      });
    } catch (e) {
      console.error('navigate_tab failed:', e);
    }
  }, [activeTabId, activeWorkspaceId, tabs, windowState, incognito, config, computePaneRect, getViewportRect, getKeepVisibleTabIds, overlayOpen, zoom]);

  const handleGoBack = useCallback(async () => {
    if (activeTabId) {
      await invoke('tab_go_back', { tabId: activeTabId }).catch(() => {});
    }
  }, [activeTabId]);

  const handleGoForward = useCallback(async () => {
    if (activeTabId) {
      await invoke('tab_go_forward', { tabId: activeTabId }).catch(() => {});
    }
  }, [activeTabId]);

  const handleReload = useCallback(async () => {
    if (activeTabId) {
      await invoke('tab_reload', { tabId: activeTabId }).catch(() => {});
    }
  }, [activeTabId]);

  const handleTabPin = useCallback((id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setTabs(prev => prev.map(t => t.id === id ? { ...t, pinned: !t.pinned } : t));
  }, []);

  const handleTabMute = useCallback((id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setTabs(prev => {
      const target = prev.find(t => t.id === id);
      const nextMuted = !(target?.muted ?? false);
      invoke('set_tab_muted', { tabId: id, muted: nextMuted }).catch(err =>
        console.warn('set_tab_muted failed:', err)
      );
      return prev.map(t => (t.id === id ? { ...t, muted: nextMuted } : t));
    });
  }, []);

  const handleToggleAdblock = useCallback(async () => {
    const nextEnabled = !adblockStats.enabled;
    try {
      const updated = await invoke<{ enabled: boolean; blocked_count: number }>(
        'set_adblock_enabled',
        { enabled: nextEnabled }
      );
      setAdblockStats(updated);
      if (activeTabId && activeTab && !activeTab.url.startsWith('about:')) {
        invoke('tab_reload', { tabId: activeTabId }).catch(() => {});
      }
    } catch (err) {
      console.warn('set_adblock_enabled failed:', err);
    }
  }, [adblockStats.enabled, activeTabId, activeTab]);

  const handleToggleVisionMode = useCallback(() => {
    if (!config) return;
    if (config.layout.tab_position === 'vision') {
      setVisionMenuOpen(false);
      updateConfig('layout.tab_position', 'top');
      return;
    }
    const spatial = READY_THEMES.find(t => t.id === 'vision-pro-spatial') || READY_THEMES[0];
    updateConfig('layout.tab_position', 'vision');
    updateConfig('theme.mode', spatial.mode);
    updateConfig('theme.accent_hex', spatial.accent_hex);
    updateConfig('theme.background_image', spatial.background_image || null);
    updateConfig('theme.background_opacity', spatial.background_opacity);
    updateConfig('theme.background_blur', spatial.background_blur);
    if (spatial.custom_theme) {
      updateConfig('theme.custom_theme', spatial.custom_theme);
    }
    updateConfig('theme.glass_enabled', spatial.glass_enabled ?? true);
    updateConfig('theme.glass_style', spatial.glass_style || 'frosted');
    updateConfig('theme.glass_opacity', spatial.glass_opacity ?? 0.62);
    updateConfig('theme.glass_blur', spatial.glass_blur ?? 24);
    updateConfig('theme.glow_enabled', spatial.glow_enabled ?? true);
    updateConfig('theme.glow_intensity', spatial.glow_intensity ?? 0.78);
  }, [config, updateConfig]);

  const handleCycleGlassStyle = useCallback(() => {
    const order: Array<'frosted' | 'clear' | 'blur'> = ['frosted', 'clear', 'blur'];
    const current = (config?.theme.glass_style || 'frosted') as 'frosted' | 'clear' | 'blur';
    const next = order[(order.indexOf(current) + 1) % order.length];
    updateConfig('theme.glass_enabled', true);
    updateConfig('theme.glass_style', next);
  }, [config?.theme.glass_style, updateConfig]);

  const handleIncognito = useCallback(() => {
    const newTabId = crypto.randomUUID();
    const privateTab: Tab = {
      id: newTabId,
      windowId: windowState?.id || 'main',
      url: 'about:newtab',
      title: 'Инкогнито',
      loading: false,
      pinned: false,
      muted: false,
      incognito: true,
      workspaceId: activeWorkspaceId,
      lastAccessedAt: Date.now(),
      index: tabs.length,
    };
    setTabs(prev => [...prev, privateTab]);
    setActiveTabId(newTabId);
  }, [windowState, tabs.length, activeWorkspaceId]);

  const openSettingsSection = useCallback((section = 'general', extTab: 'installed' | 'cws' = 'installed') => {
    setExtensionsSubTab(extTab);
    setSettingsSection(section);
    setSettingsOpen(true);
  }, []);

  const openUrlInNewTab = useCallback((targetUrl: string) => {
    const newTabId = crypto.randomUUID();
    let title = 'Расширение';
    try {
      title = new URL(targetUrl).hostname || 'Расширение';
    } catch {
      title = targetUrl;
    }
    setTabs(prev => [
      ...prev,
      {
        id: newTabId,
        windowId: windowState?.id || 'main',
        url: targetUrl,
        title,
        loading: true,
        pinned: false,
        muted: false,
        incognito: false,
        workspaceId: activeWorkspaceId,
        lastAccessedAt: Date.now(),
        index: prev.length,
      },
    ]);
    setActiveTabId(newTabId);
    const rect = getViewportRect();
    invoke('navigate_tab', {
      tabId: newTabId,
      url: targetUrl,
      x: rect.x,
      y: rect.y,
      width: rect.width,
      height: rect.height,
      visible: true,
      zoom,
      incognito: false,
      keepVisibleTabIds: getKeepVisibleTabIds(),
    }).catch(err => console.warn('openUrlInNewTab failed:', err));
  }, [windowState, activeWorkspaceId, getViewportRect, zoom, getKeepVisibleTabIds]);

  useEffect(() => {
    const u1 = listen('tray-new-tab', () => {
      void handleNewTab();
    });
    const u2 = listen('tray-incognito', () => {
      void handleIncognito();
    });
    return () => {
      void u1.then(fn => fn());
      void u2.then(fn => fn());
    };
  }, [handleNewTab, handleIncognito]);

  const openSidebarPanel = useCallback((panel: string) => {
    setSidebarOpen(prev => {
      if (prev && sidebarPanel === panel) return false;
      setSidebarPanel(panel);
      return true;
    });
  }, [sidebarPanel]);

  // Prune orphan tab groups automatically when tabs close/ungroup
  useEffect(() => {
    setTabGroups(prev => {
      const next = pruneEmptyGroups(prev, tabs);
      return next.length === prev.length ? prev : next;
    });
  }, [tabs]);

  // Avello Peek (Floating Quick Link Preview above live pages or NTP)
  const handleOpenPeek = useCallback(
    (url: string) => {
      if (!url.startsWith('http://') && !url.startsWith('https://')) return;
      const vp = getViewportRect();
      const pw = Math.min(820, Math.max(420, Math.floor(vp.width * 0.72)));
      const ph = Math.min(600, Math.max(320, Math.floor(vp.height * 0.78)));
      const px = vp.x + Math.max(16, Math.floor((vp.width - pw) / 2));
      const py = vp.y + Math.max(16, Math.floor((vp.height - ph) / 2));
      setPeekOpen(true);
      invoke('open_avello_peek', {
        url,
        x: px,
        y: py,
        width: pw,
        height: ph,
        incognito,
      }).catch(err => console.warn('open_avello_peek failed:', err));
    },
    [getViewportRect, incognito]
  );

  // Avello Boost (Suspend inactive WebView2 tabs + trim OS working sets + throttle FX)
  const handleRunBoost = useCallback(
    async (enableBoostState = true) => {
      if (enableBoostState) setBoostActive(true);
      try {
        const res = await invoke<{ freed_mb: number; suspended_tabs: number }>('trim_browser_memory', {
          excludeTabId: activeTabId,
        });
        showIslandNotice(
          `⚡ Boost: освобождено ${res.freed_mb} МБ · усыплено ${res.suspended_tabs}`,
          'boost'
        );
        return res;
      } catch (e) {
        console.warn('trim_browser_memory failed:', e);
        return { freed_mb: 0, suspended_tabs: 0 };
      }
    },
    [activeTabId, showIslandNotice]
  );

  const handleToggleBoost = useCallback(() => {
    if (boostActive) {
      setBoostActive(false);
      autoBoostTriggeredRef.current = false;
      showIslandNotice('Avello Boost выключен', 'info');
    } else {
      void handleRunBoost(true);
    }
  }, [boostActive, handleRunBoost, showIslandNotice]);

  // Avello Focus (Hide distracting badges/chrome + optional Pomodoro)
  const handleToggleFocus = useCallback(() => {
    setFocusMode(prev => {
      const next = !prev;
      showIslandNotice(next ? 'Режим фокуса включён' : 'Режим фокуса выключен', 'focus');
      return next;
    });
  }, [showIslandNotice]);

  // Pomodoro tick for Avello Focus / Island
  useEffect(() => {
    if (focusSecondsLeft === null) return;
    if (focusSecondsLeft <= 0) {
      setFocusSecondsLeft(null);
      showIslandNotice('⏱️ Таймер фокуса завершён!', 'focus');
      return;
    }
    const t = window.setTimeout(() => {
      setFocusSecondsLeft(s => (s !== null ? s - 1 : null));
    }, 1000);
    return () => window.clearTimeout(t);
  }, [focusSecondsLeft, showIslandNotice]);

  // Sync Downloads -> Avello Island
  useEffect(() => {
    invoke<DownloadItem[]>('list_downloads')
      .then(list => setDownloads(list))
      .catch(() => {});
    const unlisten = listen<DownloadItem>('download-updated', ev => {
      if (!ev.payload) return;
      setDownloads(prev => {
        const idx = prev.findIndex(d => d.id === ev.payload.id);
        if (idx === -1) return [ev.payload, ...prev];
        const copy = [...prev];
        copy[idx] = ev.payload;
        return copy;
      });
      if (ev.payload.state === 'completed') {
        showIslandNotice(`✓ Загружен: ${ev.payload.filename}`, 'success');
      }
    });
    return () => {
      void unlisten.then(fn => fn());
    };
  }, [showIslandNotice]);

  // Adaptive Performance + Laptop Battery Saver + Auto Game Boost loop
  useEffect(() => {
    const checkPerf = async () => {
      if (document.hidden) return;
      try {
        const usage = await invoke<{
          cpu: number;
          memory: number;
          memory_pressure?: boolean;
          power?: PowerStatus;
          game_active?: boolean;
        }>('resource_usage');
        if (usage.power) setPowerStatus(usage.power);
        setGameDetected(Boolean(usage.game_active));

        const threshold = config?.advanced.battery_saver_threshold ?? 25;
        const batterySaver =
          (config?.advanced.battery_saver_auto ?? true) &&
          Boolean(usage.power?.on_battery && usage.power.battery_percent <= threshold);
        const heavyLoad = Boolean(usage.cpu >= 72 || usage.memory_pressure);
        const lowFx =
          Boolean((config?.advanced.adaptive_animations ?? true) && (heavyLoad || batterySaver || boostActive));
        setAdaptiveLowFx(lowFx);

        const effectivePerf = batterySaver ? 'eco' : (config?.advanced.performance_mode || 'optimal');
        document.documentElement.setAttribute('data-performance', effectivePerf);
        document.documentElement.setAttribute(
          'data-focus',
          focusMode ? 'on' : 'off'
        );

        if ((config?.advanced.game_boost_auto ?? true) && usage.game_active && !autoBoostTriggeredRef.current) {
          autoBoostTriggeredRef.current = true;
          void handleRunBoost(true);
        } else if (!usage.game_active && autoBoostTriggeredRef.current) {
          autoBoostTriggeredRef.current = false;
          setBoostActive(false);
        }
      } catch {
        // Ignore transient poll errors
      }
    };
    void checkPerf();
    const id = window.setInterval(checkPerf, 4000);
    return () => window.clearInterval(id);
  }, [config?.advanced, boostActive, focusMode, handleRunBoost]);

  // Listen to native Avello Peek & Sibling Overlay events
  useEffect(() => {
    const u1 = listen<{ url: string }>('avello-peek-url', ev => {
      if (ev.payload?.url) handleOpenPeek(ev.payload.url);
    });
    const u2 = listen<string>('avello-peek-promote', ev => {
      if (ev.payload) openUrlInNewTab(ev.payload);
    });
    const u3 = listen('avello-peek-closed', () => {
      setPeekOpen(false);
    });
    const u4 = listen<string>('tab-process-killed', ev => {
      if (ev.payload) {
        setTabs(prev => prev.map(t => (t.id === ev.payload ? { ...t, sleeping: true, loading: false } : t)));
      }
    });
    const u5 = listen<{ action: string; extra?: any }>('avello-popup-action', ev => {
      const { action, extra } = ev.payload || {};
      setVisionMenuOpen(false);
      setIslandDrawerOpen(false);
      void invoke('sync_overlay_surface', {
        surface: 'popup',
        visible: false,
        x: 0,
        y: 0,
        width: 240,
        height: 280,
      }).catch(() => {});
      if (action === 'new-tab') handleNewTab();
      else if (action === 'incognito') handleIncognito();
      else if (action === 'cycle-glass') handleCycleGlassStyle();
      else if (action === 'toggle-focus') handleToggleFocus();
      else if (action === 'toggle-boost') handleToggleBoost();
      else if (action === 'task-manager') setTaskManagerOpen(true);
      else if (action === 'themes') openSettingsSection('appearance');
      else if (action === 'settings') openSettingsSection('appearance');
      else if (action === 'audio-toggle') ambientAudio.toggle();
      else if (action === 'audio-track' && extra) ambientAudio.selectTrack(extra as AudioTrack, true);
    });
    const u6 = listen('avello-popup-closed', () => {
      setVisionMenuOpen(false);
      setIslandDrawerOpen(false);
    });
    return () => {
      void u1.then(f => f());
      void u2.then(f => f());
      void u3.then(f => f());
      void u4.then(f => f());
      void u5.then(f => f());
      void u6.then(f => f());
    };
  }, [handleOpenPeek, handleNewTab, handleIncognito, handleCycleGlassStyle, handleToggleFocus, handleToggleBoost, openSettingsSection, openUrlInNewTab]);

  // Listen to floating native Sidebar Overlay events
  useEffect(() => {
    const u = listen<{ type: string; data?: any }>('avello-sidebar-action', ev => {
      const { type, data } = ev.payload || {};
      if (type === 'close') setSidebarOpen(false);
      else if (type === 'panel' && typeof data === 'string') setSidebarPanel(data);
      else if (type === 'settings') {
        setSidebarOpen(false);
        openSettingsSection(typeof data === 'string' ? data : 'appearance');
      } else if (type === 'navigate' && typeof data === 'string') {
        setSidebarOpen(false);
        void handleNavigate(data);
      } else if (type === 'new-tab') {
        handleNewTab();
      } else if (type === 'tab-click' && typeof data === 'string') {
        handleTabClick(data);
      } else if (type === 'tab-close' && typeof data === 'string') {
        handleTabClose(data, { stopPropagation: () => {} } as any);
      } else if (type === 'tab-pin' && typeof data === 'string') {
        setTabs(prev => prev.map(t => (t.id === data ? { ...t, pinned: !t.pinned } : t)));
      } else if (type === 'tab-mute' && typeof data === 'string') {
        void invoke('set_tab_muted', { tabId: data, muted: !tabs.find(t => t.id === data)?.muted }).catch(() => {});
        setTabs(prev => prev.map(t => (t.id === data ? { ...t, muted: !t.muted } : t)));
      } else if (type === 'add-bookmark' && data) {
        setBookmarks(prev => [...prev, data]);
      } else if (type === 'remove-bookmark' && typeof data === 'string') {
        setBookmarks(prev => prev.filter(b => b.id !== data));
      } else if (type === 'update-bookmark' && data) {
        setBookmarks(prev => prev.map(b => (b.id === data.id ? { ...b, title: data.title, url: data.url } : b)));
      } else if (type === 'clear-history') {
        setHistory([]);
      }
    });
    return () => {
      void u.then(f => f());
    };
  }, [tabs, handleNavigate, handleNewTab, handleTabClick, handleTabClose, setBookmarks, setHistory, openSettingsSection]);

  // Sync floating Sidebar native sibling overlay over active websites (never alters site width!)
  const sidebarOverlayActive = Boolean(config && (config.layout.sidebar_overlay ?? true) && config.layout.tab_position !== 'left');
  useEffect(() => {
    const showNativeSidebar = sidebarOpen && isWebTab && sidebarOverlayActive && !overlayOpen;
    if (!showNativeSidebar) {
      void invoke('sync_overlay_surface', {
        surface: 'sidebar',
        visible: false,
        x: 0,
        y: 0,
        width: 280,
        height: 400,
      }).catch(() => {});
      return;
    }
    const vp = getViewportRect();
    const w = Math.min(config?.layout.sidebar_width ?? 280, Math.max(220, vp.width - 60));
    const sx = config?.layout.dock_position === 'right' ? vp.x + vp.width - w : vp.x;
    void invoke('sync_overlay_surface', {
      surface: 'sidebar',
      visible: true,
      x: sx,
      y: vp.y,
      width: w,
      height: Math.max(200, vp.height),
      payload: {
        activePanel: sidebarPanel,
        profiles,
        activeProfile,
        bookmarks,
        history,
        tabs,
        groups: tabGroups,
        activeTabId,
        language: config?.advanced.language || 'ru',
      },
    }).catch(() => {});
  }, [
    sidebarOpen,
    isWebTab,
    sidebarOverlayActive,
    overlayOpen,
    sidebarPanel,
    profiles,
    activeProfile,
    bookmarks,
    history,
    tabs,
    tabGroups,
    activeTabId,
    config?.layout.sidebar_width,
    config?.layout.dock_position,
    config?.advanced.language,
    getViewportRect,
  ]);

  const handleTogglePlusOrb = useCallback(
    (anchor: DOMRect | null, nextOpen: boolean) => {
      setVisionMenuOpen(nextOpen);
      if (!isWebTab) {
        if (!nextOpen) {
          void invoke('sync_overlay_surface', {
            surface: 'popup',
            visible: false,
            x: 0,
            y: 0,
            width: 248,
            height: 310,
          }).catch(() => {});
        }
        return;
      }
      if (!nextOpen || !anchor) {
        void invoke('sync_overlay_surface', {
          surface: 'popup',
          visible: false,
          x: 0,
          y: 0,
          width: 248,
          height: 310,
        }).catch(() => {});
        return;
      }
      const w = 248;
      const h = 326;
      const dockPos = config?.layout.dock_position ?? 'left';
      let px = Math.round(anchor.right + 10);
      let py = Math.round(anchor.top);
      if (dockPos === 'right') {
        px = Math.max(12, Math.round(anchor.left - w - 10));
      } else if (dockPos === 'top') {
        px = Math.min(window.innerWidth - w - 12, Math.round(anchor.left));
        py = Math.round(anchor.bottom + 8);
      } else if (dockPos === 'bottom') {
        px = Math.min(window.innerWidth - w - 12, Math.round(anchor.left));
        py = Math.max(12, Math.round(anchor.top - h - 8));
      }
      void invoke('sync_overlay_surface', {
        surface: 'popup',
        visible: true,
        x: px,
        y: py,
        width: w,
        height: h,
        payload: {
          kind: 'quick-menu',
          glassStyle: config?.theme.glass_style || 'frosted',
          focusMode,
          boostActive,
        },
      }).catch(() => {});
    },
    [isWebTab, config?.layout.dock_position, config?.theme.glass_style, focusMode, boostActive]
  );

  const handleAssignGroup = useCallback((tabId: string, groupId: string | undefined) => {
    setTabs(prev => assignTabGroup(prev, tabId, groupId));
  }, []);

  const handleCreateGroupForTab = useCallback(
    (tabId: string, title: string, color: string) => {
      const tab = tabs.find(t => t.id === tabId);
      const wsId = tab?.workspaceId || activeWorkspaceId;
      const grp = createGroupRecord(title, color, wsId);
      setTabGroups(prev => [...prev, grp]);
      setTabs(prev => assignTabGroup(prev, tabId, grp.id));
    },
    [tabs, activeWorkspaceId]
  );

  const handleToggleGroupCollapse = useCallback((groupId: string) => {
    setTabGroups(prev => toggleGroupCollapsed(prev, groupId));
  }, []);

  const handleCloseGroup = useCallback(
    (groupId: string) => {
      const toClose = tabs.filter(t => t.groupId === groupId);
      toClose.forEach(t => {
        invoke('close_tab_webview', { tabId: t.id }).catch(() => {});
      });
      setTabs(prev => prev.filter(t => t.groupId !== groupId));
      setTabGroups(prev => prev.filter(g => g.id !== groupId));
    },
    [tabs]
  );

  const handleAddBookmark = useCallback((bookmark: BookmarkItem) => {
    setBookmarks(prev => [...prev, bookmark]);
  }, [setBookmarks]);

  const handleRemoveBookmark = useCallback((id: string) => {
    setBookmarks(prev => prev.filter(b => b.id !== id));
  }, [setBookmarks]);

  const handleUpdateBookmark = useCallback((id: string, title: string, url: string) => {
    setBookmarks(prev => prev.map(b => (b.id === id ? { ...b, title, url } : b)));
  }, [setBookmarks]);

  const isCurrentBookmarked = Boolean(
    activeTab && !activeTab.url.startsWith('about:') && bookmarks.some(b => b.url === activeTab.url)
  );

  const handleToggleBookmark = useCallback(() => {
    if (!activeTab || activeTab.url.startsWith('about:')) return;
    const existing = bookmarks.find(b => b.url === activeTab.url);
    if (existing) {
      setBookmarks(prev => prev.filter(b => b.id !== existing.id));
    } else {
      setBookmarks(prev => [
        ...prev,
        {
          id: crypto.randomUUID(),
          title: activeTab.title || activeTab.url,
          url: activeTab.url,
          created_at: Date.now(),
          order: prev.length,
          type: 'bookmark',
        },
      ]);
    }
  }, [activeTab, bookmarks, setBookmarks]);

  const handleClearHistory = useCallback(() => {
    setHistory([]);
  }, [setHistory]);

  const handleImportBookmarks = useCallback((items: ImportedBookmark[]) => {
    const seen = new Set(bookmarks.map(b => b.url));
    const fresh: BookmarkItem[] = [];
    for (const item of items) {
      if (!item.url || seen.has(item.url)) continue;
      seen.add(item.url);
      fresh.push({ id: crypto.randomUUID(), title: item.title || item.url, url: item.url,
        created_at: item.created_at || Date.now(), order: bookmarks.length + fresh.length, type: 'bookmark' });
    }
    setBookmarks(prev => [...prev, ...fresh]);
    return fresh.length;
  }, [bookmarks, setBookmarks]);

  const handleImportHistory = useCallback((items: ImportedHistoryEntry[]) => {
    const seen = new Set(history.map(h => h.url));
    const fresh: HistoryEntry[] = [];
    for (const item of items) {
      if (!item.url || seen.has(item.url)) continue;
      seen.add(item.url);
      fresh.push({ id: crypto.randomUUID(), url: item.url, title: item.title || item.url,
        visitedAt: item.visited_at || Date.now() });
    }
    setHistory(prev => [...fresh, ...prev].sort((a, b) => b.visitedAt - a.visitedAt));
    return fresh.length;
  }, [history, setHistory]);

  const handleRestoreBackup = useCallback(
    (payload: {
      bookmarks?: BookmarkItem[] | null;
      history?: HistoryEntry[] | null;
      speed_dial?: unknown;
      workspaces?: Workspace[] | null;
    }) => {
      if (Array.isArray(payload.bookmarks)) {
        setBookmarks(payload.bookmarks);
      }
      if (Array.isArray(payload.history)) {
        setHistory(payload.history);
      }
      if (Array.isArray(payload.workspaces) && payload.workspaces.length > 0) {
        setWorkspaces(payload.workspaces);
      }
      if (Array.isArray(payload.speed_dial)) {
        try {
          localStorage.setItem(speedDialKey(), JSON.stringify(payload.speed_dial));
        } catch {
          // ignore
        }
      }
    },
    [setHistory, setBookmarks]
  );

  const wakeTabIfNeeded = useCallback(
    (tab: Tab, splitCtx?: SplitPaneLayout | null) => {
      if (!tab.sleeping || !tab.url || tab.url.startsWith('about:')) return;
      const now = Date.now();
      setTabs(prev =>
        prev.map(t => (t.id === tab.id ? { ...t, sleeping: false, loading: true, lastAccessedAt: now } : t))
      );
      const rect = getViewportRect();
      invoke('navigate_tab', {
        tabId: tab.id,
        url: tab.url,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
        zoom,
        incognito: tab.incognito,
        keepVisibleTabIds: splitCtx?.enabled ? splitCtx.paneIds : undefined,
      }).catch(() => {});
    },
    [getViewportRect, zoom]
  );

  // Closing a foreground tab can select a discarded one without a click.
  useEffect(() => {
    if (activeTab?.sleeping) wakeTabIfNeeded(activeTab, splitLayout);
  }, [activeTab, splitLayout, wakeTabIfNeeded]);

  const handleSelectWorkspace = useCallback(
    (wsId: string) => {
      setActiveWorkspaceId(wsId);
      const wsTabs = tabs.filter(t => (t.workspaceId || 'personal') === wsId);
      if (wsTabs.length > 0) {
        const sorted = [...wsTabs].sort((a, b) => (b.lastAccessedAt || 0) - (a.lastAccessedAt || 0));
        const pick = sorted[0];
        setActiveTabId(pick.id);
        wakeTabIfNeeded(pick, splitLayout);
      } else {
        const newTab: Tab = {
          id: crypto.randomUUID(),
          windowId: windowState?.id || 'main',
          url: 'about:newtab',
          title: 'Новая вкладка',
          loading: false,
          pinned: false,
          muted: false,
          incognito,
          workspaceId: wsId,
          lastAccessedAt: Date.now(),
          index: tabs.length,
        };
        setTabs(prev => [...prev, newTab]);
        setActiveTabId(newTab.id);
      }
    },
    [tabs, splitLayout, wakeTabIfNeeded, windowState, incognito]
  );

  const handleCreateWorkspace = useCallback(() => {
    const trimmed = newWorkspaceName.trim();
    if (!trimmed) return;
    const ws: Workspace = {
      id: `ws-${Date.now()}`,
      name: trimmed,
      icon: 'fa-solid fa-layer-group',
      color: newWorkspaceColor,
      created_at: Date.now(),
    };
    setWorkspaces(prev => [...prev, ws]);
    setWorkspaceModalOpen(false);
    setNewWorkspaceName('');
    handleSelectWorkspace(ws.id);
  }, [newWorkspaceName, newWorkspaceColor, handleSelectWorkspace]);

  const handleToggleSplitView = useCallback(
    (orientation?: 'horizontal' | 'vertical') => {
      if (!activeTabId) return;
      if (activeSplit && splitLayout) {
        if (orientation && splitLayout.orientation !== orientation) {
          setSplitLayout({ ...splitLayout, orientation });
        } else {
          setSplitLayout(null);
        }
        return;
      }
      const orient = orientation || 'horizontal';
      const candidate = workspaceTabs.find(t => t.id !== activeTabId);
      if (candidate) {
        const nextSplit: SplitPaneLayout = {
          enabled: true,
          orientation: orient,
          paneIds: [activeTabId, candidate.id],
          ratio: 0.5,
          focusedPane: 0,
        };
        setSplitLayout(nextSplit);
        wakeTabIfNeeded(candidate, nextSplit);
      } else {
        const partnerTab: Tab = {
          id: crypto.randomUUID(),
          windowId: windowState?.id || 'main',
          url: 'about:newtab',
          title: 'Новая вкладка',
          loading: false,
          pinned: false,
          muted: false,
          incognito,
          workspaceId: activeWorkspaceId,
          lastAccessedAt: Date.now(),
          index: tabs.length,
        };
        setTabs(prev => [...prev, partnerTab]);
        setSplitLayout({
          enabled: true,
          orientation: orient,
          paneIds: [activeTabId, partnerTab.id],
          ratio: 0.5,
          focusedPane: 1,
        });
      }
    },
    [activeTabId, activeSplit, splitLayout, workspaceTabs, wakeTabIfNeeded, windowState, incognito, activeWorkspaceId, tabs.length]
  );

  const handleSplitWithTab = useCallback(
    (otherTabId: string) => {
      if (!activeTabId || activeTabId === otherTabId) return;
      const other = tabs.find(t => t.id === otherTabId);
      if (!other) return;
      const nextSplit: SplitPaneLayout = {
        enabled: true,
        orientation: splitLayout?.orientation || 'horizontal',
        paneIds: [activeTabId, otherTabId],
        ratio: 0.5,
        focusedPane: 0,
      };
      setSplitLayout(nextSplit);
      wakeTabIfNeeded(other, nextSplit);
    },
    [activeTabId, tabs, splitLayout, wakeTabIfNeeded]
  );

  const handleDuplicateTab = useCallback(
    (tabId: string) => {
      const src = tabs.find(t => t.id === tabId);
      if (!src) return;
      const newId = crypto.randomUUID();
      const dup: Tab = {
        ...src,
        id: newId,
        loading: !src.url.startsWith('about:'),
        sleeping: false,
        lastAccessedAt: Date.now(),
        index: tabs.length,
      };
      setTabs(prev => [...prev, dup]);
      setActiveTabId(newId);
      if (!dup.url.startsWith('about:')) {
        const rect = getViewportRect();
        invoke('navigate_tab', {
          tabId: newId,
          url: dup.url,
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
          visible: !overlayOpen,
          zoom,
          incognito: dup.incognito,
          keepVisibleTabIds: getKeepVisibleTabIds(),
        }).catch(() => {});
      }
    },
    [tabs, getViewportRect, overlayOpen, zoom, getKeepVisibleTabIds]
  );


  const handleMoveTabToWorkspace = useCallback(
    (tabId: string, wsId: string) => {
      setTabs(prev => prev.map(t => (t.id === tabId ? { ...t, workspaceId: wsId } : t)));
      if (tabId === activeTabId) {
        setActiveWorkspaceId(wsId);
      }
    },
    [activeTabId]
  );

  const handleCloseOtherTabs = useCallback(
    (keepId: string) => {
      tabs.forEach(t => {
        if (t.id !== keepId && !t.pinned) {
          invoke('close_tab_webview', { tabId: t.id }).catch(() => {});
        }
      });
      if (splitLayout?.enabled) setSplitLayout(null);
      setTabs(prev => prev.filter(t => t.id === keepId || t.pinned));
      setActiveTabId(keepId);
    },
    [tabs, splitLayout]
  );

  const handleOpenDevTools = useCallback((tabId: string) => {
    invoke('tab_open_devtools', { tabId }).catch(() => {});
  }, []);

  const handleFindQueryChange = useCallback(
    (query: string) => {
      setFindState(prev => ({ ...prev, query }));
      if (!activeTabId || !isWebTab) {
        setFindState(prev => ({ ...prev, totalMatches: 0, activeMatch: 0 }));
        return;
      }
      invoke<{ totalMatches: number; activeMatch: number }>('tab_find_in_page', {
        tabId: activeTabId,
        query,
        forward: true,
        reset: true,
      })
        .then(res => {
          setFindState(prev => ({
            ...prev,
            totalMatches: res?.totalMatches || 0,
            activeMatch: res?.activeMatch || 0,
          }));
        })
        .catch(() => {});
    },
    [activeTabId, isWebTab]
  );

  const handleFindStep = useCallback(
    (forward: boolean) => {
      if (!activeTabId || !isWebTab || !findState.query.trim()) return;
      invoke<{ totalMatches: number; activeMatch: number }>('tab_find_in_page', {
        tabId: activeTabId,
        query: findState.query,
        forward,
        reset: false,
      })
        .then(res => {
          setFindState(prev => ({
            ...prev,
            totalMatches: res?.totalMatches || 0,
            activeMatch: res?.activeMatch || 0,
          }));
        })
        .catch(() => {});
    },
    [activeTabId, isWebTab, findState.query]
  );

  const handleCloseFindBar = useCallback(() => {
    if (activeTabId) {
      invoke('tab_find_in_page', {
        tabId: activeTabId,
        query: '',
        forward: true,
        reset: true,
      }).catch(() => {});
    }
    setFindState({ open: false, query: '', activeMatch: 0, totalMatches: 0 });
  }, [activeTabId]);

  const handleToggleReaderMode = useCallback(async () => {
    if (readerArticle) {
      setReaderArticle(null);
      return;
    }
    if (!activeTabId || !isWebTab) return;
    try {
      const data = await invoke<ReaderArticle & { error?: string }>('extract_tab_reader_content', {
        tabId: activeTabId,
      });
      if (data && !data.error && data.contentHtml) {
        setReaderArticle(data);
      }
    } catch (e) {
      console.warn('Reader mode failed:', e);
    }
  }, [readerArticle, activeTabId, isWebTab]);

  const handleSplitterPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!activeSplit || !splitLayout || !viewportRef.current) return;
      e.preventDefault();
      const box = viewportRef.current.getBoundingClientRect();
      setSplitDragging(true);

      const onMove = (ev: PointerEvent) => {
        const raw =
          splitLayout.orientation === 'horizontal'
            ? (ev.clientX - box.left) / Math.max(1, box.width)
            : (ev.clientY - box.top) / Math.max(1, box.height);
        const clamped = Math.min(0.78, Math.max(0.22, Math.round(raw * 100) / 100));
        setSplitLayout(prev => (prev ? { ...prev, ratio: clamped } : null));
      };

      const onUp = () => {
        setSplitDragging(false);
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
      };

      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
    },
    [activeSplit, splitLayout]
  );

  const commandActions: CommandPaletteAction[] = [
    {
      id: 'task-manager',
      label: 'Диспетчер задач Avello (RAM и CPU вкладок)',
      subtitle: 'Потребление ресурсов каждой вкладкой, GPU и управление процессами',
      shortcut: 'Shift+Esc',
      icon: 'settings',
      run: () => setTaskManagerOpen(true),
    },
    {
      id: 'avello-focus',
      label: focusMode ? 'Выйти из Avello Focus' : 'Включить Avello Focus',
      subtitle: 'Скрыть отвлекающие элементы и включить режим концентрации',
      shortcut: 'Ctrl+Shift+F',
      icon: 'zen',
      run: handleToggleFocus,
    },
    {
      id: 'avello-boost',
      label: boostActive ? 'Отключить Avello Boost' : 'Avello Boost (освободить ОЗУ)',
      subtitle: 'Усыпить фоновые вкладки и сжать память процессов',
      icon: 'zen',
      run: handleToggleBoost,
    },
    {
      id: 'resources',
      label: 'Монитор ресурсов',
      subtitle: 'Загрузка процессора, память и число загруженных страниц',
      icon: 'settings',
      run: () => openSettingsSection('performance'),
    },
    {
      id: 'sleep-idle',
      label: 'Освободить память',
      subtitle: 'Усыпить неактивные вкладки без ввода, звонков и воспроизведения',
      icon: 'zen',
      run: async () => {
        for (const tab of tabs) await handleSleepTab(tab.id);
      },
    },
    {
      id: 'new-tab',
      label: 'Новая вкладка',
      subtitle: 'Открыть стартовую страницу в текущем пространстве',
      shortcut: 'Ctrl+T',
      icon: 'newtab',
      run: handleNewTab,
    },
    {
      id: 'incognito',
      label: 'Новая вкладка Инкогнито',
      subtitle: 'Без сохранения истории, куки и сессии',
      shortcut: 'Ctrl+Shift+N',
      icon: 'incognito',
      run: handleIncognito,
    },
    {
      id: 'reopen-closed',
      label: 'Восстановить закрытую вкладку',
      subtitle: closedTabs.length > 0 ? closedTabs[0].title : 'Стек закрытых вкладок пуст',
      shortcut: 'Ctrl+Shift+T',
      icon: 'reopen',
      run: handleReopenClosedTab,
    },
    {
      id: 'split-h',
      label: activeSplit && splitLayout?.orientation === 'horizontal' ? 'Закрыть Split View' : 'Split View: слева / справа',
      subtitle: 'Открыть две вкладки рядом в одном окне',
      shortcut: 'Ctrl+\\',
      icon: activeSplit ? 'split-close' : 'split-h',
      run: () => handleToggleSplitView('horizontal'),
    },
    {
      id: 'split-v',
      label: activeSplit && splitLayout?.orientation === 'vertical' ? 'Закрыть Split View' : 'Split View: сверху / снизу',
      subtitle: 'Вертикальное разделение экрана',
      icon: 'split-v',
      run: () => handleToggleSplitView('vertical'),
    },
    {
      id: 'reader',
      label: readerArticle ? 'Закрыть режим чтения' : 'Режим чтения (Reader Mode)',
      subtitle: 'Очистить статью от рекламы и боковых блоков',
      shortcut: 'Alt+R',
      icon: 'reader',
      run: handleToggleReaderMode,
    },
    {
      id: 'find',
      label: 'Поиск на странице',
      shortcut: 'Ctrl+F',
      icon: 'find',
      run: () => setFindState(prev => ({ ...prev, open: true })),
    },
    {
      id: 'adblock',
      label: adblockStats.enabled ? 'Выключить встроенный AdBlock' : 'Включить встроенный AdBlock',
      subtitle: `Заблокировано в этой сессии: ${adblockStats.blocked_count}`,
      icon: 'adblock',
      run: handleToggleAdblock,
    },
    {
      id: 'zen',
      label: zenMode ? 'Выйти из Zen Mode' : 'Включить Zen Mode',
      shortcut: 'F11',
      icon: 'bookmarks',
      run: () => setZenMode(z => !z),
    },
    {
      id: 'bookmarks-bar',
      label: showBookmarksBar ? 'Скрыть панель закладок' : 'Показать панель закладок',
      shortcut: 'Ctrl+B',
      icon: 'bookmarks',
      run: () => setShowBookmarksBar(b => !b),
    },
    {
      id: 'privacy',
      label: 'Настройки приватности и инспектор запросов',
      icon: 'privacy',
      run: () => openSettingsSection('privacy'),
    },
    {
      id: 'extensions',
      label: 'Плагины и расширения (WebView2 / .crx / .zip)',
      icon: 'settings',
      run: () => openSettingsSection('extensions'),
    },
    {
      id: 'import-export',
      label: 'Импорт и экспорт паролей и данных браузеров',
      icon: 'settings',
      run: () => openSettingsSection('import_export'),
    },
    {
      id: 'settings',
      label: 'Открыть настройки Avello',
      icon: 'settings',
      run: () => openSettingsSection('appearance'),
    },
  ];

  // Keyboard shortcuts
  useEffect(() => {
    const handleKeyDown = async (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();

      if (mod && (key === 'k' || (e.shiftKey && key === 'p'))) {
        e.preventDefault();
        setCommandPaletteOpen(prev => !prev);
      } else if (mod && e.shiftKey && key === 'f') {
        e.preventDefault();
        handleToggleFocus();
      } else if (mod && key === 'f') {
        e.preventDefault();
        setFindState(prev => ({ ...prev, open: true }));
      } else if (e.altKey && key === 'r') {
        e.preventDefault();
        handleToggleReaderMode();
      } else if (mod && e.key === '\\') {
        e.preventDefault();
        handleToggleSplitView('horizontal');
      } else if (mod && key === 't' && e.shiftKey) {
        e.preventDefault();
        handleReopenClosedTab();
      } else if (mod && key === 't') {
        e.preventDefault();
        handleNewTab();
      } else if (mod && key === 'w') {
        e.preventDefault();
        if (activeTabId) handleTabClose(activeTabId, { stopPropagation: () => {} } as any);
      } else if (mod && key === 'l') {
        e.preventDefault();
        (document.querySelector('.address-bar-input') as HTMLElement | null)?.focus();
      } else if (mod && key === 'n') {
        e.preventDefault();
        if (e.shiftKey) {
          handleIncognito();
        } else {
          handleNewTab();
        }
      } else if ((mod && key === 'r') || e.key === 'F5') {
        e.preventDefault();
        handleReload();
      } else if (e.altKey && e.key === 'ArrowLeft') {
        e.preventDefault();
        handleGoBack();
      } else if (e.altKey && e.key === 'ArrowRight') {
        e.preventDefault();
        handleGoForward();
      } else if (mod && e.key === 'Tab') {
        e.preventDefault();
        if (tabs.length > 1 && activeTabId) {
          const curIdx = tabs.findIndex(t => t.id === activeTabId);
          const nextIdx = e.shiftKey
            ? (curIdx - 1 + tabs.length) % tabs.length
            : (curIdx + 1) % tabs.length;
          handleTabClick(tabs[nextIdx].id);
        }
      } else if (mod && e.key >= '1' && e.key <= '9') {
        e.preventDefault();
        const num = parseInt(e.key, 10);
        const target = num === 9 ? tabs[tabs.length - 1] : tabs[num - 1];
        if (target) handleTabClick(target.id);
      } else if (mod && (e.key === '=' || e.key === '+')) {
        e.preventDefault();
        setZoom(z => Math.min(2.5, Math.round((z + 0.1) * 10) / 10));
      } else if (mod && e.key === '-') {
        e.preventDefault();
        setZoom(z => Math.max(0.5, Math.round((z - 0.1) * 10) / 10));
      } else if (mod && e.key === '0') {
        e.preventDefault();
        setZoom(1);
      } else if (mod && key === 'm') {
        e.preventDefault();
        if (activeTabId) handleTabMute(activeTabId, { stopPropagation: () => {} } as any);
      } else if (e.shiftKey && e.key === 'Escape') {
        e.preventDefault();
        setTaskManagerOpen(prev => !prev);
      } else if (e.key === 'F11') {
        e.preventDefault();
        const win = getCurrentWindow();
        const fs = await win.isFullscreen();
        await win.setFullscreen(!fs);
        setZenMode(!fs);
      } else if (mod && key === 'b') {
        e.preventDefault();
        setShowBookmarksBar(prev => !prev);
      } else if (mod && key === 'h') {
        e.preventDefault();
        openSidebarPanel('history');
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [
    handleNewTab,
    handleReopenClosedTab,
    handleToggleReaderMode,
    handleToggleSplitView,
    handleTabClose,
    handleReload,
    handleGoBack,
    handleGoForward,
    handleTabClick,
    handleTabMute,
    activeTabId,
    tabs,
    handleIncognito,
    openSidebarPanel,
    handleToggleFocus,
  ]);

  if (marks.error || visits.error) {
    return <div className="browser-app flex-center" role="alert">
      Не удалось сохранить или загрузить библиотеку. {marks.error || visits.error}
      <button className="btn" onClick={() => window.location.reload()}>Повторить</button>
    </div>;
  }
  if (configLoading || (config && !ready)) {
    return (
      <div className="browser-app flex-center">
        <span className="tab-spinner-ring tab-spinner-lg" aria-hidden="true" />
      </div>
    );
  }

  if (!config) {
    return (
      <div className="browser-app flex-center">
        <div className="text-error">Failed to load configuration</div>
      </div>
    );
  }

  const tabPosition = config.layout.tab_position;
  const isVisionMode = tabPosition === 'vision';
  const dockPosition = config.layout.dock_position ?? 'left';
  const getPillFavicon = (url: string, favicon?: string) => {
    if (url.startsWith('about:') || url.startsWith('browser:')) return undefined;
    return pickDisplayFavicon(url, favicon, undefined, 32);
  };
  const windowControlsNode = (
    <WindowControls
      position={config.layout.window_controls}
      isMaximized={isMaximized}
      onToggleMaximize={handleToggleMaximize}
    />
  );

  return (
    <Fragment>
      {settingsOpen && <React.Suspense fallback={<div className="native-loading-pill">Открываем настройки…</div>}>
      <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        config={config}
        updateConfig={updateConfig}
        onResetConfig={resetConfig}
        onReloadConfig={loadConfig}
        initialSection={settingsSection}
        profiles={profiles}
        onProfilesChanged={refreshProfiles}
        bookmarks={bookmarks}
        history={history}
        workspaces={workspaces}
        onImportBookmarks={handleImportBookmarks}
        onImportHistory={handleImportHistory}
        onRestoreBackup={handleRestoreBackup}
        onNavigateUrl={openUrlInNewTab}
        onExtensionsUpdated={() => setExtRefreshSignal(s => s + 1)}
        initialExtensionsSubTab={extensionsSubTab}
        tabs={tabs}
        activeTabId={activeTabId}
        boostActive={boostActive}
        onSelectTab={handleTabClick}
        onSleepTab={handleSleepTab}
        onRunBoost={() => handleRunBoost(true)}
      />
      </React.Suspense>}

      <TaskManagerModal
        open={taskManagerOpen}
        tabs={tabs}
        activeTabId={activeTabId}
        boostActive={boostActive}
        onClose={() => setTaskManagerOpen(false)}
        onSelectTab={id => {
          const target = tabs.find(t => t.id === id);
          if (target?.workspaceId && target.workspaceId !== activeWorkspaceId) {
            setActiveWorkspaceId(target.workspaceId);
          }
          handleTabClick(id);
        }}
        onSleepTab={handleSleepTab}
        onRunBoost={() => handleRunBoost(true)}
      />

      <CommandPalette
        open={commandPaletteOpen}
        onClose={() => setCommandPaletteOpen(false)}
        tabs={tabs}
        workspaces={workspaces}
        activeWorkspaceId={activeWorkspaceId}
        bookmarks={bookmarks}
        history={history}
        actions={commandActions}
        onSelectTab={id => {
          const target = tabs.find(t => t.id === id);
          if (target?.workspaceId && target.workspaceId !== activeWorkspaceId) {
            setActiveWorkspaceId(target.workspaceId);
          }
          handleTabClick(id);
        }}
        onSelectWorkspace={handleSelectWorkspace}
        onNavigate={handleNavigate}
      />

      <TabContextMenu
        tab={tabs.find(t => t.id === tabContextMenu?.tabId) || null}
        position={tabContextMenu ? { x: tabContextMenu.x, y: tabContextMenu.y } : null}
        workspaces={workspaces}
        tabGroups={tabGroups}
        canSplitWithActive={Boolean(
          tabContextMenu && activeTabId && tabContextMenu.tabId !== activeTabId
        )}
        onCloseMenu={() => setTabContextMenu(null)}
        onDuplicateTab={handleDuplicateTab}
        onSplitWithTab={handleSplitWithTab}
        onTogglePin={id =>
          setTabs(prev => prev.map(t => (t.id === id ? { ...t, pinned: !t.pinned } : t)))
        }
        onToggleMute={id => handleTabMute(id, { stopPropagation: () => {} } as any)}
        onSleepTab={handleSleepTab}
        onPeekTab={handleOpenPeek}
        onAssignGroup={handleAssignGroup}
        onCreateGroupForTab={handleCreateGroupForTab}
        onToggleGroupCollapse={handleToggleGroupCollapse}
        onCloseGroup={handleCloseGroup}
        onMoveToWorkspace={handleMoveTabToWorkspace}
        onOpenDevTools={handleOpenDevTools}
        onCloseOtherTabs={handleCloseOtherTabs}
        onCloseTab={id => handleTabClose(id, { stopPropagation: () => {} } as any)}
      />

      {workspaceModalOpen && (
        <div
          className="command-palette-backdrop"
          onClick={() => setWorkspaceModalOpen(false)}
        >
          <div
            className="workspace-creator-modal"
            onClick={e => e.stopPropagation()}
          >
            <h3>Новое рабочее пространство</h3>
            <input
              type="text"
              className="input"
              value={newWorkspaceName}
              onChange={e => setNewWorkspaceName(e.target.value)}
              onKeyDown={e => {
                if (e.key === 'Enter') handleCreateWorkspace();
                if (e.key === 'Escape') setWorkspaceModalOpen(false);
              }}
              placeholder="Например: Учёба, Дизайн, Код..."
              autoFocus
            />
            <div className="workspace-color-row">
              {['#a855f7', '#06b6d4', '#ec4899', '#10b981', '#f59e0b', '#3b82f6'].map(c => (
                <button
                  key={c}
                  type="button"
                  className={clsx('workspace-color-swatch', newWorkspaceColor === c && 'active')}
                  style={{ backgroundColor: c }}
                  onClick={() => setNewWorkspaceColor(c)}
                />
              ))}
            </div>
            <div className="workspace-modal-actions">
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => setWorkspaceModalOpen(false)}
              >
                Отмена
              </button>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={handleCreateWorkspace}
                disabled={!newWorkspaceName.trim()}
              >
                Создать
              </button>
            </div>
          </div>
        </div>
      )}

      <div
        data-tab-motion={config.theme.animations && !config.theme.reduced_motion && !adaptiveLowFx ? 'on' : 'off'}
        data-adaptive-low-fx={adaptiveLowFx ? 'on' : 'off'}
        data-focus={focusMode ? 'on' : 'off'}
        data-web-active={isWebTab ? 'true' : 'false'}
        className={clsx(
          'browser-app',
          zenMode && 'zen-mode',
          focusMode && 'focus-mode',
          zenHoverPeek && 'zen-hover-peek',
          (incognito || activeTab?.incognito) && 'incognito-mode',
          isMaximized && 'is-maximized'
        )}
        onMouseMove={e => {
          if (!zenMode) return;
          if (e.clientY <= 14 && !zenHoverPeek) setZenHoverPeek(true);
          else if (e.clientY > 74 && zenHoverPeek) setZenHoverPeek(false);
        }}
      >
        {/* Custom Wallpaper / Background Layer */}
        {config.theme.background_image && (
          <div className="browser-wallpaper" aria-hidden="true" />
        )}

        {/* Compact Drag Title Bar only when tabs are on the left or in Zen Mode */}
        {(tabPosition === 'left' || zenMode) && (
          <div
            className={clsx('title-bar', config.layout.window_controls === 'left' ? 'window-controls-left' : '')}
            data-tauri-drag-region
            onDoubleClick={handleToggleMaximize}
          >
            {config.layout.window_controls === 'left' && windowControlsNode}
            <div className="flex-1" data-tauri-drag-region />
            {config.layout.window_controls === 'right' && windowControlsNode}
          </div>
        )}

        {/* Minimalist Vision Pro Spatial Top Capsule Bar */}
        {(!zenMode || zenHoverPeek) && isVisionMode && (
          <header
            className="vision-top-bar"
            data-tauri-drag-region
            onDoubleClick={handleToggleMaximize}
          >
            {config.layout.window_controls === 'left' && windowControlsNode}

            <div className="avello-brand-pill" title="Браузер Avello">
              <AvelloLogo size={22} />
              <span>Avello</span>
            </div>

            {!focusMode && (
              <AvelloIsland
                downloads={downloads}
                notice={islandNotice}
                focusMode={focusMode}
                focusSecondsLeft={focusSecondsLeft}
                boostActive={boostActive}
                gameDetected={gameDetected}
                power={powerStatus}
                drawerOpen={!isWebTab && islandDrawerOpen}
                onToggleDrawer={() => {
                  const next = !islandDrawerOpen;
                  setIslandDrawerOpen(next);
                  if (isWebTab) {
                    void invoke('sync_overlay_surface', {
                      surface: 'popup',
                      visible: next,
                      x: Math.max(12, Math.round(window.innerWidth * 0.25)),
                      y: 58,
                      width: 340,
                      height: 360,
                      payload: {
                        kind: 'island',
                        focusMode,
                        boostActive,
                        downloads,
                        focusSecondsLeft,
                      },
                    }).catch(() => {});
                  }
                }}
                onToggleFocus={handleToggleFocus}
                onStartPomodoro={mins => setFocusSecondsLeft(mins ? mins * 60 : null)}
                onToggleBoost={handleToggleBoost}
                onOpenTaskManager={() => {
                  setIslandDrawerOpen(false);
                  setTaskManagerOpen(true);
                }}
              />
            )}

            {availableUpdate && (
              <button
                type="button"
                className="vision-update-pill"
                onClick={() => openSettingsSection('general')}
                title={availableUpdate.message}
              >
                <i className="fa-solid fa-cloud-arrow-down" aria-hidden="true" />
                <span>
                  {updatePercent !== null
                    ? `${updatePercent}%`
                    : `v${availableUpdate.latest_version}`}
                </span>
              </button>
            )}

            <div className="vision-nav-pill">
              <button
                type="button"
                className="vision-nav-btn"
                onClick={handleGoBack}
                disabled={!activeTab || activeTab.url.startsWith('about:')}
                title="Назад"
                aria-label="Назад"
              >
                <i className="fa-solid fa-chevron-left" aria-hidden="true" />
              </button>
              <button
                type="button"
                className="vision-nav-btn"
                onClick={handleGoForward}
                disabled={!activeTab || activeTab.url.startsWith('about:')}
                title="Вперёд"
                aria-label="Вперёд"
              >
                <i className="fa-solid fa-chevron-right" aria-hidden="true" />
              </button>
              <button
                type="button"
                className="vision-nav-btn"
                onClick={handleReload}
                disabled={!activeTab || activeTab.url.startsWith('about:')}
                title="Обновить"
                aria-label="Обновить"
              >
                <i className="fa-solid fa-rotate-right" aria-hidden="true" />
              </button>
            </div>

            <div className="vision-top-center">
              <div className="vision-address-shell">
                <AddressBar
                  tab={activeTab}
                  onNavigate={handleNavigate}
                  onAddBookmark={handleToggleBookmark}
                  isBookmarked={isCurrentBookmarked}
                  bookmarks={bookmarks}
                  history={history}
                  onDropdownOpenChange={setAddressDropdownOpen}
                  readerModeActive={Boolean(readerArticle)}
                  onToggleReaderMode={isWebTab ? handleToggleReaderMode : undefined}
                  onReloadTab={handleReload}
                />
              </div>

              <div className="vision-tabs-wrap">
                <div
                  className={clsx(
                    'vision-tabs-strip',
                    workspaceTabs.length >= 6 && 'is-crowded',
                    workspaceTabs.length >= 10 && 'is-dense'
                  )}
                  ref={visionTabsRef}
                  onWheel={e => {
                    const el = e.currentTarget;
                    if (el.scrollWidth > el.clientWidth && Math.abs(e.deltaY) > 0) {
                      e.preventDefault();
                      el.scrollLeft += e.deltaY;
                    }
                  }}
                >
                  {buildTabStripEntries(workspaceTabs, tabGroups, activeTabId).map(entry => {
                    if (entry.kind === 'group-header') {
                      return (
                        <button
                          key={`vgrp-${entry.group.id}`}
                          type="button"
                          className={clsx('tab-group-pill is-vision', entry.group.collapsed && 'is-collapsed')}
                          style={{ '--group-color': entry.group.color } as React.CSSProperties}
                          onClick={() => handleToggleGroupCollapse(entry.group.id)}
                          title={entry.group.collapsed ? 'Развернуть группу' : 'Свернуть группу'}
                        >
                          <span className="tab-group-dot" style={{ backgroundColor: entry.group.color }} />
                          <span className="tab-group-name">{entry.group.title}</span>
                          <span className="tab-group-count">{entry.count}</span>
                        </button>
                      );
                    }
                    const { tab, index, group } = entry;
                    const fav = getPillFavicon(tab.url, tab.favicon);
                    return (
                      <div
                        key={tab.id}
                        data-tab-id={tab.id}
                        data-tab-index={index}
                        className={clsx(
                          'vision-tab-pill',
                          tab.id === activeTabId && 'active',
                          tab.sleeping && 'sleeping',
                          tab.incognito && 'incognito',
                          Boolean(group) && 'has-group',
                          visionDraggedTab === tab.id && 'dragging',
                          visionDropTarget === index && visionDraggedTab !== tab.id && 'drop-target'
                        )}
                        style={group ? ({ '--group-color': group.color } as React.CSSProperties) : undefined}
                        onPointerDown={e => handleVisionTabPointerDown(e, tab.id, index)}
                        onContextMenu={e => {
                          e.preventDefault();
                          e.stopPropagation();
                          setTabContextMenu({ tabId: tab.id, x: e.clientX, y: e.clientY });
                        }}
                        onClick={() => {
                          if (!shouldSuppressVisionClick()) handleTabClick(tab.id);
                        }}
                        aria-label={tab.title || 'Новая вкладка'}
                      >
                        {tab.loading ? (
                          <span className="tab-spinner-ring" aria-hidden="true" />
                        ) : tab.incognito ? (
                          <i className="fa-solid fa-user-secret vision-tab-incognito" aria-hidden="true" />
                        ) : fav ? (
                          <img
                            className="vision-tab-favicon"
                            src={fav}
                            alt=""
                            onError={e => {
                              e.currentTarget.style.display = 'none';
                            }}
                          />
                        ) : (
                          <i className="fa-solid fa-compass vision-tab-compass" aria-hidden="true" />
                        )}
                        <span className="vision-tab-title">{tab.title || 'Новая вкладка'}</span>
                        <button
                          type="button"
                          className={clsx('vision-tab-action', tab.muted && 'is-muted')}
                          onClick={e => {
                            e.stopPropagation();
                            handleTabMute(tab.id, e);
                          }}
                          title={tab.muted ? 'Включить звук' : 'Выключить звук'}
                        >
                          <i
                            className={tab.muted ? 'fa-solid fa-volume-xmark' : 'fa-solid fa-volume-high'}
                            aria-hidden="true"
                          />
                        </button>
                        <button
                          type="button"
                          className="vision-tab-close"
                          onClick={e => {
                            e.stopPropagation();
                            handleTabClose(tab.id, e);
                          }}
                          title="Закрыть вкладку"
                        >
                          <i className="fa-solid fa-xmark" aria-hidden="true" />
                        </button>
                      </div>
                    );
                  })}
                </div>
                <div className="vision-tabs-controls">
                  <button
                    type="button"
                    className="vision-new-tab-btn"
                    onClick={handleNewTab}
                    title="Новая вкладка (Ctrl+T)"
                  >
                    <i className="fa-solid fa-plus" aria-hidden="true" />
                  </button>
                  {tabs.length >= 4 && (
                    <button
                      type="button"
                      className={clsx(
                        'vision-all-tabs-btn',
                        sidebarOpen && sidebarPanel === 'tabs' && 'active'
                      )}
                      onClick={() => openSidebarPanel('tabs')}
                      title={`Все вкладки (${tabs.length})`}
                    >
                      <i className="fa-solid fa-chevron-down" aria-hidden="true" />
                      <span>{tabs.length}</span>
                    </button>
                  )}
                </div>
              </div>
            </div>

            {dockPosition === 'hidden' && (
              <button type="button" className="vision-nav-btn" title="Настройки панели"
                onClick={() => openSettingsSection('layout')}>
                <i className="fa-solid fa-gear" aria-hidden="true" />
              </button>
            )}
            <ExtensionsToolbarMenu
              activeTabId={activeTabId}
              isWebTab={isWebTab}
              refreshSignal={extRefreshSignal}
              variant="vision"
              onOpenChange={setExtensionsPopoverOpen}
              onNavigateUrl={openUrlInNewTab}
              onOpenExtensionsSettings={sub => openSettingsSection('extensions', sub || 'installed')}
            />

            {config.layout.window_controls === 'right' && windowControlsNode}
          </header>
        )}

        {/* Top / Compact Tab Bar with integrated window controls */}
        {(!zenMode || zenHoverPeek) && (tabPosition === 'top' || tabPosition === 'compact') && (
          <TabBar
            tabs={workspaceTabs}
            tabGroups={tabGroups}
            activeTabId={activeTabId}
            onTabClick={handleTabClick}
            onTabClose={handleTabClose}
            onTabPin={handleTabPin}
            onTabMute={handleTabMute}
            onTabReorder={reorderWorkspaceTabs}
            onTabContextMenu={(id, e) => setTabContextMenu({ tabId: id, x: e.clientX, y: e.clientY })}
            onToggleGroupCollapse={handleToggleGroupCollapse}
            onToggleMaximize={handleToggleMaximize}
            onNewTab={handleNewTab}
            incognito={incognito}
            compact={tabPosition === 'compact'}
            windowControls={windowControlsNode}
            workspaces={workspaces}
            activeWorkspaceId={activeWorkspaceId}
            onSelectWorkspace={handleSelectWorkspace}
          />
        )}

        {/* Classic Toolbar */}
        {!isVisionMode && (!zenMode || zenHoverPeek) && (
          <MenuBar
            activeTab={activeTab}
            onNavigate={handleNavigate}
            onGoBack={handleGoBack}
            onGoForward={handleGoForward}
            onReload={handleReload}
            onHome={() => handleNavigate('about:newtab')}
            onSettings={openSettingsSection}
            onIncognito={handleIncognito}
            incognito={incognito}
            onOpenSidebarPanel={openSidebarPanel}
            sidebarOpen={sidebarOpen}
            sidebarPanel={sidebarPanel}
            isBookmarked={isCurrentBookmarked}
            onToggleBookmark={handleToggleBookmark}
            bookmarks={bookmarks}
            history={history}
            onDropdownOpenChange={setAddressDropdownOpen}
            adblockEnabled={adblockStats.enabled}
            adblockCount={adblockStats.blocked_count}
            onToggleAdblock={handleToggleAdblock}
            visionMode={isVisionMode}
            onToggleVisionMode={handleToggleVisionMode}
            splitEnabled={activeSplit}
            onToggleSplitView={() => handleToggleSplitView('horizontal')}
            onOpenCommandPalette={() => setCommandPaletteOpen(true)}
            extensionsRefreshSignal={extRefreshSignal}
            onExtensionsMenuOpenChange={setExtensionsPopoverOpen}
            onOpenExtensionsSubTab={sub => openSettingsSection('extensions', sub || 'installed')}
          />
        )}

        {/* Bookmarks Bar */}
        {!isVisionMode && showBookmarksBar && !zenMode && (
          <BookmarksPanel
            bookmarks={bookmarks}
            onAddBookmark={handleAddBookmark}
            onRemoveBookmark={handleRemoveBookmark}
            onUpdateBookmark={handleUpdateBookmark}
            onQuickAddActive={handleToggleBookmark}
            onNavigate={handleNavigate}
            compact
          />
        )}

        {/* Main Content Area */}
        <div data-dock={isVisionMode && !zenMode ? dockPosition : undefined} className={clsx('main-content', tabPosition === 'left' && 'flex-row-reverse')}>
          {/* Vision Pro Floating Pill Navigation Dock */}
          {!zenMode && isVisionMode && dockPosition !== 'hidden' && (
            <VisionDock
              key={dockPosition}
              items={config.layout.dock_items}
              onItemsChange={items => updateConfig('layout.dock_items', items)}
              onCustomize={() => openSettingsSection('layout')}
              horizontal={dockPosition === 'top' || dockPosition === 'bottom'}
              tabs={tabs}
              isHomeActive={!isWebTab}
              sidebarOpen={sidebarOpen}
              sidebarPanel={sidebarPanel}
              incognito={incognito}
              adblockEnabled={adblockStats.enabled}
              adblockCount={adblockStats.blocked_count}
              glassStyle={config.theme.glass_style || 'frosted'}
              pinnedExpanded={visionDockExpanded}
              onToggleExpand={() => setVisionDockExpanded(prev => !prev)}
              onHoverExpandChange={setVisionDockHovered}
              onQuickMenuOpenChange={setVisionMenuOpen}
              onNewTab={handleNewTab}
              onHome={() => handleNavigate('about:newtab')}
              onOpenSidebarPanel={openSidebarPanel}
              onToggleAdblock={handleToggleAdblock}
              onCycleGlassStyle={handleCycleGlassStyle}
              onOpenThemes={() => openSettingsSection('appearance')}
              onOpenExtensions={() => openSettingsSection('extensions')}
              onOpenSettings={() => openSettingsSection('appearance')}
              onIncognito={handleIncognito}
              onExitVisionMode={handleToggleVisionMode}
              workspaces={workspaces}
              activeWorkspaceId={activeWorkspaceId}
              onSelectWorkspace={handleSelectWorkspace}
              onAddWorkspace={() => setWorkspaceModalOpen(true)}
              splitEnabled={activeSplit}
              onToggleSplitView={() => handleToggleSplitView('horizontal')}
              onOpenCommandPalette={() => setCommandPaletteOpen(true)}
              focusMode={focusMode}
              onToggleFocus={handleToggleFocus}
              boostActive={boostActive}
              onToggleBoost={handleToggleBoost}
              onOpenTaskManager={() => setTaskManagerOpen(true)}
              onTogglePlusOrb={handleTogglePlusOrb}
              isWebTab={isWebTab}
              quickMenuOpenExternal={visionMenuOpen}
            />
          )}

          <div className="page-and-sidebar">
          {/* Sidebar (when in non-overlay reflow mode OR rendered inside NTP overlay) */}
          {sidebarOpen && tabPosition !== 'left' && (!isWebTab || !sidebarOverlayActive) && (
            <div className={clsx('sidebar-host', sidebarOverlayActive && 'is-floating-sidebar')}>
            <Sidebar
              activePanel={sidebarPanel}
              onPanelChange={setSidebarPanel}
              onClose={() => setSidebarOpen(false)}
              onOpenSettings={sec => openSettingsSection(sec || 'appearance')}
              profiles={profiles}
              activeProfile={activeProfile}
              bookmarks={bookmarks}
              onAddBookmark={handleAddBookmark}
              onRemoveBookmark={handleRemoveBookmark}
              onUpdateBookmark={handleUpdateBookmark}
              history={history}
              onClearHistory={handleClearHistory}
              onNavigate={handleNavigate}
              tabs={tabs}
              activeTabId={activeTabId}
              onTabClick={handleTabClick}
              onTabClose={handleTabClose}
              onTabPin={handleTabPin}
              onTabMute={handleTabMute}
              onTabReorder={handleTabReorder}
              onTabContextMenu={(id, e) => setTabContextMenu({ tabId: id, x: e.clientX, y: e.clientY })}
              onNewTab={handleNewTab}
              language={config.advanced.language || 'ru'}
              onRefreshProfiles={refreshProfiles}
            />
            </div>
          )}

          {/* Webview Wrapper + Viewport */}
          <div className="webview-wrapper">
            <PageLoadIndicator
              loading={Boolean(isWebTab && activeTab?.loading)}
              style={config.theme.loading_style || 'progress'}
            />
            {activeSplit && splitLayout && (
              <div className="split-pane-toolbar">
                {splitLayout.paneIds.map((pid, idx) => {
                  const pt = tabs.find(t => t.id === pid);
                  return (
                    <button
                      key={pid}
                      type="button"
                      className={clsx('split-pane-chip', activeTabId === pid && 'active')}
                      onClick={() => handleTabClick(pid)}
                    >
                      <span className="split-pane-index">{idx + 1}</span>
                      <span className="truncate">{pt?.title || 'Вкладка'}</span>
                    </button>
                  );
                })}
                <div className="split-pane-actions">
                  <button
                    type="button"
                    className="split-action-btn"
                    onClick={() =>
                      setSplitLayout(prev =>
                        prev ? { ...prev, paneIds: [prev.paneIds[1], prev.paneIds[0]] } : null
                      )
                    }
                    title="Поменять панели местами"
                  >
                    <i className="fa-solid fa-arrows-left-right" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    className="split-action-btn"
                    onClick={() =>
                      setSplitLayout(prev =>
                        prev
                          ? {
                              ...prev,
                              orientation: prev.orientation === 'horizontal' ? 'vertical' : 'horizontal',
                            }
                          : null
                      )
                    }
                    title="Переключить горизонтально / вертикально"
                  >
                    <i className="fa-solid fa-table-columns" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    className="split-action-btn danger"
                    onClick={() => setSplitLayout(null)}
                    title="Выйти из Split View"
                  >
                    <i className="fa-solid fa-xmark" aria-hidden="true" />
                  </button>
                </div>
              </div>
            )}
            <FindBar
              open={findState.open}
              query={findState.query}
              activeMatch={findState.activeMatch}
              totalMatches={findState.totalMatches}
              onQueryChange={handleFindQueryChange}
              onNext={() => handleFindStep(true)}
              onPrev={() => handleFindStep(false)}
              onClose={handleCloseFindBar}
            />
            <div
              ref={viewportRef}
              className={clsx(
                'webview-viewport',
                !isWebTab && 'is-newtab',
                activeSplit && 'is-split',
                activeSplit && splitLayout?.orientation === 'vertical' && 'is-split-vertical'
              )}
            >
              {readerArticle && (
                <ReaderView
                  article={readerArticle}
                  onClose={() => setReaderArticle(null)}
                />
              )}
              {!readerArticle && activeSplit && splitLayout && (
                <>
                  {splitLayout.paneIds.map((pid, idx) => {
                    const pt = tabs.find(t => t.id === pid);
                    const paneInternal = !pt || pt.url.startsWith('about:') || pt.url.startsWith('browser:');
                    const pct = idx === 0 ? splitLayout.ratio * 100 : (1 - splitLayout.ratio) * 100;
                    const styleObj: React.CSSProperties =
                      splitLayout.orientation === 'horizontal'
                        ? {
                            position: 'absolute',
                            top: 0,
                            bottom: 0,
                            left: idx === 0 ? 0 : `calc(${splitLayout.ratio * 100}% + 4px)`,
                            width: `calc(${pct}% - 4px)`,
                          }
                        : {
                            position: 'absolute',
                            left: 0,
                            right: 0,
                            top: idx === 0 ? 0 : `calc(${splitLayout.ratio * 100}% + 4px)`,
                            height: `calc(${pct}% - 4px)`,
                          };
                    return paneInternal ? (
                      <div
                        key={pid}
                        className="split-pane-newtab"
                        style={styleObj}
                        onMouseDown={() => setActiveTabId(pid)}
                      >
                        <NewTabPage privateTab={pt?.incognito}
                          config={config}
                          bookmarks={bookmarks}
                          onNavigate={url => {
                            setActiveTabId(pid);
                            handleNavigate(url, pid);
                          }}
                          onAddBookmark={handleAddBookmark}
                          onOpenCustomize={() => openSettingsSection('appearance')}
                          onOpenSidebarPanel={openSidebarPanel}
                          onOpenSettings={sec => openSettingsSection(sec || 'appearance')}
                          visionMode={isVisionMode}
                          onToggleVisionMode={handleToggleVisionMode}
                          workspaceId={activeWorkspaceId}
                          workspaceName={workspaces.find(w => w.id === activeWorkspaceId)?.name}
                          workspaceColor={workspaces.find(w => w.id === activeWorkspaceId)?.color}
                          profileId={profileId}
                          adaptiveLowFx={adaptiveLowFx}
                          onPeekUrl={handleOpenPeek}
                        />
                      </div>
                    ) : null;
                  })}
                  <div
                    className={clsx(
                      'split-resizer-handle',
                      splitLayout.orientation === 'vertical' ? 'is-vertical' : 'is-horizontal',
                      splitDragging && 'is-dragging'
                    )}
                    style={
                      splitLayout.orientation === 'horizontal'
                        ? { left: `calc(${splitLayout.ratio * 100}% - 4px)` }
                        : { top: `calc(${splitLayout.ratio * 100}% - 4px)` }
                    }
                    onPointerDown={handleSplitterPointerDown}
                    title="Перетащите для изменения пропорций"
                  />
                  {splitDragging && (
                    <div className="split-resize-badge">
                      {Math.round(splitLayout.ratio * 100)}% / {Math.round((1 - splitLayout.ratio) * 100)}%
                    </div>
                  )}
                </>
              )}
              {!readerArticle && !activeSplit && !isWebTab && (
                <NewTabPage privateTab={incognito}
                  config={config}
                  bookmarks={bookmarks}
                  onNavigate={handleNavigate}
                  onAddBookmark={handleAddBookmark}
                  onOpenCustomize={() => openSettingsSection('appearance')}
                  onOpenSidebarPanel={openSidebarPanel}
                  onOpenSettings={sec => openSettingsSection(sec || 'appearance')}
                  visionMode={isVisionMode}
                  onToggleVisionMode={handleToggleVisionMode}
                  workspaceId={activeWorkspaceId}
                  workspaceName={workspaces.find(w => w.id === activeWorkspaceId)?.name}
                  workspaceColor={workspaces.find(w => w.id === activeWorkspaceId)?.color}
                  profileId={profileId}
                  adaptiveLowFx={adaptiveLowFx}
                  onPeekUrl={handleOpenPeek}
                />
              )}
              {!readerArticle && isWebTab && activeTab?.loading && (
                <div className="native-loading-pill">
                  <span className="tab-spinner-ring" aria-hidden="true" />
                  <span>Загрузка {activeTab.title}...</span>
                </div>
              )}
            </div>

            {/* Status Bar */}
            <StatusBar
              zoom={zoom}
              secure={activeTab?.url.startsWith('https://') || false}
              onZoomChange={setZoom}
              pageTitle={activeTab?.title}
              performanceMode={config.advanced.performance_mode || 'optimal'}
              onOpenPerformance={() => openSettingsSection('performance')}
              onOpenTaskManager={() => setTaskManagerOpen(true)}
            />
          </div>

          </div>

          {/* Left Sidebar (Vertical Tabs) */}
          {tabPosition === 'left' && !zenMode && (
            <Sidebar
              activePanel="tabs"
              onPanelChange={() => {}}
              profiles={profiles}
              activeProfile={activeProfile}
              bookmarks={bookmarks}
              onAddBookmark={handleAddBookmark}
              onRemoveBookmark={handleRemoveBookmark}
              onUpdateBookmark={handleUpdateBookmark}
              onNavigate={handleNavigate}
              tabs={tabs}
              tabGroups={tabGroups}
              activeTabId={activeTabId}
              onTabClick={handleTabClick}
              onTabClose={handleTabClose}
              onTabPin={handleTabPin}
              onTabMute={handleTabMute}
              onTabReorder={handleTabReorder}
              onTabContextMenu={(id, e) => setTabContextMenu({ tabId: id, x: e.clientX, y: e.clientY })}
              onToggleGroupCollapse={handleToggleGroupCollapse}
              onNewTab={handleNewTab}
              verticalTabs
            />
          )}
        </div>
      </div>
    </Fragment>
  );
};

export default App;
