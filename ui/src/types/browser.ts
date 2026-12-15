// Browser TypeScript Types
// Shared types between frontend and backend

// ============================================================================
// Configuration Types
// ============================================================================

export type TabPosition = 'top' | 'left' | 'compact' | 'vision';
export type ThemeMode = 'light' | 'dark' | 'amoled' | 'translucent' | 'system' | 'custom';
export type WindowControlsPosition = 'left' | 'right';
export type StartupBehavior = 'homepage' | 'restore' | 'tabs' | 'blank';
export type ProxyMode = 'system' | 'direct' | 'auto_detect' | 'pac' | 'fixed_servers';
export type WebRtcIpPolicy = 'default' | 'default_public_interface_only' | 'default_public_and_private_interfaces' | 'disable_non_proxied_udp';

export interface LayoutConfig {
  tab_position: TabPosition;
  show_bookmarks_bar: boolean;
  zen_mode: boolean;
  toolbar_items: string[];
  dock_items: string[];
  dock_position: 'left' | 'right' | 'top' | 'bottom' | 'hidden';
  sidebar_width: number;
  tab_bar_height: number;
  window_controls: WindowControlsPosition;
  sidebar_overlay?: boolean;
}

export interface CustomTheme {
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
  glass_style?: 'frosted' | 'clear' | 'blur';
}

export interface ThemeConfig {
  mode: ThemeMode;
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
  density?: 'relaxed' | 'standard' | 'tight';
  bold_focus_rings?: boolean;
  compact_sidebar_icons?: boolean;
  show_grid_lines?: boolean;
}

export interface ProfileConfig {
  active_profile: string;
  isolated_storage: boolean;
  profile_dir: string;
  auto_create: boolean;
}

export interface PrivacyConfig {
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
  autofill_passwords?: boolean;
}

export interface StartupConfig {
  behavior: StartupBehavior;
  homepage: string;
  startup_tabs: string[];
  devtools: boolean;
  maximized: boolean;
  fullscreen: boolean;
  background_mode?: boolean;
  launch_on_login?: boolean;
}

export interface ProxyConfig {
  mode: ProxyMode;
  server: string;
  pac_url: string;
  bypass_list: string[];
}

export interface AdvancedConfig {
  hardware_acceleration: boolean;
  webrtc_enabled: boolean;
  webrtc_ip_policy: WebRtcIpPolicy | string;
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
  hardware_video_decode?: boolean;
  adaptive_animations?: boolean;
  battery_saver_auto?: boolean;
  battery_saver_threshold?: number;
  game_boost_auto?: boolean;
  language?: 'ru' | 'en';
}

export interface AppConfig {
  layout: LayoutConfig;
  theme: ThemeConfig;
  profile: ProfileConfig;
  privacy: PrivacyConfig;
  startup: StartupConfig;
  advanced: AdvancedConfig;
}

// ============================================================================
// Profile Types
// ============================================================================

export interface ContentSettings {
  cookies_allowed: boolean;
  javascript_allowed: boolean;
  images_allowed: boolean;
  popups_allowed: boolean;
  notifications_allowed: boolean;
  location_allowed: boolean;
  camera_allowed: boolean;
  microphone_allowed: boolean;
}

export interface ProfilePrivacySettings {
  block_third_party_cookies: boolean;
  block_trackers: boolean;
  block_fingerprinting: boolean;
  do_not_track: boolean;
  clear_on_exit: boolean;
}

export interface ProfileSettings {
  homepage: string;
  search_engine: string;
  startup_behavior: string;
  content_settings: ContentSettings;
  privacy: ProfilePrivacySettings;
}

export interface Profile {
  id: string;
  name: string;
  path: string;
  is_default: boolean;
  incognito: boolean;
  created_at: number;
  last_used: number;
  settings: ProfileSettings;
  extensions: string[];
}

export interface StorageQuota {
  used_bytes: number;
  quota_bytes: number;
  percentage: number;
}

// ============================================================================
// Window/Tab Types
// ============================================================================

export interface WindowBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface WindowConfig {
  id: string;
  profile_id: string;
  url: string;
  title: string;
  bounds?: WindowBounds;
  incognito: boolean;
  user_agent?: string;
  attributes: Record<string, unknown>;
}

export interface NavigationRequest {
  url: string;
  method: string;
  headers: [string, string][];
  body?: number[];
  referrer?: string;
  user_initiated: boolean;
  target_id?: string;
}

export interface NavigationResponse {
  url: string;
  status: number;
  headers: [string, string][];
  blocked: boolean;
  block_reason?: string;
}

export interface WindowInfo {
  id: string;
  profile_id: string;
  url: string;
  title: string;
  bounds: WindowBounds;
  incognito: boolean;
  loading: boolean;
}

export type WindowEvent =
  | 'title_changed'
  | 'url_changed'
  | 'loading_started'
  | 'loading_finished'
  | 'loading_failed'
  | 'navigation_requested'
  | 'console_message'
  | 'file_download_requested'
  | 'permission_requested'
  | 'favicon_changed'
  | 'theme_color_changed'
  | 'window_close_requested'
  | 'bounds_changed'
  | 'focus_changed'
  | 'zoom_changed'
  | 'fullscreen_changed'
  | 'devtools_opened'
  | 'devtools_closed'
  | 'crashed'
  | 'unresponsive'
  | 'responsive';

// ============================================================================
// Privacy/Telemetry Types
// ============================================================================

export type InspectorPurpose =
  | 'telemetry'
  | 'crash_report'
  | 'update_check'
  | 'extension_update'
  | 'safe_browsing'
  | 'certificate_transparency'
  | 'ocsp'
  | 'doh'
  | 'ntp'
  | 'favicon'
  | 'other';

export type InspectorStatus = 'allowed' | 'blocked' | 'redacted' | 'failed';

export interface InspectorEntry {
  id: string;
  timestamp: number;
  target: string;
  purpose: InspectorPurpose;
  method: string;
  headers: [string, string][];
  body_size: number;
  status: InspectorStatus;
  reason: string;
  stack_trace?: string;
}

export interface ConsentStatus {
  enabled: boolean;
  crash_reports_enabled: boolean;
  consent_timestamp?: number;
  consent_version: number;
}

export interface AuditLog {
  consent_status: ConsentStatus;
  blocked_count: number;
  allowed_count: number;
  entries: InspectorEntry[];
  exported_at: number;
}

// ============================================================================
// Engine Types
// ============================================================================

export interface EngineCapabilities {
  name: string;
  version: string;
  features: EngineFeatures;
}

export interface EngineFeatures {
  extensions: boolean;
  pwa: boolean;
  webrtc: boolean;
  hardware_acceleration: boolean;
  custom_protocols: boolean;
  offscreen: boolean;
  pdf_printing: boolean;
  devtools_protocol: boolean;
}

// ============================================================================
// Bookmark Types
// ============================================================================

export interface Bookmark {
  id: string;
  title: string;
  url: string;
  folder_id?: string;
  favicon?: string;
  created_at: number;
  order: number;
  description?: string;
}

export interface BookmarkFolder {
  id: string;
  title: string;
  parent_id?: string;
  children: (Bookmark | BookmarkFolder)[];
  order: number;
  expanded: boolean;
}

export interface BookmarkNode {
  id: string;
  type: 'bookmark' | 'folder';
  title: string;
  url?: string;
  favicon?: string;
  folder_id?: string;
  created_at: number;
  order: number;
  children?: BookmarkNode[];
  expanded?: boolean;
}

export interface BookmarkItem {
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

// ============================================================================
// History Types
// ============================================================================

export interface HistoryEntry {
  id: string;
  url: string;
  title: string;
  visitedAt: number;
  favicon?: string;
}

// ============================================================================
// Download Types
// ============================================================================

export interface DownloadItem {
  id: string;
  url: string;
  filename: string;
  path: string;
  total_bytes: number;
  received_bytes: number;
  state: 'in_progress' | 'completed' | 'cancelled' | 'interrupted' | 'dangerous';
  start_time: number;
  end_time?: number;
  mime_type?: string;
  favicon?: string;
}

// ============================================================================
// Extension & Userscript Types
// ============================================================================

export interface Extension {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  permissions: string[];
  homepage_url?: string;
  icons: Record<number, string>;
}

export interface Userscript {
  id: string;
  name: string;
  matches: string[];
  enabled: boolean;
  code: string;
  run_at: 'document-start' | 'document-end';
  created_at: number;
}

export interface BrowserExtensionRecord {
  id: string;
  webview2_id?: string | null;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  kind: 'chromium_extension' | 'avello_plugin' | string;
  source: string;
  install_path: string;
  permissions: string[];
  host_permissions: string[];
  manifest_version: number;
  popup_page?: string | null;
  options_page?: string | null;
  icon_data_url?: string | null;
  plugin_js?: string | null;
  plugin_css?: string | null;
  matches: string[];
  installed_at: number;
}

export interface BuiltinPluginCatalogEntry {
  id: string;
  name: string;
  version: string;
  description: string;
  category: string;
  icon_class: string;
  installed: boolean;
  enabled: boolean;
}

export interface DiscoveredBrowserExtension {
  browser_id: string;
  browser_name: string;
  profile_name: string;
  external_id: string;
  name: string;
  version: string;
  description: string;
  path: string;
  icon_data_url?: string | null;
  permissions: string[];
}

export interface DetectedBrowserProfile {
  id: string;
  browser_id: string;
  browser_name: string;
  engine_kind: 'chromium' | 'firefox' | string;
  profile_name: string;
  profile_path: string;
  local_state_path?: string | null;
  has_bookmarks: boolean;
  has_history: boolean;
  has_passwords: boolean;
  has_extensions: boolean;
  estimated_bookmarks: number;
  estimated_history: number;
  estimated_passwords: number;
  estimated_extensions: number;
}

export interface ImportedBookmark {
  title: string;
  url: string;
  created_at: number;
}

export interface ImportedHistoryEntry {
  title: string;
  url: string;
  visited_at: number;
}

export interface BrowserImportResult {
  browser_name: string;
  profile_name: string;
  bookmarks: ImportedBookmark[];
  history: ImportedHistoryEntry[];
  passwords_imported: number;
  passwords_skipped_duplicates: number;
  passwords_app_bound_locked: number;
  extensions_imported: number;
  warnings: string[];
}

export interface SavedPasswordEntry {
  id: string;
  origin_url: string;
  name: string;
  username: string;
  password: string;
  note: string;
  source_browser: string;
  created_at: number;
  updated_at: number;
}

export interface ChromeStoreItem {
  id: string;
  name: string;
  description: string;
  version: string;
  icon_url: string;
  banner_url: string;
  rating: number;
  rating_count: number;
  users_label: string;
  category: string;
  store_url: string;
  author_url: string;
  installed: boolean;
  enabled: boolean;
}

export interface SiteCredentialSummary {
  id: string;
  name: string;
  username: string;
  origin_url: string;
}

// ============================================================================
// UI State, Workspace, Split View & Session Types
// ============================================================================

export interface Tab {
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
  workspaceId?: string;
  groupId?: string;
  index: number;
}

export interface TabGroup {
  id: string;
  title: string;
  color: string;
  workspace_id: string;
  collapsed?: boolean;
}

export interface PowerStatus {
  has_battery: boolean;
  on_battery: boolean;
  battery_percent: number;
  windows_battery_saver: boolean;
}

export interface TaskManagerRow {
  id: string;
  tab_id: string | null;
  title: string;
  detail: string;
  kind: 'core' | 'gpu' | 'utility' | 'extension' | 'browser' | 'tab' | string;
  pid: number;
  memory_mb: number;
  cpu_percent: number;
  status: string;
}

export interface WindowState {
  id: string;
  tabs: Tab[];
  activeTabId: string | null;
  bounds: WindowBounds;
  incognito: boolean;
  fullscreen: boolean;
  maximized: boolean;
}

export interface Workspace {
  id: string;
  name: string;
  icon: string;
  color: string;
  created_at: number;
}

export interface SplitPaneLayout {
  enabled: boolean;
  orientation: 'horizontal' | 'vertical';
  paneIds: [string, string];
  ratio: number;
  focusedPane: 0 | 1;
}

export interface ClosedTabEntry {
  url: string;
  title: string;
  favicon?: string;
  pinned: boolean;
  workspaceId?: string;
  closedAt: number;
}

export interface PersistedTab {
  id: string;
  url: string;
  title: string;
  favicon?: string | null;
  pinned: boolean;
  muted: boolean;
  workspace_id: string;
  group_id?: string | null;
  index: number;
}

export interface PersistedSplit {
  enabled: boolean;
  orientation: 'horizontal' | 'vertical';
  pane_ids: [string, string];
  ratio: number;
}

export interface SessionData {
  version: number;
  active_tab_id?: string | null;
  active_workspace_id: string;
  workspaces: Workspace[];
  tabs: PersistedTab[];
  groups?: TabGroup[];
  split?: PersistedSplit | null;
  saved_at: number;
}

export interface TabViewSpec {
  tab_id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  visible: boolean;
  zoom: number;
}

export interface SiteSecurityInfo {
  url: string;
  hostname: string;
  isHttps: boolean;
  protocol: string;
  adblockEnabled: boolean;
  blockedCount: number;
  whitelisted: boolean;
  httpsOnly: boolean;
  trackersBlocked: boolean;
  fingerprintingBlocked: boolean;
}

export interface ReaderArticle {
  title: string;
  byline?: string;
  siteName?: string;
  contentHtml: string;
  textLength: number;
  url: string;
}

export interface FindState {
  open: boolean;
  query: string;
  activeMatch: number;
  totalMatches: number;
}

// ============================================================================
// Theme CSS Variables (injected by Rust)
// ============================================================================

export interface CSSVariables {
  '--theme-mode': ThemeMode;
  '--accent': string;
  '--accent-rgb': string;
  '--radius': string;
  '--ui-scale': string;
  '--font-family': string;
  '--font-size-base': string;
  '--tab-bar-height': string;
  '--sidebar-width': string;
  '--bg-primary': string;
  '--bg-secondary': string;
  '--bg-tertiary': string;
  '--text-primary': string;
  '--text-secondary': string;
  '--text-muted': string;
  '--border-color': string;
  '--color-success': string;
  '--color-warning': string;
  '--color-error': string;
  '--color-info': string;
  '--space-xs': string;
  '--space-sm': string;
  '--space-md': string;
  '--space-lg': string;
  '--space-xl': string;
  '--transition-fast': string;
  '--transition-normal': string;
  '--transition-slow': string;
}

// ============================================================================
// Utility Types
// ============================================================================

export type DeepPartial<T> = {
  [P in keyof T]?: T[P] extends object ? DeepPartial<T[P]> : T[P];
};

export type Optional<T, K extends keyof T> = Omit<T, K> & Partial<Pick<T, K>>;

export type RequiredFields<T, K extends keyof T> = T & Required<Pick<T, K>>;

export interface Result<T, E = Error> {
  ok: boolean;
  value?: T;
  error?: E;
}

// ============================================================================
// Event Types
// ============================================================================

export interface ConfigChangeEvent {
  key: string;
  value: unknown;
}

export interface WindowEventPayload {
  window_id: string;
  event: WindowEvent;
  data?: unknown;
}

export interface TabEventPayload {
  tab_id: string;
  window_id: string;
  event: 'created' | 'updated' | 'closed' | 'moved' | 'pinned' | 'muted';
  data?: Partial<Tab>;
}

export interface DownloadEventPayload {
  download_id: string;
  event: 'started' | 'progress' | 'completed' | 'cancelled' | 'failed';
  data?: Partial<DownloadItem>;
}

// ============================================================================
// Constants
// ============================================================================

export const DEFAULT_TOOLBAR_ITEMS = [
  'back',
  'forward',
  'reload',
  'home',
  'url',
  'extensions',
  'menu',
] as const;

export const TOOLBAR_ITEM_LABELS: Record<string, string> = {
  back: 'Back',
  forward: 'Forward',
  reload: 'Reload',
  home: 'Home',
  url: 'Address Bar',
  extensions: 'Extensions',
  menu: 'Menu',
  bookmarks: 'Bookmarks',
  downloads: 'Downloads',
  history: 'History',
  new_tab: 'New Tab',
  close_tab: 'Close Tab',
};

export const THEME_MODES: { value: ThemeMode; label: string; description: string }[] = [
  { value: 'system', label: 'System', description: 'Follow system theme' },
  { value: 'light', label: 'Light', description: 'Always use light theme' },
  { value: 'dark', label: 'Dark', description: 'Always use dark theme' },
  { value: 'amoled', label: 'AMOLED', description: 'True black for OLED screens' },
  { value: 'translucent', label: 'Translucent', description: 'Blur/glassmorphism effect' },
  { value: 'custom', label: 'Custom', description: 'Create your own theme' },
];

export const TAB_POSITIONS: { value: TabPosition; label: string; description: string }[] = [
  { value: 'top', label: 'Top', description: 'Traditional horizontal tabs' },
  { value: 'left', label: 'Left', description: 'Vertical sidebar tabs' },
  { value: 'compact', label: 'Compact', description: 'Minimal tab bar' },
];

export const DEFAULT_ACCENT_COLORS = [
  { name: 'Electric Blue', value: '#3b82f6' },
  { name: 'Emerald', value: '#22c55e' },
  { name: 'Amber', value: '#eab308' },
  { name: 'Tangerine', value: '#f97316' },
  { name: 'Crimson', value: '#ef4444' },
  { name: 'Orchid', value: '#d946ef' },
  { name: 'Violet', value: '#a855f7' },
  { name: 'Cyan', value: '#06b6d4' },
  { name: 'Coral', value: '#fb6c57' },
];

export const PRESET_BACKGROUNDS = [
  { id: 'none', name: 'Без фона', value: '' },
  { id: 'gradient-aurora', name: 'Северное сияние', value: 'linear-gradient(135deg, #0f172a 0%, #1e1b4b 45%, #0ea5e9 100%)' },
  { id: 'gradient-cyberpunk', name: 'Киберпанк', value: 'linear-gradient(135deg, #1a0b2e 0%, #6d28d9 50%, #ec4899 100%)' },
  { id: 'gradient-sunset', name: 'Закат', value: 'linear-gradient(135deg, #431407 0%, #ea580c 50%, #facc15 100%)' },
  { id: 'gradient-ocean', name: 'Глубокий океан', value: 'linear-gradient(135deg, #042f2e 0%, #0e7490 55%, #38bdf8 100%)' },
  { id: 'gradient-forest', name: 'Изумрудный лес', value: 'linear-gradient(135deg, #052e16 0%, #15803d 55%, #4ade80 100%)' },
  { id: 'gradient-sakura', name: 'Сакура', value: 'linear-gradient(135deg, #3b0764 0%, #be185d 55%, #fbcfe8 100%)' },
  { id: 'gradient-midnight', name: 'Полночь', value: 'linear-gradient(135deg, #09090b 0%, #1e293b 55%, #334155 100%)' },
  {
    id: 'art-nebula',
    name: 'Космос',
    value: `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 800"><defs><radialGradient id="g1" cx="25%" cy="30%" r="60%"><stop offset="0%" stop-color="#6366f1" stop-opacity="0.9"/><stop offset="100%" stop-color="#090d16" stop-opacity="0"/></radialGradient><radialGradient id="g2" cx="78%" cy="72%" r="55%"><stop offset="0%" stop-color="#ec4899" stop-opacity="0.8"/><stop offset="100%" stop-color="#090d16" stop-opacity="0"/></radialGradient></defs><rect width="1200" height="800" fill="#070a14"/><rect width="1200" height="800" fill="url(#g1)"/><rect width="1200" height="800" fill="url(#g2)"/><circle cx="220" cy="180" r="2" fill="#fff" opacity="0.8"/><circle cx="510" cy="120" r="1.5" fill="#fff" opacity="0.6"/><circle cx="920" cy="240" r="2.2" fill="#fff" opacity="0.75"/><circle cx="760" cy="520" r="1.5" fill="#fff" opacity="0.6"/><circle cx="340" cy="610" r="2" fill="#fff" opacity="0.7"/><circle cx="1040" cy="660" r="1.8" fill="#fff" opacity="0.8"/></svg>')}`,
  },
  {
    id: 'art-mountains',
    name: 'Горы',
    value: `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 800"><defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#0f172a"/><stop offset="55%" stop-color="#312e81"/><stop offset="100%" stop-color="#f97316"/></linearGradient></defs><rect width="1200" height="800" fill="url(#sky)"/><circle cx="880" cy="230" r="72" fill="#fde047" opacity="0.85"/><path d="M0 580 L240 380 L480 540 L760 320 L1020 510 L1200 410 L1200 800 L0 800 Z" fill="#1e1b4b" opacity="0.85"/><path d="M0 640 L310 460 L590 620 L890 430 L1200 600 L1200 800 L0 800 Z" fill="#090d16"/></svg>')}`,
  },
  {
    id: 'art-vision-spatial',
    name: 'Vision Spatial',
    value: `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1440 900"><defs><radialGradient id="s1" cx="22%" cy="24%" r="52%"><stop offset="0%" stop-color="#8b5cf6" stop-opacity="0.72"/><stop offset="55%" stop-color="#3b82f6" stop-opacity="0.22"/><stop offset="100%" stop-color="#07090f" stop-opacity="0"/></radialGradient><radialGradient id="s2" cx="78%" cy="74%" r="54%"><stop offset="0%" stop-color="#ec4899" stop-opacity="0.58"/><stop offset="52%" stop-color="#6366f1" stop-opacity="0.24"/><stop offset="100%" stop-color="#07090f" stop-opacity="0"/></radialGradient><radialGradient id="s3" cx="56%" cy="32%" r="45%"><stop offset="0%" stop-color="#38bdf8" stop-opacity="0.34"/><stop offset="100%" stop-color="#07090f" stop-opacity="0"/></radialGradient></defs><rect width="1440" height="900" fill="#07090f"/><rect width="1440" height="900" fill="url(#s1)"/><rect width="1440" height="900" fill="url(#s2)"/><rect width="1440" height="900" fill="url(#s3)"/></svg>')}`,
  },
];

export interface ReadyThemePreset {
  id: string;
  name: string;
  description: string;
  mode: ThemeMode | 'custom';
  accent_hex: string;
  background_image: string;
  background_opacity: number;
  background_blur: number;
  tab_position?: TabPosition;
  glass_enabled?: boolean;
  glass_style?: 'frosted' | 'clear' | 'blur';
  glass_opacity?: number;
  glass_blur?: number;
  glow_enabled?: boolean;
  glow_intensity?: number;
  custom_theme?: {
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
    background_opacity: number;
    background_blur: number;
  };
}

export const READY_THEMES: ReadyThemePreset[] = [
  {
    id: 'vision-pro-spatial',
    name: 'Vision Pro Spatial',
    description: 'Минимализм visionOS + парящая пилюля и матовое стекло',
    mode: 'custom',
    accent_hex: '#a855f7',
    background_image: PRESET_BACKGROUNDS[10].value,
    background_opacity: 0.68,
    background_blur: 10,
    tab_position: 'vision',
    glass_enabled: true,
    glass_style: 'frosted',
    glass_opacity: 0.62,
    glass_blur: 24,
    glow_enabled: true,
    glow_intensity: 0.78,
    custom_theme: {
      id: 'vision-pro-spatial',
      name: 'Vision Pro Spatial',
      accent_hex: '#a855f7',
      bg_primary: '#090b12',
      bg_secondary: '#121521',
      bg_tertiary: '#1c2033',
      text_primary: '#f8fafc',
      text_secondary: '#e2e8f0',
      text_muted: '#94a3b8',
      border_color: '#313752',
      background_opacity: 0.68,
      background_blur: 10,
    },
  },
  {
    id: 'vision-pro-clear',
    name: 'Vision Pro Clear',
    description: 'Чистое жидкое стекло iOS + блики рефракции',
    mode: 'custom',
    accent_hex: '#38bdf8',
    background_image: PRESET_BACKGROUNDS[10].value,
    background_opacity: 0.75,
    background_blur: 6,
    tab_position: 'vision',
    glass_enabled: true,
    glass_style: 'clear',
    glass_opacity: 0.48,
    glass_blur: 14,
    glow_enabled: true,
    glow_intensity: 0.68,
    custom_theme: {
      id: 'vision-pro-clear',
      name: 'Vision Pro Clear',
      accent_hex: '#38bdf8',
      bg_primary: '#070c16',
      bg_secondary: '#0d172a',
      bg_tertiary: '#152540',
      text_primary: '#f8fafc',
      text_secondary: '#bae6fd',
      text_muted: '#7dd3fc',
      border_color: '#1e3a5f',
      background_opacity: 0.75,
      background_blur: 6,
    },
  },
  {
    id: 'vision-coral-studio',
    name: 'Coral Spatial',
    description: 'Тёплое коралловое свечение на глубоком матовом стекле',
    mode: 'custom',
    accent_hex: '#fb6c57',
    background_image: PRESET_BACKGROUNDS[10].value,
    background_opacity: 0.62,
    background_blur: 10,
    tab_position: 'vision',
    glass_enabled: true,
    glass_style: 'frosted',
    glass_opacity: 0.68,
    glass_blur: 26,
    glow_enabled: true,
    glow_intensity: 0.74,
    custom_theme: {
      id: 'vision-coral-studio',
      name: 'Coral Spatial',
      accent_hex: '#fb6c57',
      bg_primary: '#0c0f16',
      bg_secondary: '#141923',
      bg_tertiary: '#1e2432',
      text_primary: '#f8fafc',
      text_secondary: '#e2e8f0',
      text_muted: '#94a3b8',
      border_color: '#2e3547',
      background_opacity: 0.62,
      background_blur: 10,
    },
  },
  {
    id: 'cyberpunk-neon',
    name: 'Cyberpunk Neon',
    description: 'Неоновый фиолетово-розовый стиль',
    mode: 'custom',
    accent_hex: '#ec4899',
    background_image: PRESET_BACKGROUNDS[2].value,
    background_opacity: 0.35,
    background_blur: 6,
    custom_theme: {
      id: 'cyberpunk-neon',
      name: 'Cyberpunk Neon',
      accent_hex: '#ec4899',
      bg_primary: '#130921',
      bg_secondary: '#1d1033',
      bg_tertiary: '#2d184d',
      text_primary: '#fdf4ff',
      text_secondary: '#e9d5ff',
      text_muted: '#a78bfa',
      border_color: '#4c1d95',
      background_opacity: 0.35,
      background_blur: 6,
    },
  },
  {
    id: 'ocean-glass',
    name: 'Ocean Glass',
    description: 'Глубокий бирюзовый градиент',
    mode: 'custom',
    accent_hex: '#06b6d4',
    background_image: PRESET_BACKGROUNDS[4].value,
    background_opacity: 0.32,
    background_blur: 8,
    custom_theme: {
      id: 'ocean-glass',
      name: 'Ocean Glass',
      accent_hex: '#06b6d4',
      bg_primary: '#061a23',
      bg_secondary: '#0b2936',
      bg_tertiary: '#123a4b',
      text_primary: '#ecfeff',
      text_secondary: '#a5f3fc',
      text_muted: '#67e8f9',
      border_color: '#155e75',
      background_opacity: 0.32,
      background_blur: 8,
    },
  },
  {
    id: 'sunset-warmth',
    name: 'Sunset Warmth',
    description: 'Тёплый янтарный закат',
    mode: 'custom',
    accent_hex: '#f97316',
    background_image: PRESET_BACKGROUNDS[3].value,
    background_opacity: 0.28,
    background_blur: 6,
    custom_theme: {
      id: 'sunset-warmth',
      name: 'Sunset Warmth',
      accent_hex: '#f97316',
      bg_primary: '#1c100b',
      bg_secondary: '#291711',
      bg_tertiary: '#3b2118',
      text_primary: '#fff7ed',
      text_secondary: '#fed7aa',
      text_muted: '#fdba74',
      border_color: '#7c2d12',
      background_opacity: 0.28,
      background_blur: 6,
    },
  },
  {
    id: 'emerald-forest',
    name: 'Emerald Forest',
    description: 'Спокойный изумрудный тон',
    mode: 'custom',
    accent_hex: '#22c55e',
    background_image: PRESET_BACKGROUNDS[5].value,
    background_opacity: 0.28,
    background_blur: 8,
    custom_theme: {
      id: 'emerald-forest',
      name: 'Emerald Forest',
      accent_hex: '#22c55e',
      bg_primary: '#071910',
      bg_secondary: '#0d261a',
      bg_tertiary: '#153827',
      text_primary: '#f0fdf4',
      text_secondary: '#bbf7d0',
      text_muted: '#86efac',
      border_color: '#166534',
      background_opacity: 0.28,
      background_blur: 8,
    },
  },
  {
    id: 'rose-quartz',
    name: 'Rose Quartz',
    description: 'Мягкая сакура и тёмный слива',
    mode: 'custom',
    accent_hex: '#f43f5e',
    background_image: PRESET_BACKGROUNDS[6].value,
    background_opacity: 0.3,
    background_blur: 10,
    custom_theme: {
      id: 'rose-quartz',
      name: 'Rose Quartz',
      accent_hex: '#f43f5e',
      bg_primary: '#1c0b16',
      bg_secondary: '#2b1222',
      bg_tertiary: '#3d1930',
      text_primary: '#fff1f2',
      text_secondary: '#fecdd3',
      text_muted: '#fda4af',
      border_color: '#881337',
      background_opacity: 0.3,
      background_blur: 10,
    },
  },
  {
    id: 'cosmic-nebula',
    name: 'Cosmic Nebula',
    description: 'Космическая туманность со звёздами',
    mode: 'custom',
    accent_hex: '#8b5cf6',
    background_image: PRESET_BACKGROUNDS[8].value,
    background_opacity: 0.5,
    background_blur: 2,
    custom_theme: {
      id: 'cosmic-nebula',
      name: 'Cosmic Nebula',
      accent_hex: '#8b5cf6',
      bg_primary: '#090d16',
      bg_secondary: '#111827',
      bg_tertiary: '#1f2937',
      text_primary: '#f8fafc',
      text_secondary: '#cbd5e1',
      text_muted: '#94a3b8',
      border_color: '#312e81',
      background_opacity: 0.5,
      background_blur: 2,
    },
  },
  {
    id: 'amoled-pitch',
    name: 'AMOLED Pitch',
    description: 'Абсолютно чёрная экономичная тема',
    mode: 'amoled',
    accent_hex: '#3b82f6',
    background_image: '',
    background_opacity: 0.15,
    background_blur: 0,
  },
  {
    id: 'clean-light',
    name: 'Clean Light',
    description: 'Светлая воздушная тема',
    mode: 'light',
    accent_hex: '#2563eb',
    background_image: PRESET_BACKGROUNDS[9].value,
    background_opacity: 0.18,
    background_blur: 4,
  },
];

export const DEFAULT_SEARCH_ENGINES = [
  { id: 'duckduckgo', name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q=', icon: '🦆' },
  { id: 'google', name: 'Google', url: 'https://www.google.com/search?q=', icon: '🔍' },
  { id: 'bing', name: 'Bing', url: 'https://www.bing.com/search?q=', icon: '🔎' },
  { id: 'brave', name: 'Brave Search', url: 'https://search.brave.com/search?q=', icon: '🦁' },
  { id: 'startpage', name: 'Startpage', url: 'https://www.startpage.com/sp/search?query=', icon: '🔒' },
];