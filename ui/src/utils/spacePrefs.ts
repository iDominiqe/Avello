export type WidgetId = 'clock' | 'weather' | 'calendar' | 'music' | 'notes';

export type WallpaperMode =
  | 'theme'
  | 'live-aurora'
  | 'live-cosmos'
  | 'live-grid'
  | 'image'
  | 'video';

export interface SpeedDialLink {
  id: string;
  title: string;
  url: string;
  iconType: 'auto' | 'emoji' | 'fa' | 'image';
  iconValue?: string;
  accentColor?: string;
}

export interface TodoItem {
  id: string;
  text: string;
  done: boolean;
}

export interface SpaceStartPrefs {
  wallpaperMode: WallpaperMode;
  wallpaperValue: string;
  wallpaperBlur: number;
  wallpaperDim: number;
  accentOverride?: string;
  widgetOrder: WidgetId[];
  enabledWidgets: Record<WidgetId, boolean>;
  weatherCity: string;
  notes: string;
  todos: TodoItem[];
  calendarEvents: Record<string, string>;
  speedDial: SpeedDialLink[];
}

export const WIDGET_LABELS: Record<WidgetId, { title: string; icon: string }> = {
  clock: { title: 'Часы и дата', icon: 'fa-regular fa-clock' },
  weather: { title: 'Погода', icon: 'fa-solid fa-cloud-sun' },
  calendar: { title: 'Календарь', icon: 'fa-regular fa-calendar' },
  music: { title: 'Музыка и фокус', icon: 'fa-solid fa-music' },
  notes: { title: 'Заметки и задачи', icon: 'fa-regular fa-note-sticky' },
};

const DEFAULT_ORDER: WidgetId[] = ['clock', 'weather', 'calendar', 'music', 'notes'];

function presetSpeedDial(workspaceId: string): SpeedDialLink[] {
  if (workspaceId === 'work') {
    return [
      { id: 'gh', title: 'GitHub', url: 'https://github.com', iconType: 'fa', iconValue: 'fa-brands fa-github', accentColor: '#06b6d4' },
      { id: 'notion', title: 'Notion', url: 'https://www.notion.so', iconType: 'emoji', iconValue: '📝', accentColor: '#06b6d4' },
      { id: 'docs', title: 'Docs', url: 'https://docs.google.com', iconType: 'fa', iconValue: 'fa-solid fa-file-lines', accentColor: '#3b82f6' },
      { id: 'gpt', title: 'ChatGPT', url: 'https://chatgpt.com', iconType: 'fa', iconValue: 'fa-solid fa-sparkles', accentColor: '#10b981' },
    ];
  }
  if (workspaceId === 'gaming') {
    return [
      { id: 'steam', title: 'Steam', url: 'https://store.steampowered.com', iconType: 'fa', iconValue: 'fa-brands fa-steam', accentColor: '#10b981' },
      { id: 'twitch', title: 'Twitch', url: 'https://www.twitch.tv', iconType: 'fa', iconValue: 'fa-brands fa-twitch', accentColor: '#a855f7' },
      { id: 'ytg', title: 'YouTube', url: 'https://www.youtube.com', iconType: 'fa', iconValue: 'fa-brands fa-youtube', accentColor: '#ef4444' },
      { id: 'discord', title: 'Discord', url: 'https://discord.com/app', iconType: 'fa', iconValue: 'fa-brands fa-discord', accentColor: '#6366f1' },
    ];
  }
  if (workspaceId === 'media') {
    return [
      { id: 'ytm', title: 'YouTube', url: 'https://www.youtube.com', iconType: 'fa', iconValue: 'fa-brands fa-youtube', accentColor: '#ec4899' },
      { id: 'spotify', title: 'Spotify', url: 'https://open.spotify.com', iconType: 'fa', iconValue: 'fa-brands fa-spotify', accentColor: '#10b981' },
      { id: 'kp', title: 'Кинопоиск', url: 'https://www.kinopoisk.ru', iconType: 'fa', iconValue: 'fa-solid fa-film', accentColor: '#f97316' },
      { id: 'reddit', title: 'Reddit', url: 'https://www.reddit.com', iconType: 'fa', iconValue: 'fa-brands fa-reddit', accentColor: '#f97316' },
    ];
  }
  return [
    { id: 'google', title: 'Google', url: 'https://www.google.com', iconType: 'auto' },
    { id: 'youtube', title: 'YouTube', url: 'https://www.youtube.com', iconType: 'auto' },
    { id: 'github', title: 'GitHub', url: 'https://github.com', iconType: 'auto' },
    { id: 'wiki', title: 'Wikipedia', url: 'https://ru.wikipedia.org', iconType: 'auto' },
  ];
}

export function defaultSpacePrefs(workspaceId: string): SpaceStartPrefs {
  const modeBySpace: Record<string, WallpaperMode> = {
    personal: 'live-aurora',
    work: 'live-grid',
    gaming: 'live-cosmos',
    media: 'live-aurora',
  };
  return {
    wallpaperMode: modeBySpace[workspaceId] || 'live-aurora',
    wallpaperValue: '',
    wallpaperBlur: 6,
    wallpaperDim: 24,
    widgetOrder: [...DEFAULT_ORDER],
    enabledWidgets: {
      clock: true,
      weather: true,
      calendar: workspaceId !== 'gaming',
      music: true,
      notes: true,
    },
    weatherCity: 'Москва',
    notes: workspaceId === 'work' ? 'План на сегодня:\n• Проверить PR и релиз Avello' : '',
    todos:
      workspaceId === 'work'
        ? [
            { id: 't1', text: 'Разобрать почту', done: false },
            { id: 't2', text: 'Подготовить сборку', done: false },
          ]
        : [{ id: 't1', text: 'Настроить виджеты под себя', done: false }],
    calendarEvents: {},
    speedDial: presetSpeedDial(workspaceId),
  };
}

export function spaceStorageKey(workspaceId: string, profileId = 'default'): string {
  return `avello_space_prefs_v2:${profileId}:${workspaceId || 'personal'}`;
}

export function loadSpacePrefs(workspaceId: string, profileId = 'default'): SpaceStartPrefs {
  const key = spaceStorageKey(workspaceId, profileId);
  const defaults = defaultSpacePrefs(workspaceId);
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<SpaceStartPrefs>;
    const mergedOrder = Array.isArray(parsed.widgetOrder)
      ? [
          ...parsed.widgetOrder.filter((id): id is WidgetId => DEFAULT_ORDER.includes(id as WidgetId)),
          ...DEFAULT_ORDER.filter(id => !parsed.widgetOrder?.includes(id)),
        ]
      : defaults.widgetOrder;
    return {
      ...defaults,
      ...parsed,
      widgetOrder: mergedOrder,
      enabledWidgets: {
        ...defaults.enabledWidgets,
        ...(parsed.enabledWidgets || {}),
      },
      todos: Array.isArray(parsed.todos) ? parsed.todos : defaults.todos,
      speedDial: Array.isArray(parsed.speedDial) ? parsed.speedDial : defaults.speedDial,
      calendarEvents: parsed.calendarEvents || {},
    };
  } catch {
    return defaults;
  }
}

export function saveSpacePrefs(
  workspaceId: string,
  prefs: SpaceStartPrefs,
  profileId = 'default'
): void {
  try {
    localStorage.setItem(spaceStorageKey(workspaceId, profileId), JSON.stringify(prefs));
  } catch {
    // Ignore storage quota errors
  }
}

export function reorderWidgets(order: WidgetId[], fromId: WidgetId, toId: WidgetId): WidgetId[] {
  const fromIdx = order.indexOf(fromId);
  const toIdx = order.indexOf(toId);
  if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return order;
  const copy = [...order];
  const [item] = copy.splice(fromIdx, 1);
  copy.splice(toIdx, 0, item);
  return copy;
}
