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
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import clsx from 'clsx';
import './styles/browser.scss';
import { BookmarksPanel } from './components/BookmarksPanel';
import { TabBar } from './components/TabBar';
import { Sidebar } from './components/Sidebar';
import { StatusBar } from './components/StatusBar';
import { MenuBar } from './components/MenuBar';
import { NewTabPage } from './components/NewTabPage';
import { SettingsModal } from './components/SettingsModal';
import { PageLoadIndicator } from './components/PageLoadIndicator';
import { AddressBar } from './components/AddressBar';
import { VisionDock } from './components/VisionDock';
import { AvelloLogo } from './components/AvelloLogo';
import { useTabDragReorder } from './hooks/useTabDragReorder';
import { READY_THEMES } from './types/browser';

// ============================================================================
// Types
// ============================================================================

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
  sleeping?: boolean;
  lastAccessedAt?: number;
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

interface WindowState {
  id: string;
  tabs: Tab[];
  activeTabId: string | null;
  bounds: WindowBounds;
  incognito: boolean;
  fullscreen: boolean;
  maximized: boolean;
}

interface HistoryEntry {
  id: string;
  url: string;
  title: string;
  visitedAt: number;
}

interface WindowBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface CustomTheme {
  id: string;
  name: string;
  accent_hex: string;
  bg_primary: string;
  bg_secondary: string;
  bg_tertiary: string;
  text_primary: string;
  text_secondary: string;
  text_muted: string;
  border_color: string;
  background_image?: string;
  background_opacity: number;
  background_blur: number;
}

interface ThemeConfig {
  mode: 'light' | 'dark' | 'amoled' | 'translucent' | 'system' | 'custom';
  accent_hex: string;
  border_radius_px: number;
  ui_scale: number;
  font_family: string;
  font_size_base: number;
  custom_css: Record<string, string>;
  animations: boolean;
  reduced_motion: boolean;
  custom_theme?: CustomTheme;
  background_image?: string;
  background_opacity: number;
  background_blur: number;
  glass_enabled?: boolean;
  glass_style?: 'frosted' | 'clear' | 'blur';
  glass_opacity?: number;
  glass_blur?: number;
  glow_enabled?: boolean;
  glow_intensity?: number;
  loading_style?: string;
  page_transition_zoom?: boolean;
}

interface LayoutConfig {
  tab_position: 'top' | 'left' | 'compact' | 'vision';
  show_bookmarks_bar: boolean;
  zen_mode: boolean;
  toolbar_items: string[];
  sidebar_width: number;
  tab_bar_height: number;
  window_controls: 'left' | 'right';
}

interface ProfileConfig {
  active_profile: string;
  isolated_storage: boolean;
  profile_dir: string;
  auto_create: boolean;
}

interface PrivacyConfig {
  telemetry_enabled: boolean;
  crash_reports_enabled: boolean;
  usage_stats_enabled: boolean;
  block_third_party_cookies: boolean;
  block_trackers: boolean;
  block_fingerprinting: boolean;
  https_only: boolean;
  doh_enabled: boolean;
  doh_provider: string;
  clear_on_exit: boolean;
  clear_on_exit_types: string[];
  adblock_enabled?: boolean;
  adblock_whitelist?: string[];
}

interface StartupConfig {
  behavior: 'homepage' | 'restore' | 'tabs' | 'blank';
  homepage: string;
  startup_tabs: string[];
  devtools: boolean;
  maximized: boolean;
  fullscreen: boolean;
}

interface AdvancedConfig {
  hardware_acceleration: boolean;
  webrtc_enabled: boolean;
  webrtc_ip_policy: string;
  javascript_enabled: boolean;
  wasm_enabled: boolean;
  default_zoom: number;
  min_font_size: number;
  custom_user_agent: string;
  proxy: ProxyConfig;
  experimental: Record<string, boolean>;
  search_engine?: string;
  performance_mode?: 'eco' | 'optimal' | 'maximum';
  tab_sleeping_enabled?: boolean;
  tab_sleep_timeout_mins?: number;
  max_active_webviews?: number;
  memory_limit_mb?: number;
  raster_threads?: number;
  smooth_scrolling?: boolean;
  auto_update?: boolean;
}

interface ProxyConfig {
  mode: 'system' | 'direct' | 'auto_detect' | 'pac' | 'fixed_servers';
  server: string;
  pac_url: string;
  bypass_list: string[];
}

interface Config {
  layout: LayoutConfig;
  theme: ThemeConfig;
  profile: ProfileConfig;
  privacy: PrivacyConfig;
  startup: StartupConfig;
  advanced: AdvancedConfig;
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
      applyTheme(cfg);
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

  const updateConfig = useCallback(async (key: string, value: any) => {
    setConfig(prev => {
      if (!prev) return prev;
      const parts = key.split('.');
      const next: any = structuredClone(prev);
      let cursor = next;
      for (let i = 0; i < parts.length - 1; i++) {
        if (cursor[parts[i]] == null) cursor[parts[i]] = {};
        cursor = cursor[parts[i]];
      }
      cursor[parts[parts.length - 1]] = value;
      applyTheme(next);
      return next;
    });
    try {
      await invoke('update_config', { key, value });
    } catch (e) {
      console.error('Failed to update config:', e);
    }
  }, []);

  const resetConfig = useCallback(async () => {
    try {
      await invoke('reset_config');
      await loadConfig();
    } catch (e) {
      console.error('Failed to reset config:', e);
    }
  }, [loadConfig]);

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

function useProfiles() {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfile, setActiveProfile] = useState<Profile | null>(null);

  const loadProfiles = useCallback(async () => {
    try {
      const ps = await invoke<Profile[]>('list_profiles');
      setProfiles(ps);
      const active = ps.find(p => p.id === ps[0]?.id);
      if (active) setActiveProfile(active);
    } catch (e) {
      console.error('Failed to load profiles:', e);
    }
  }, []);

  useEffect(() => {
    loadProfiles();
  }, [loadProfiles]);

  return { profiles, activeProfile };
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

function applyTheme(config: Config) {
  const root = document.documentElement;
  const theme = config.theme;

  root.setAttribute('data-theme', theme.mode);
  root.setAttribute('data-layout', config.layout.tab_position || 'top');
  root.setAttribute('data-performance', config.advanced?.performance_mode || 'optimal');
  root.setAttribute('data-glass', (theme.glass_enabled ?? true) ? 'on' : 'off');
  root.setAttribute('data-glass-style', theme.glass_style || 'frosted');
  root.setAttribute('data-glow', (theme.glow_enabled ?? true) ? 'on' : 'off');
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
  invoke('set_window_bg_color', { r: hostBgRgb[0], g: hostBgRgb[1], b: hostBgRgb[2] }).catch(() => {});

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
  const { config, loading: configLoading, updateConfig, resetConfig } = useConfig();
  const { windowState } = useWindowState();
  const { profiles, activeProfile } = useProfiles();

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
      index: 0,
    },
  ]);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [sidebarPanel, setSidebarPanel] = useState('bookmarks');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState('appearance');
  const [addressDropdownOpen, setAddressDropdownOpen] = useState(false);
  const [zenMode, setZenMode] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [incognito, setIncognito] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [bookmarks, setBookmarks] = useState<BookmarkItem[]>(() => {
    try {
      const saved = localStorage.getItem('browser_bookmarks_v1');
      return saved ? JSON.parse(saved) : DEFAULT_BOOKMARKS;
    } catch {
      return DEFAULT_BOOKMARKS;
    }
  });
  const [history, setHistory] = useState<HistoryEntry[]>(() => {
    try {
      const saved = localStorage.getItem('browser_history_v1');
      return saved ? JSON.parse(saved) : [];
    } catch {
      return [];
    }
  });
  const [showBookmarksBar, setShowBookmarksBar] = useState(true);
  const [visionDockExpanded, setVisionDockExpanded] = useState(false);
  const [visionDockHovered, setVisionDockHovered] = useState(false);
  const [visionMenuOpen, setVisionMenuOpen] = useState(false);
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
    try {
      localStorage.setItem('browser_bookmarks_v1', JSON.stringify(bookmarks));
    } catch {
      // ignore storage errors
    }
  }, [bookmarks]);

  useEffect(() => {
    try {
      localStorage.setItem('browser_history_v1', JSON.stringify(history));
    } catch {
      // ignore storage errors
    }
  }, [history]);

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

  const activeTab = tabs.find(t => t.id === activeTabId) || null;
  const isWebTab = Boolean(
    activeTab && !activeTab.url.startsWith('about:') && !activeTab.url.startsWith('browser:')
  );
  const overlayOpen = settingsOpen || addressDropdownOpen || visionMenuOpen;

  const getViewportRect = useCallback(() => {
    const el = viewportRef.current;
    if (!el) return { x: 0, y: 120, width: 1000, height: 600 };
    const rect = el.getBoundingClientRect();
    return {
      x: Math.round(rect.left),
      y: Math.round(rect.top),
      width: Math.max(0, Math.round(rect.width)),
      height: Math.max(0, Math.round(rect.height)),
    };
  }, []);

  const lastViewportSigRef = useRef<string>('');
  const syncRafRef = useRef<number | null>(null);

  // Sync native child webview position/size/visibility (rAF-coalesced + deduplicated)
  const syncViewport = useCallback(() => {
    if (syncRafRef.current !== null) {
      cancelAnimationFrame(syncRafRef.current);
    }
    syncRafRef.current = requestAnimationFrame(() => {
      syncRafRef.current = null;
      const rect = getViewportRect();
      const visible = isWebTab && !overlayOpen;
      const sig = `${activeTabId || ''}|${rect.x},${rect.y},${rect.width},${rect.height}|${visible}|${zoom}`;
      if (sig === lastViewportSigRef.current) return;
      lastViewportSigRef.current = sig;
      invoke('sync_active_tab_view', {
        activeTabId,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible,
        zoom,
      }).catch(err => console.warn('sync_active_tab_view failed:', err));
    });
  }, [activeTabId, isWebTab, overlayOpen, zoom, getViewportRect]);

  useEffect(() => {
    return () => {
      if (syncRafRef.current !== null) cancelAnimationFrame(syncRafRef.current);
    };
  }, []);

  const activeIncognitoRef = useRef(false);
  activeIncognitoRef.current = Boolean(activeTab?.incognito || incognito);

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
  ]);

  useEffect(() => {
    const el = viewportRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => syncViewport());
    ro.observe(el);

    const handleDomResize = () => {
      syncViewport();
    };
    const handleVisibilityOrFocus = () => {
      if (document.visibilityState === 'visible') {
        lastViewportSigRef.current = '';
        syncViewport();
      }
    };
    window.addEventListener('resize', handleDomResize);
    document.addEventListener('visibilitychange', handleVisibilityOrFocus);

    let unlistenWinResize: UnlistenFn | null = null;
    let unlistenMax: UnlistenFn | null = null;

    getCurrentWindow().isMaximized().then(setIsMaximized).catch(() => {});
    listen('window-resized', () => {
      handleDomResize();
    }).then(fn => {
      unlistenWinResize = fn;
    });
    listen<boolean>('window-maximized-changed', event => {
      setIsMaximized(Boolean(event.payload));
      lastViewportSigRef.current = '';
      handleDomResize();
    }).then(fn => {
      unlistenMax = fn;
    });

    return () => {
      ro.disconnect();
      window.removeEventListener('resize', handleDomResize);
      document.removeEventListener('visibilitychange', handleVisibilityOrFocus);
      if (unlistenWinResize) unlistenWinResize();
      if (unlistenMax) unlistenMax();
    };
  }, [syncViewport]);

  // Automatic background tab sleeping for Optimal / Eco modes
  useEffect(() => {
    const perfMode = config?.advanced.performance_mode || 'optimal';
    const sleepEnabled = config?.advanced.tab_sleeping_enabled ?? true;
    if (perfMode === 'maximum' || !sleepEnabled) return;

    const baseTimeoutMins = config?.advanced.tab_sleep_timeout_mins ?? 15;
    const effectiveTimeoutMs =
      (perfMode === 'eco' ? Math.min(baseTimeoutMins, 5) : baseTimeoutMins) * 60_000;
    const baseMax = config?.advanced.max_active_webviews ?? 8;
    const maxActive = perfMode === 'eco' ? Math.min(baseMax, 4) : baseMax;

    const timer = setInterval(() => {
      const now = Date.now();
      setTabs(prev => {
        const activeWebTabs = prev
          .filter(
            t =>
              t.id !== activeTabId &&
              !t.pinned &&
              !t.sleeping &&
              !t.url.startsWith('about:') &&
              !t.url.startsWith('browser:')
          )
          .sort((a, b) => (a.lastAccessedAt || 0) - (b.lastAccessedAt || 0));

        const toSleep = new Set<string>();
        activeWebTabs.forEach((t, idx) => {
          const idleMs = now - (t.lastAccessedAt || now);
          const overLimit = activeWebTabs.length + 1 - idx > maxActive;
          if (idleMs >= effectiveTimeoutMs || overLimit) {
            toSleep.add(t.id);
          }
        });

        if (toSleep.size === 0) return prev;
        toSleep.forEach(id => {
          invoke('close_tab_webview', { tabId: id }).catch(() => {});
        });
        return prev.map(t => (toSleep.has(t.id) ? { ...t, sleeping: true, loading: false } : t));
      });
    }, 30_000);

    return () => clearInterval(timer);
  }, [
    activeTabId,
    config?.advanced.performance_mode,
    config?.advanced.tab_sleeping_enabled,
    config?.advanced.tab_sleep_timeout_mins,
    config?.advanced.max_active_webviews,
  ]);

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
      if (!loading && url.startsWith('http')) {
        setTabs(curr => {
          const tab = curr.find(t => t.id === tab_id);
          if (tab && !tab.incognito) {
            setHistory(prev => {
              const entry: HistoryEntry = {
                id: crypto.randomUUID(),
                url,
                title: tab.title || url,
                visitedAt: Date.now(),
              };
              const filtered = prev.filter((h, i) => !(i === 0 && h.url === url));
              return [entry, ...filtered].slice(0, 200);
            });
          }
          return curr;
        });
      }
    }).then(fn => {
      unlistenLoad = fn;
    });

    listen<{ tab_id: string; title: string }>('tab-title-changed', event => {
      const { tab_id, title } = event.payload;
      if (!title) return;
      setTabs(prev => {
        const target = prev.find(t => t.id === tab_id);
        if (target && !target.incognito && target.url.startsWith('http')) {
          setHistory(hist => {
            const idx = hist.findIndex(h => h.url === target.url);
            if (idx === -1) return hist;
            const copy = [...hist];
            copy[idx] = { ...copy[idx], title };
            return copy;
          });
        }
        return prev.map(t => (t.id === tab_id ? { ...t, title } : t));
      });
    }).then(fn => {
      unlistenTitle = fn;
    });

    listen<{ url: string }>('tab-open-url', event => {
      const targetUrl = event.payload?.url;
      if (!targetUrl) return;
      const newTabId = crypto.randomUUID();
      let title = targetUrl;
      try {
        title = new URL(targetUrl).hostname;
      } catch {
        // fallback to url
      }
      const inheritIncognito = activeIncognitoRef.current;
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
          incognito: inheritIncognito,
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
  }, [getViewportRect]);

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
      incognito: incognito,
      index: tabs.length,
    };
    setTabs(prev => [...prev, newTab]);
    setActiveTabId(newTab.id);
  }, [windowState, incognito, tabs.length]);

  const handleTabClick = useCallback((id: string) => {
    const now = Date.now();
    const target = tabs.find(t => t.id === id);
    setActiveTabId(id);
    if (target?.sleeping && target.url && !target.url.startsWith('about:')) {
      setTabs(prev =>
        prev.map(t => (t.id === id ? { ...t, sleeping: false, loading: true, lastAccessedAt: now } : t))
      );
      const rect = getViewportRect();
      invoke('navigate_tab', {
        tabId: id,
        url: target.url,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: !settingsOpen && !addressDropdownOpen && !visionMenuOpen,
        zoom,
        incognito: target.incognito,
      }).catch(err => console.error('Failed to wake sleeping tab:', err));
    } else {
      setTabs(prev =>
        prev.map(t => (t.id === id ? { ...t, lastAccessedAt: now } : t))
      );
    }
  }, [tabs, getViewportRect, settingsOpen, addressDropdownOpen, visionMenuOpen, zoom]);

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
      const next = prev.filter(t => t.id !== id);
      if (activeTabId === id) {
        const newActive = next[idx] || next[idx - 1] || next[0] || null;
        setActiveTabId(newActive?.id || null);
      }
      return next;
    });
  }, [activeTabId]);

  const handleTabReorder = useCallback((fromIndex: number, toIndex: number) => {
    setTabs(prev => {
      const next = [...prev];
      const [moved] = next.splice(fromIndex, 1);
      next.splice(toIndex, 0, moved);
      return next.map((t, i) => ({ ...t, index: i }));
    });
  }, []);

  const {
    containerRef: visionTabsRef,
    draggedTabId: visionDraggedTab,
    dropTargetIndex: visionDropTarget,
    shouldSuppressClick: shouldSuppressVisionClick,
    handlePointerDown: handleVisionTabPointerDown,
  } = useTabDragReorder({
    orientation: 'horizontal',
    onReorder: handleTabReorder,
  });

  const handleNavigate = useCallback(async (url: string) => {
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
    let targetTabId = activeTabId;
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

    const rect = getViewportRect();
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
        visible: !isInternal && !settingsOpen && !visionMenuOpen,
        zoom,
        incognito: useIncognito,
      });
    } catch (e) {
      console.error('navigate_tab failed:', e);
    }
  }, [activeTabId, tabs, windowState, incognito, config, getViewportRect, settingsOpen, visionMenuOpen, zoom]);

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
      lastAccessedAt: Date.now(),
      index: tabs.length,
    };
    setIncognito(true);
    setTabs(prev => [...prev, privateTab]);
    setActiveTabId(newTabId);
  }, [windowState, tabs.length]);

  const openSettingsSection = useCallback((section = 'general') => {
    setSettingsSection(section);
    setSettingsOpen(true);
  }, []);

  const openSidebarPanel = useCallback((panel: string) => {
    setSidebarOpen(prev => {
      if (prev && sidebarPanel === panel) return false;
      setSidebarPanel(panel);
      return true;
    });
  }, [sidebarPanel]);

  const handleAddBookmark = useCallback((bookmark: BookmarkItem) => {
    setBookmarks(prev => [...prev, bookmark]);
  }, []);

  const handleRemoveBookmark = useCallback((id: string) => {
    setBookmarks(prev => prev.filter(b => b.id !== id));
  }, []);

  const handleUpdateBookmark = useCallback((id: string, title: string, url: string) => {
    setBookmarks(prev => prev.map(b => (b.id === id ? { ...b, title, url } : b)));
  }, []);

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
  }, [activeTab, bookmarks]);

  const handleClearHistory = useCallback(() => {
    setHistory([]);
  }, []);

  // Keyboard shortcuts
  useEffect(() => {
    const handleKeyDown = async (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();

      if (mod && key === 't') {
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
  ]);

  if (configLoading) {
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
  const getPillFavicon = (url: string, favicon?: string) => {
    if (favicon) return favicon;
    if (url.startsWith('about:') || url.startsWith('browser:')) return undefined;
    try {
      return `https://www.google.com/s2/favicons?domain=${new URL(url).hostname}&sz=32`;
    } catch {
      return undefined;
    }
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
      <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        config={config}
        updateConfig={updateConfig}
        onResetConfig={resetConfig}
        initialSection={settingsSection}
        profiles={profiles}
      />

      <div
        data-web-active={isWebTab ? 'true' : 'false'}
        className={clsx(
          'browser-app',
          zenMode && 'zen-mode',
          (incognito || activeTab?.incognito) && 'incognito-mode',
          isMaximized && 'is-maximized'
        )}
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
        {!zenMode && isVisionMode && (
          <header
            className="vision-top-bar"
            data-tauri-drag-region
            onDoubleClick={handleToggleMaximize}
          >
            {config.layout.window_controls === 'left' && windowControlsNode}

            <div className="avello-brand-pill" title="Avello Browser">
              <AvelloLogo size={22} />
              <span>Avello</span>
            </div>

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
                aria-label="Go back"
              >
                <i className="fa-solid fa-chevron-left" aria-hidden="true" />
              </button>
              <button
                type="button"
                className="vision-nav-btn"
                onClick={handleGoForward}
                disabled={!activeTab || activeTab.url.startsWith('about:')}
                title="Вперёд"
                aria-label="Go forward"
              >
                <i className="fa-solid fa-chevron-right" aria-hidden="true" />
              </button>
              <button
                type="button"
                className="vision-nav-btn"
                onClick={handleReload}
                disabled={!activeTab || activeTab.url.startsWith('about:')}
                title="Обновить"
                aria-label="Reload"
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
                />
              </div>

              <div className="vision-tabs-wrap">
                <div
                  className={clsx(
                    'vision-tabs-strip',
                    tabs.length >= 6 && 'is-crowded',
                    tabs.length >= 10 && 'is-dense'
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
                  {tabs.map((tab, index) => {
                    const fav = getPillFavicon(tab.url, tab.favicon);
                    return (
                      <div
                        key={tab.id}
                        data-tab-index={index}
                        className={clsx(
                          'vision-tab-pill',
                          tab.id === activeTabId && 'active',
                          tab.sleeping && 'sleeping',
                          tab.incognito && 'incognito',
                          visionDraggedTab === tab.id && 'dragging',
                          visionDropTarget === index && visionDraggedTab !== tab.id && 'drop-target'
                        )}
                        onPointerDown={e => handleVisionTabPointerDown(e, tab.id, index)}
                        onClick={() => {
                          if (!shouldSuppressVisionClick()) handleTabClick(tab.id);
                        }}
                        title={tab.incognito ? `${tab.title} (Инкогнито)` : tab.title}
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

            {config.layout.window_controls === 'right' && windowControlsNode}
          </header>
        )}

        {/* Top / Compact Tab Bar with integrated window controls */}
        {!zenMode && (tabPosition === 'top' || tabPosition === 'compact') && (
          <TabBar
            tabs={tabs}
            activeTabId={activeTabId}
            onTabClick={handleTabClick}
            onTabClose={handleTabClose}
            onTabPin={handleTabPin}
            onTabMute={handleTabMute}
            onTabReorder={handleTabReorder}
            onToggleMaximize={handleToggleMaximize}
            onNewTab={handleNewTab}
            incognito={incognito}
            compact={tabPosition === 'compact'}
            windowControls={windowControlsNode}
          />
        )}

        {/* Classic Toolbar */}
        {!isVisionMode && (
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
        <div className={clsx('main-content', tabPosition === 'left' && 'flex-row-reverse')}>
          {/* Vision Pro Floating Pill Navigation Dock */}
          {!zenMode && isVisionMode && (
            <VisionDock
              tabs={tabs}
              isHomeActive={!isWebTab}
              isWebTab={isWebTab}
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
              onOpenSettings={() => openSettingsSection('general')}
              onIncognito={handleIncognito}
              onExitVisionMode={handleToggleVisionMode}
            />
          )}

          {/* Sidebar */}
          {sidebarOpen && tabPosition !== 'left' && (
            <Sidebar
              activePanel={sidebarPanel}
              onPanelChange={setSidebarPanel}
              onClose={() => setSidebarOpen(false)}
              onOpenSettings={() => openSettingsSection('general')}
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
              onNewTab={handleNewTab}
            />
          )}

          {/* Webview Wrapper + Viewport */}
          <div className="webview-wrapper">
            <PageLoadIndicator
              loading={Boolean(isWebTab && activeTab?.loading)}
              style={config.theme.loading_style || 'progress'}
            />
            <div
              ref={viewportRef}
              className={clsx('webview-viewport', !isWebTab && 'is-newtab')}
            >
              {!isWebTab && (
                <NewTabPage
                  config={config}
                  bookmarks={bookmarks}
                  onNavigate={handleNavigate}
                  onAddBookmark={handleAddBookmark}
                  onOpenCustomize={() => openSettingsSection('appearance')}
                  onOpenSidebarPanel={openSidebarPanel}
                  onOpenSettings={() => openSettingsSection('general')}
                  visionMode={isVisionMode}
                  onToggleVisionMode={handleToggleVisionMode}
                />
              )}
              {isWebTab && activeTab?.loading && (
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
            />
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
              activeTabId={activeTabId}
              onTabClick={handleTabClick}
              onTabClose={handleTabClose}
              onTabPin={handleTabPin}
              onTabMute={handleTabMute}
              onTabReorder={handleTabReorder}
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
