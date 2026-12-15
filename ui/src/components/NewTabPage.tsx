// ============================================================================
// Customizable Avello VisionOS Start Page (Per-Space Dashboard, Live Wallpapers,
// Video Backgrounds, Draggable Widgets, Weather, Calendar, Music & Notes)
// ============================================================================

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Search,
  Plus,
  Bookmark,
  Shield,
  Sliders,
  Trash2,
  X,
  Eye,
  CloudSun,
  Calendar as CalendarIcon,
  Music,
  CheckSquare,
  GripVertical,
  Play,
  Pause,
  SkipForward,
  Volume2,
  Sparkles,
  Image as ImageIcon,
  Video,
  Check,
} from 'lucide-react';
import clsx from 'clsx';
import { AppConfig as Config, BookmarkItem } from '../types/browser';
import { pickDisplayFavicon } from '../utils/favicon';
import { AudioState, BUILTIN_TRACKS, ambientAudio } from '../utils/ambientAudio';
import {
  SpaceStartPrefs,
  SpeedDialLink,
  WallpaperMode,
  WIDGET_LABELS,
  WidgetId,
  defaultSpacePrefs,
  loadSpacePrefs,
  reorderWidgets,
  saveSpacePrefs,
} from '../utils/spacePrefs';

interface NewTabPageProps {
  config: Config | null;
  bookmarks: BookmarkItem[];
  onNavigate: (url: string) => void;
  onAddBookmark: (bookmark: BookmarkItem) => void;
  onOpenCustomize?: () => void;
  onOpenSidebarPanel?: (panel: string) => void;
  onOpenSettings?: (section?: string) => void;
  visionMode?: boolean;
  onToggleVisionMode?: () => void;
  privateTab?: boolean;
  workspaceId?: string;
  workspaceName?: string;
  workspaceColor?: string;
  profileId?: string;
  adaptiveLowFx?: boolean;
  onPeekUrl?: (url: string) => void;
}

interface WeatherData {
  city: string;
  country: string;
  temp_c: number;
  feels_like_c: number;
  wind_kmh: number;
  weather_code: number;
  condition: string;
}

const SEARCH_ENGINES: Record<string, string> = {
  google: 'Google',
  duckduckgo: 'DuckDuckGo',
  yandex: 'Яндекс',
  bing: 'Bing',
  startpage: 'Startpage',
};

const QUICK_ICONS = [
  'fa-solid fa-globe',
  'fa-brands fa-github',
  'fa-brands fa-youtube',
  'fa-brands fa-telegram',
  'fa-brands fa-steam',
  'fa-brands fa-discord',
  'fa-solid fa-gamepad',
  'fa-solid fa-code',
  'fa-solid fa-book',
  'fa-solid fa-music',
  'fa-solid fa-film',
  'fa-solid fa-cart-shopping',
];

const WEEKDAYS_RU = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'];

const LiveCanvasWallpaper: React.FC<{
  mode: WallpaperMode;
  accent: string;
  paused: boolean;
}> = ({ mode, accent, paused }) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    if (mode !== 'live-aurora' && mode !== 'live-cosmos' && mode !== 'live-grid') return;

    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    let rafId = 0;
    let tick = 0;

    const resize = () => {
      const parent = canvas.parentElement;
      if (!parent) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      canvas.width = Math.max(320, Math.floor(parent.clientWidth * dpr * 0.5));
      canvas.height = Math.max(200, Math.floor(parent.clientHeight * dpr * 0.5));
    };
    resize();

    const stars = Array.from({ length: 75 }, () => ({
      x: Math.random(),
      y: Math.random(),
      r: 0.6 + Math.random() * 1.6,
      s: 0.4 + Math.random() * 1.2,
      p: Math.random() * Math.PI * 2,
    }));

    const drawFrame = () => {
      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      if (mode === 'live-aurora') {
        const bg = ctx.createLinearGradient(0, 0, w, h);
        bg.addColorStop(0, '#070913');
        bg.addColorStop(1, '#11162b');
        ctx.fillStyle = bg;
        ctx.fillRect(0, 0, w, h);

        const orbs = [
          { cx: 0.25 + Math.sin(tick * 0.008) * 0.14, cy: 0.28 + Math.cos(tick * 0.01) * 0.1, color: accent, rad: 0.48 },
          { cx: 0.72 + Math.cos(tick * 0.009) * 0.12, cy: 0.35 + Math.sin(tick * 0.007) * 0.14, color: '#06b6d4', rad: 0.44 },
          { cx: 0.5 + Math.sin(tick * 0.006) * 0.16, cy: 0.78, color: '#ec4899', rad: 0.42 },
        ];
        for (const orb of orbs) {
          const gr = ctx.createRadialGradient(
            orb.cx * w,
            orb.cy * h,
            0,
            orb.cx * w,
            orb.cy * h,
            Math.max(w, h) * orb.rad
          );
          gr.addColorStop(0, `${orb.color}55`);
          gr.addColorStop(1, 'transparent');
          ctx.fillStyle = gr;
          ctx.fillRect(0, 0, w, h);
        }
      } else if (mode === 'live-cosmos') {
        const bg = ctx.createRadialGradient(w * 0.5, h * 0.3, 0, w * 0.5, h * 0.5, Math.max(w, h) * 0.75);
        bg.addColorStop(0, '#13172e');
        bg.addColorStop(1, '#04060d');
        ctx.fillStyle = bg;
        ctx.fillRect(0, 0, w, h);

        for (const st of stars) {
          const alpha = 0.25 + 0.75 * (0.5 + 0.5 * Math.sin(tick * 0.03 * st.s + st.p));
          ctx.fillStyle = `rgba(255,255,255,${alpha.toFixed(2)})`;
          ctx.beginPath();
          ctx.arc(st.x * w, ((st.y + tick * 0.00018 * st.s) % 1) * h, st.r, 0, Math.PI * 2);
          ctx.fill();
        }
      } else {
        ctx.fillStyle = '#070b14';
        ctx.fillRect(0, 0, w, h);
        ctx.strokeStyle = `${accent}2e`;
        ctx.lineWidth = 1;
        const step = 34;
        const offset = (tick * 0.4) % step;
        for (let x = 0; x < w; x += step) {
          ctx.beginPath();
          ctx.moveTo(x, 0);
          ctx.lineTo(x, h);
          ctx.stroke();
        }
        for (let y = offset; y < h; y += step) {
          ctx.beginPath();
          ctx.moveTo(0, y);
          ctx.lineTo(w, y);
          ctx.stroke();
        }
      }

      if (!paused) {
        tick += 1;
        rafId = requestAnimationFrame(drawFrame);
      }
    };

    drawFrame();
    const ro = new ResizeObserver(resize);
    if (canvas.parentElement) ro.observe(canvas.parentElement);

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [mode, accent, paused]);

  return <canvas ref={canvasRef} className="new-tab-live-canvas" aria-hidden="true" />;
};

export const NewTabPage: React.FC<NewTabPageProps> = ({
  config,
  bookmarks,
  onNavigate,
  onAddBookmark: _onAddBookmark,
  onOpenCustomize,
  onOpenSidebarPanel: _onOpenSidebarPanel,
  onOpenSettings,
  privateTab = false,
  workspaceId = 'personal',
  workspaceName = 'Основное',
  workspaceColor,
  profileId = 'default',
  adaptiveLowFx = false,
  onPeekUrl,
}) => {
  const [searchQuery, setSearchQuery] = useState('');
  const [now, setNow] = useState(() => new Date());
  const [prefs, setPrefs] = useState<SpaceStartPrefs>(() =>
    loadSpacePrefs(workspaceId, profileId)
  );
  const [customizeOpen, setCustomizeOpen] = useState(false);

  // Speed dial modal
  const [showAddModal, setShowAddModal] = useState(false);
  const [editingDialId, setEditingDialId] = useState<string | null>(null);
  const [dialTitle, setDialTitle] = useState('');
  const [dialUrl, setDialUrl] = useState('');
  const [dialIconType, setDialIconType] = useState<SpeedDialLink['iconType']>('auto');
  const [dialIconValue, setDialIconValue] = useState('');

  // Weather widget
  const [weather, setWeather] = useState<WeatherData | null>(null);
  const [weatherErr, setWeatherErr] = useState('');
  const [editingCity, setEditingCity] = useState(false);
  const [cityInput, setCityInput] = useState(prefs.weatherCity);

  // Todo / Notes / Calendar
  const [newTodoText, setNewTodoText] = useState('');
  const [selectedDay, setSelectedDay] = useState<string | null>(null);
  const [dayNoteInput, setDayNoteInput] = useState('');

  // Music widget
  const [audio, setAudio] = useState<AudioState>(() => ambientAudio.getState());
  const [streamUrl, setStreamUrl] = useState('');

  // Widget drag reorder (pointer-based so WebView2 never grabs OS drag)
  const [dragWidget, setDragWidget] = useState<WidgetId | null>(null);
  const [dropWidget, setDropWidget] = useState<WidgetId | null>(null);

  useEffect(() => ambientAudio.subscribe(setAudio), []);

  useEffect(() => {
    const loaded = loadSpacePrefs(workspaceId, profileId);
    setPrefs(loaded);
    setCityInput(loaded.weatherCity);
  }, [workspaceId, profileId]);

  const updatePrefs = (updater: (prev: SpaceStartPrefs) => SpaceStartPrefs) => {
    setPrefs(prev => {
      const next = updater(prev);
      saveSpacePrefs(workspaceId, next, profileId);
      return next;
    });
  };

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 10000);
    return () => window.clearInterval(timer);
  }, []);

  // Load weather (cached in sessionStorage per city for 15 minutes)
  useEffect(() => {
    if (!prefs.enabledWidgets.weather || privateTab) return;
    const city = (prefs.weatherCity || 'Москва').trim();
    const cacheKey = `avello_weather_cache:${city.toLowerCase()}`;
    try {
      const cachedRaw = sessionStorage.getItem(cacheKey);
      if (cachedRaw) {
        const cached = JSON.parse(cachedRaw) as { at: number; data: WeatherData };
        if (Date.now() - cached.at < 15 * 60 * 1000) {
          setWeather(cached.data);
          setWeatherErr('');
          return;
        }
      }
    } catch {
      // Ignore storage error
    }

    let cancelled = false;
    invoke<WeatherData>('fetch_weather', { city })
      .then(data => {
        if (cancelled) return;
        setWeather(data);
        setWeatherErr('');
        try {
          sessionStorage.setItem(cacheKey, JSON.stringify({ at: Date.now(), data }));
        } catch {
          // Ignore cache write errors
        }
      })
      .catch(err => {
        if (!cancelled) setWeatherErr(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [prefs.weatherCity, prefs.enabledWidgets.weather, privateTab]);

  const activeAccent = prefs.accentOverride || workspaceColor || config?.theme.accent_hex || '#a855f7';
  const lowFx =
    adaptiveLowFx ||
    config?.advanced.performance_mode === 'eco' ||
    !config?.theme.animations ||
    config?.theme.reduced_motion;

  const formattedTime = now.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' });
  const formattedDate = now.toLocaleDateString('ru-RU', {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
  });
  const greeting =
    now.getHours() < 6
      ? 'Доброй ночи'
      : now.getHours() < 12
      ? 'Доброе утро'
      : now.getHours() < 18
      ? 'Добрый день'
      : 'Добрый вечер';

  const engineName = SEARCH_ENGINES[config?.advanced.search_engine || 'google'] || 'Google';

  const handleSearch = (e: React.FormEvent) => {
    e.preventDefault();
    if (!searchQuery.trim()) return;
    onNavigate(searchQuery.trim());
    setSearchQuery('');
  };

  const handleSaveDial = () => {
    if (!dialTitle.trim() || !dialUrl.trim()) return;
    let url = dialUrl.trim();
    if (!url.startsWith('http://') && !url.startsWith('https://')) {
      url = 'https://' + url;
    }
    const item: SpeedDialLink = {
      id: editingDialId || `sd-${Date.now()}`,
      title: dialTitle.trim(),
      url,
      iconType: dialIconType,
      iconValue: dialIconValue.trim() || undefined,
      accentColor: activeAccent,
    };
    updatePrefs(prev => ({
      ...prev,
      speedDial: editingDialId
        ? prev.speedDial.map(s => (s.id === editingDialId ? item : s))
        : [...prev.speedDial, item],
    }));
    setEditingDialId(null);
    setDialTitle('');
    setDialUrl('');
    setDialIconType('auto');
    setDialIconValue('');
    setShowAddModal(false);
  };

  const handlePickFileForWallpaper = (e: React.ChangeEvent<HTMLInputElement>, asVideo: boolean) => {
    const file = e.target.files?.[0];
    if (!file) return;
    if (asVideo) {
      const objUrl = URL.createObjectURL(file);
      updatePrefs(prev => ({
        ...prev,
        wallpaperMode: 'video',
        wallpaperValue: objUrl,
      }));
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        updatePrefs(prev => ({
          ...prev,
          wallpaperMode: 'image',
          wallpaperValue: reader.result as string,
        }));
      }
    };
    reader.readAsDataURL(file);
  };

  const handlePickDialIcon = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        setDialIconType('image');
        setDialIconValue(reader.result);
      }
    };
    reader.readAsDataURL(file);
  };

  const calendarGrid = useMemo(() => {
    const year = now.getFullYear();
    const month = now.getMonth();
    const first = new Date(year, month, 1);
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const startOffset = (first.getDay() + 6) % 7; // Monday = 0
    const cells: Array<{ day: number | null; key: string; today: boolean }> = [];
    for (let i = 0; i < startOffset; i++) {
      cells.push({ day: null, key: `pad-${i}`, today: false });
    }
    for (let d = 1; d <= daysInMonth; d++) {
      const key = `${year}-${String(month + 1).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
      cells.push({ day: d, key, today: d === now.getDate() });
    }
    return {
      monthLabel: now.toLocaleDateString('ru-RU', { month: 'long', year: 'numeric' }),
      cells,
    };
  }, [now]);

  const themeBg = config?.theme.background_image || config?.theme.custom_theme?.background_image;
  const visibleWidgets = prefs.widgetOrder.filter(w => prefs.enabledWidgets[w]);

  const startWidgetDrag = (e: React.PointerEvent, id: WidgetId) => {
    if (!e.isPrimary || e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button, input, textarea, select, a')) return;
    const node = e.currentTarget as HTMLElement;
    const pointer = e.pointerId;
    const sx = e.clientX;
    const sy = e.clientY;
    let moved = false;
    let hoverTarget: WidgetId | null = null;

    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return;
      if (!moved && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 10) return;
      if (!moved) {
        moved = true;
        setDragWidget(id);
      }
      const under = document
        .elementFromPoint(ev.clientX, ev.clientY)
        ?.closest<HTMLElement>('[data-widget-id]');
      const next = (under?.dataset.widgetId as WidgetId | undefined) || null;
      hoverTarget = next;
      setDropWidget(next);
    };

    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      if (moved && hoverTarget && hoverTarget !== id) {
        updatePrefs(prev => ({
          ...prev,
          widgetOrder: reorderWidgets(prev.widgetOrder, id, hoverTarget!),
        }));
      }
      setDragWidget(null);
      setDropWidget(null);
    };

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
    void node;
  };

  const renderDialIcon = (item: SpeedDialLink) => {
    if (item.iconType === 'image' && item.iconValue) {
      return <img src={item.iconValue} alt="" className="w-7 h-7 rounded-md object-cover" />;
    }
    if (item.iconType === 'emoji' && item.iconValue) {
      return <span className="text-xl">{item.iconValue}</span>;
    }
    if (item.iconType === 'fa' && item.iconValue) {
      return <i className={item.iconValue} style={{ color: item.accentColor || activeAccent }} aria-hidden="true" />;
    }
    const autoIcon = pickDisplayFavicon(item.url, undefined, undefined, 64);
    if (autoIcon) {
      return <img src={autoIcon} alt="" className="w-7 h-7 rounded-md" />;
    }
    return <span>{item.title.charAt(0).toUpperCase()}</span>;
  };

  const renderWidget = (id: WidgetId) => {
    if (id === 'clock') {
      return (
        <div
          key="clock"
          data-widget-id="clock"
          className={clsx(
            'ntp-widget-card widget-clock',
            dragWidget === 'clock' && 'is-dragging',
            dropWidget === 'clock' && 'is-drop-target'
          )}
          onPointerDown={e => startWidgetDrag(e, 'clock')}
        >
          <div className="ntp-widget-drag-handle" title="Перетащите виджет">
            <GripVertical className="w-3.5 h-3.5" />
          </div>
          <div className="ntp-clock-time">{formattedTime}</div>
          <div className="ntp-clock-date">{formattedDate}</div>
          <div className="ntp-clock-greet">
            {greeting} · <span style={{ color: activeAccent }}>{workspaceName}</span>
          </div>
        </div>
      );
    }

    if (id === 'weather') {
      return (
        <div
          key="weather"
          data-widget-id="weather"
          className={clsx(
            'ntp-widget-card widget-weather',
            dragWidget === 'weather' && 'is-dragging',
            dropWidget === 'weather' && 'is-drop-target'
          )}
          onPointerDown={e => startWidgetDrag(e, 'weather')}
        >
          <div className="ntp-widget-head">
            <span className="ntp-widget-title">
              <CloudSun className="w-4 h-4 text-accent" />
              <span>Погода</span>
            </span>
            <button
              type="button"
              className="ntp-widget-mini-btn"
              onClick={() => setEditingCity(v => !v)}
              title="Изменить город"
            >
              {prefs.weatherCity || 'Москва'}
            </button>
          </div>
          {editingCity ? (
            <form
              className="ntp-city-form"
              onSubmit={e => {
                e.preventDefault();
                updatePrefs(prev => ({
                  ...prev,
                  weatherCity: cityInput.trim() || 'Москва',
                }));
                setEditingCity(false);
              }}
            >
              <input
                type="text"
                className="input"
                value={cityInput}
                onChange={e => setCityInput(e.target.value)}
                placeholder="Город..."
              />
              <button type="submit" className="vision-pill-btn sm primary">
                <Check className="w-3.5 h-3.5" />
              </button>
            </form>
          ) : weather ? (
            <div className="ntp-weather-body">
              <div className="ntp-weather-temp">{weather.temp_c}°C</div>
              <div className="ntp-weather-meta">
                <strong>{weather.condition}</strong>
                <span>Ощущается {weather.feels_like_c}° · Ветер {weather.wind_kmh} км/ч</span>
                <small>{weather.city}{weather.country ? `, ${weather.country}` : ''}</small>
              </div>
            </div>
          ) : (
            <div className="ntp-widget-muted">
              {weatherErr || (privateTab ? 'Отключено в инкогнито' : 'Загрузка прогноза...')}
            </div>
          )}
        </div>
      );
    }

    if (id === 'calendar') {
      return (
        <div
          key="calendar"
          data-widget-id="calendar"
          className={clsx(
            'ntp-widget-card widget-calendar',
            dragWidget === 'calendar' && 'is-dragging',
            dropWidget === 'calendar' && 'is-drop-target'
          )}
          onPointerDown={e => startWidgetDrag(e, 'calendar')}
        >
          <div className="ntp-widget-head">
            <span className="ntp-widget-title">
              <CalendarIcon className="w-4 h-4 text-accent" />
              <span className="capitalize">{calendarGrid.monthLabel}</span>
            </span>
          </div>
          <div className="ntp-cal-grid">
            {WEEKDAYS_RU.map(d => (
              <span key={d} className="ntp-cal-weekday">{d}</span>
            ))}
            {calendarGrid.cells.map(c => {
              const hasEvent = c.day !== null && Boolean(prefs.calendarEvents[c.key]);
              return (
                <button
                  key={c.key}
                  type="button"
                  disabled={c.day === null}
                  className={clsx(
                    'ntp-cal-day',
                    c.today && 'is-today',
                    hasEvent && 'has-event',
                    selectedDay === c.key && 'is-selected'
                  )}
                  onClick={() => {
                    if (!c.day) return;
                    setSelectedDay(c.key);
                    setDayNoteInput(prefs.calendarEvents[c.key] || '');
                  }}
                  title={hasEvent ? prefs.calendarEvents[c.key] : undefined}
                >
                  {c.day ?? ''}
                </button>
              );
            })}
          </div>
          {selectedDay && (
            <form
              className="ntp-city-form"
              style={{ marginTop: 8 }}
              onSubmit={e => {
                e.preventDefault();
                updatePrefs(prev => {
                  const nextEvents = { ...prev.calendarEvents };
                  if (dayNoteInput.trim()) nextEvents[selectedDay] = dayNoteInput.trim();
                  else delete nextEvents[selectedDay];
                  return { ...prev, calendarEvents: nextEvents };
                });
                setSelectedDay(null);
              }}
            >
              <input
                type="text"
                className="input"
                value={dayNoteInput}
                onChange={e => setDayNoteInput(e.target.value)}
                placeholder={`Событие на ${selectedDay.slice(8)}...`}
              />
              <button type="submit" className="vision-pill-btn sm primary">Ок</button>
            </form>
          )}
        </div>
      );
    }

    if (id === 'music') {
      return (
        <div
          key="music"
          data-widget-id="music"
          className={clsx(
            'ntp-widget-card widget-music',
            dragWidget === 'music' && 'is-dragging',
            dropWidget === 'music' && 'is-drop-target'
          )}
          onPointerDown={e => startWidgetDrag(e, 'music')}
        >
          <div className="ntp-widget-head">
            <span className="ntp-widget-title">
              <Music className="w-4 h-4 text-accent" />
              <span>Музыка и фокус</span>
            </span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                className="vision-pill-btn sm primary"
                onClick={() => ambientAudio.toggle()}
              >
                {audio.playing ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
              </button>
              <button
                type="button"
                className="vision-pill-btn sm"
                onClick={() => ambientAudio.nextTrack()}
                title="Следующий трек"
              >
                <SkipForward className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
          <div className="ntp-music-now">
            <strong>{audio.track.title}</strong>
            <span>{audio.track.subtitle}</span>
          </div>
          <div className="ntp-music-chips">
            {BUILTIN_TRACKS.map(t => (
              <button
                key={t.id}
                type="button"
                className={clsx('island-chip', audio.track.id === t.id && 'active')}
                onClick={() => ambientAudio.selectTrack(t, true)}
              >
                {t.title}
              </button>
            ))}
          </div>
          <div className="ntp-music-controls">
            <Volume2 className="w-3.5 h-3.5 text-muted" />
            <input
              type="range"
              className="slider"
              min={0}
              max={1}
              step={0.05}
              value={audio.volume}
              onChange={e => ambientAudio.setVolume(parseFloat(e.target.value))}
            />
          </div>
          <form
            className="ntp-city-form"
            onSubmit={e => {
              e.preventDefault();
              if (streamUrl.trim()) {
                ambientAudio.playCustomUrl(streamUrl.trim(), 'Свой поток');
                setStreamUrl('');
              }
            }}
          >
            <input
              type="text"
              className="input"
              value={streamUrl}
              onChange={e => setStreamUrl(e.target.value)}
              placeholder="URL аудиопотока (.mp3 / stream)..."
            />
          </form>
        </div>
      );
    }

    return (
      <div
        key="notes"
        data-widget-id="notes"
        className={clsx(
          'ntp-widget-card widget-notes',
          dragWidget === 'notes' && 'is-dragging',
          dropWidget === 'notes' && 'is-drop-target'
        )}
        onPointerDown={e => startWidgetDrag(e, 'notes')}
      >
        <div className="ntp-widget-head">
          <span className="ntp-widget-title">
            <CheckSquare className="w-4 h-4 text-accent" />
            <span>Заметки и задачи</span>
          </span>
          <span className="ntp-widget-muted">
            {prefs.todos.filter(t => t.done).length}/{prefs.todos.length}
          </span>
        </div>
        <textarea
          className="ntp-notes-area"
          rows={2}
          value={prefs.notes}
          onChange={e => updatePrefs(prev => ({ ...prev, notes: e.target.value }))}
          placeholder="Быстрая заметка для этого пространства..."
        />
        <div className="ntp-todos-list">
          {prefs.todos.map(todo => (
            <div key={todo.id} className={clsx('ntp-todo-row', todo.done && 'is-done')}>
              <label className="ntp-todo-check">
                <input
                  type="checkbox"
                  checked={todo.done}
                  onChange={() =>
                    updatePrefs(prev => ({
                      ...prev,
                      todos: prev.todos.map(t =>
                        t.id === todo.id ? { ...t, done: !t.done } : t
                      ),
                    }))
                  }
                />
                <span>{todo.text}</span>
              </label>
              <button
                type="button"
                className="ntp-todo-del"
                onClick={() =>
                  updatePrefs(prev => ({
                    ...prev,
                    todos: prev.todos.filter(t => t.id !== todo.id),
                  }))
                }
              >
                <X className="w-3 h-3" />
              </button>
            </div>
          ))}
        </div>
        <form
          className="ntp-city-form"
          onSubmit={e => {
            e.preventDefault();
            if (!newTodoText.trim()) return;
            updatePrefs(prev => ({
              ...prev,
              todos: [...prev.todos, { id: `td-${Date.now()}`, text: newTodoText.trim(), done: false }],
            }));
            setNewTodoText('');
          }}
        >
          <input
            type="text"
            className="input"
            value={newTodoText}
            onChange={e => setNewTodoText(e.target.value)}
            placeholder="Новая задача..."
          />
          <button type="submit" className="vision-pill-btn sm primary">
            <Plus className="w-3.5 h-3.5" />
          </button>
        </form>
      </div>
    );
  };

  return (
    <div className="new-tab-shell">
      {/* Live Wallpaper / Video / Image Backdrop */}
      {prefs.wallpaperMode === 'video' && prefs.wallpaperValue ? (
        <video
          className="new-tab-video-bg"
          src={prefs.wallpaperValue}
          autoPlay={!lowFx}
          loop
          muted
          playsInline
          style={{
            filter: `blur(${prefs.wallpaperBlur}px) brightness(${Math.max(0.25, 1 - prefs.wallpaperDim / 100)})`,
          }}
        />
      ) : prefs.wallpaperMode === 'live-aurora' ||
        prefs.wallpaperMode === 'live-cosmos' ||
        prefs.wallpaperMode === 'live-grid' ? (
        <div
          className="new-tab-background"
          style={{
            filter: `blur(${prefs.wallpaperBlur}px) brightness(${Math.max(0.3, 1 - prefs.wallpaperDim / 100)})`,
          }}
        >
          <LiveCanvasWallpaper
            mode={prefs.wallpaperMode}
            accent={activeAccent}
            paused={Boolean(lowFx)}
          />
        </div>
      ) : (
        <div
          className="new-tab-background"
          style={
            prefs.wallpaperMode === 'image' && prefs.wallpaperValue
              ? {
                  backgroundImage: `url(${prefs.wallpaperValue})`,
                  opacity: Math.max(0.25, 1 - prefs.wallpaperDim / 100),
                  filter: `blur(${prefs.wallpaperBlur}px)`,
                }
              : themeBg
              ? {
                  backgroundImage: themeBg.startsWith('linear-gradient') || themeBg.startsWith('radial-gradient')
                    ? themeBg
                    : `url(${themeBg})`,
                  opacity: config?.theme.background_opacity ?? 0.85,
                  filter: `blur(${prefs.wallpaperBlur}px)`,
                }
              : undefined
          }
        />
      )}

      <div className="new-tab-page">
        {/* Top Space & Customization Bar */}
        <div className="new-tab-topbar">
          <div className="new-tab-space-pill">
            <span className="workspace-dot" style={{ backgroundColor: activeAccent }} />
            <span>Пространство: {workspaceName}</span>
            {privateTab && <span className="ntp-private-chip">Инкогнито</span>}
          </div>
          <div className="new-tab-top-actions">
            <button
              type="button"
              className={clsx('vision-pill-btn sm', customizeOpen && 'primary')}
              onClick={() => setCustomizeOpen(o => !o)}
            >
              <Sliders className="w-3.5 h-3.5" />
              <span>Настроить старт</span>
            </button>
            <button
              type="button"
              className="vision-pill-btn sm"
              onClick={() => (onOpenSettings ? onOpenSettings('privacy') : onOpenCustomize?.())}
              title="Щиты и приватность"
            >
              <Shield className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Space Customization Panel */}
        {customizeOpen && (
          <div className="ntp-customize-drawer">
            <div className="ntp-cust-col">
              <h4>Обои и видеофон ({workspaceName})</h4>
              <div className="ntp-cust-chips">
                {[
                  { id: 'live-aurora', label: 'Aurora (Живые)' },
                  { id: 'live-cosmos', label: 'Космос (Живые)' },
                  { id: 'live-grid', label: 'Сетка (Живые)' },
                  { id: 'theme', label: 'Из темы' },
                ].map(m => (
                  <button
                    key={m.id}
                    type="button"
                    className={clsx('island-chip', prefs.wallpaperMode === m.id && 'active')}
                    onClick={() =>
                      updatePrefs(prev => ({
                        ...prev,
                        wallpaperMode: m.id as WallpaperMode,
                      }))
                    }
                  >
                    <Sparkles className="w-3 h-3" />
                    <span>{m.label}</span>
                  </button>
                ))}
                <label className="island-chip cursor-pointer">
                  <ImageIcon className="w-3 h-3" />
                  <span>Фото</span>
                  <input
                    type="file"
                    accept="image/*"
                    style={{ display: 'none' }}
                    onChange={e => handlePickFileForWallpaper(e, false)}
                  />
                </label>
                <label className="island-chip cursor-pointer">
                  <Video className="w-3 h-3" />
                  <span>Видео MP4/WebM</span>
                  <input
                    type="file"
                    accept="video/mp4,video/webm"
                    style={{ display: 'none' }}
                    onChange={e => handlePickFileForWallpaper(e, true)}
                  />
                </label>
              </div>
              <div className="ntp-cust-sliders">
                <label>
                  <span>Размытие ({prefs.wallpaperBlur}px)</span>
                  <input
                    type="range"
                    className="slider"
                    min={0}
                    max={24}
                    value={prefs.wallpaperBlur}
                    onChange={e =>
                      updatePrefs(prev => ({ ...prev, wallpaperBlur: parseInt(e.target.value, 10) }))
                    }
                  />
                </label>
                <label>
                  <span>Затемнение ({prefs.wallpaperDim}%)</span>
                  <input
                    type="range"
                    className="slider"
                    min={0}
                    max={75}
                    value={prefs.wallpaperDim}
                    onChange={e =>
                      updatePrefs(prev => ({ ...prev, wallpaperDim: parseInt(e.target.value, 10) }))
                    }
                  />
                </label>
              </div>
              <div className="ntp-city-form">
                <input
                  type="text"
                  className="input"
                  placeholder="URL видео (.mp4/.webm) или изображения..."
                  value={prefs.wallpaperMode === 'video' || prefs.wallpaperMode === 'image' ? prefs.wallpaperValue : ''}
                  onChange={e => {
                    const val = e.target.value;
                    const isVid = /\.(mp4|webm|ogg)(\?|$)/i.test(val);
                    updatePrefs(prev => ({
                      ...prev,
                      wallpaperMode: isVid ? 'video' : 'image',
                      wallpaperValue: val,
                    }));
                  }}
                />
                <button
                  type="button"
                  className="vision-pill-btn sm"
                  onClick={() => updatePrefs(() => defaultSpacePrefs(workspaceId))}
                >
                  Сброс
                </button>
              </div>
            </div>

            <div className="ntp-cust-col">
              <h4>Виджеты (перетаскивайте на странице)</h4>
              <div className="ntp-cust-chips">
                {prefs.widgetOrder.map(wId => (
                  <button
                    key={wId}
                    type="button"
                    className={clsx('island-chip', prefs.enabledWidgets[wId] && 'active')}
                    onClick={() =>
                      updatePrefs(prev => ({
                        ...prev,
                        enabledWidgets: {
                          ...prev.enabledWidgets,
                          [wId]: !prev.enabledWidgets[wId],
                        },
                      }))
                    }
                  >
                    <i className={WIDGET_LABELS[wId].icon} aria-hidden="true" />
                    <span>{WIDGET_LABELS[wId].title}</span>
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* Search Capsule */}
        <div className="search-section ntp-search-compact">
          <form onSubmit={handleSearch} className="search-form">
            <div className="search-input-wrapper">
              <Search className="search-icon" />
              <input
                type="text"
                className="search-input"
                value={searchQuery}
                onChange={e => setSearchQuery(e.target.value)}
                placeholder={`Поиск в ${engineName} или введите адрес (Alt+клик по ссылке — Peek)...`}
              />
              {searchQuery && (
                <button type="submit" className="search-submit">
                  Найти
                </button>
              )}
            </div>
          </form>
        </div>

        {/* Draggable VisionOS Widgets Dashboard */}
        {visibleWidgets.length > 0 && (
          <section className="ntp-widgets-grid" aria-label="Виджеты стартовой страницы">
            {visibleWidgets.map(wId => renderWidget(wId))}
          </section>
        )}

        {/* Speed Dial Section */}
        <section className="speed-dial-section">
          <div className="section-header">
            <h2 className="section-title">Быстрые ссылки ({workspaceName})</h2>
            <button
              type="button"
              className="section-action"
              onClick={() => {
                setEditingDialId(null);
                setDialTitle('');
                setDialUrl('');
                setDialIconType('auto');
                setDialIconValue('');
                setShowAddModal(true);
              }}
            >
              <Plus className="w-4 h-4" />
              <span>Добавить сайт</span>
            </button>
          </div>

          <div className="speed-dial-grid">
            {prefs.speedDial.map(item => (
              <div
                key={item.id}
                className="speed-dial-card"
                onClick={e => {
                  if (e.altKey && onPeekUrl) {
                    e.preventDefault();
                    onPeekUrl(item.url);
                    return;
                  }
                  onNavigate(item.url);
                }}
              >
                <div className="speed-dial-favicon">{renderDialIcon(item)}</div>
                <div className="speed-dial-title">{item.title}</div>
                <div className="speed-dial-hover-actions">
                  {onPeekUrl && (
                    <button
                      type="button"
                      className="speed-dial-mini"
                      onClick={e => {
                        e.stopPropagation();
                        onPeekUrl(item.url);
                      }}
                      title="Быстрый просмотр (Avello Peek)"
                    >
                      <Eye className="w-3.5 h-3.5" />
                    </button>
                  )}
                  <button
                    type="button"
                    className="speed-dial-mini"
                    onClick={e => {
                      e.stopPropagation();
                      setEditingDialId(item.id);
                      setDialTitle(item.title);
                      setDialUrl(item.url);
                      setDialIconType(item.iconType);
                      setDialIconValue(item.iconValue || '');
                      setShowAddModal(true);
                    }}
                    title="Изменить иконку/ссылку"
                  >
                    <Sliders className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    className="speed-dial-mini danger"
                    onClick={e => {
                      e.stopPropagation();
                      updatePrefs(prev => ({
                        ...prev,
                        speedDial: prev.speedDial.filter(s => s.id !== item.id),
                      }));
                    }}
                    title="Удалить"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))}

            <button
              type="button"
              className="speed-dial-card add-card"
              onClick={() => {
                setEditingDialId(null);
                setDialTitle('');
                setDialUrl('');
                setDialIconType('auto');
                setDialIconValue('');
                setShowAddModal(true);
              }}
            >
              <Plus className="w-6 h-6" />
              <span>Добавить</span>
            </button>
          </div>
        </section>

        {/* Recent Bookmarks (with Alt+Click Peek support) */}
        {bookmarks.length > 0 && (
          <section className="recent-bookmarks-section">
            <h2 className="section-title">Недавние закладки</h2>
            <div className="recent-bookmarks-list">
              {bookmarks
                .filter(b => b.type === 'bookmark')
                .slice(0, 6)
                .map(bm => (
                  <button
                    key={bm.id}
                    type="button"
                    className="recent-bookmark-item"
                    onClick={e => {
                      if (e.altKey && onPeekUrl) {
                        onPeekUrl(bm.url);
                      } else {
                        onNavigate(bm.url);
                      }
                    }}
                    title={`${bm.title} · Alt+клик для Avello Peek`}
                  >
                    <Bookmark className="w-4 h-4 text-accent" />
                    <span className="truncate">{bm.title}</span>
                  </button>
                ))}
            </div>
          </section>
        )}
      </div>

      {/* Add / Edit Speed Dial with Custom Icons Modal */}
      {showAddModal && (
        <div className="modal-backdrop" onClick={() => setShowAddModal(false)}>
          <div className="modal" onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h3>{editingDialId ? 'Изменить быструю ссылку' : 'Добавить быструю ссылку'}</h3>
              <button type="button" onClick={() => setShowAddModal(false)}>
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="modal-content">
              <div className="form-group">
                <label>Название</label>
                <input
                  type="text"
                  className="input"
                  value={dialTitle}
                  onChange={e => setDialTitle(e.target.value)}
                  placeholder="Напр. GitHub"
                />
              </div>
              <div className="form-group">
                <label>URL сайта</label>
                <input
                  type="text"
                  className="input"
                  value={dialUrl}
                  onChange={e => setDialUrl(e.target.value)}
                  placeholder="https://github.com"
                />
              </div>
              <div className="form-group">
                <label>Иконка карточки</label>
                <div className="ntp-cust-chips" style={{ marginBottom: 8 }}>
                  {[
                    { id: 'auto', label: 'Авто (Favicon)' },
                    { id: 'fa', label: 'Иконка' },
                    { id: 'emoji', label: 'Эмодзи' },
                    { id: 'image', label: 'Своя картинка' },
                  ].map(t => (
                    <button
                      key={t.id}
                      type="button"
                      className={clsx('island-chip', dialIconType === t.id && 'active')}
                      onClick={() => setDialIconType(t.id as SpeedDialLink['iconType'])}
                    >
                      {t.label}
                    </button>
                  ))}
                </div>
                {dialIconType === 'fa' && (
                  <div className="ntp-icon-grid">
                    {QUICK_ICONS.map(ic => (
                      <button
                        key={ic}
                        type="button"
                        className={clsx('ntp-icon-pick', dialIconValue === ic && 'active')}
                        onClick={() => setDialIconValue(ic)}
                      >
                        <i className={ic} aria-hidden="true" />
                      </button>
                    ))}
                  </div>
                )}
                {dialIconType === 'emoji' && (
                  <input
                    type="text"
                    className="input"
                    value={dialIconValue}
                    onChange={e => setDialIconValue(e.target.value)}
                    placeholder="🚀 или 🎮 или 📚"
                  />
                )}
                {dialIconType === 'image' && (
                  <div className="flex gap-2">
                    <input
                      type="text"
                      className="input"
                      value={dialIconValue}
                      onChange={e => setDialIconValue(e.target.value)}
                      placeholder="URL картинки или загрузите файл..."
                    />
                    <label className="btn btn-secondary btn-sm cursor-pointer">
                      Файл
                      <input type="file" accept="image/*" style={{ display: 'none' }} onChange={handlePickDialIcon} />
                    </label>
                  </div>
                )}
              </div>
            </div>
            <div className="modal-footer">
              <button type="button" className="btn btn-secondary" onClick={() => setShowAddModal(false)}>
                Отмена
              </button>
              <button type="button" className="btn btn-primary" onClick={handleSaveDial}>
                Сохранить
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export default NewTabPage;
