import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ExternalLink, Globe, RefreshCw, ArrowLeft, X, EyeOff, Zap, Activity } from 'lucide-react';
import clsx from 'clsx';
import { Sidebar } from './Sidebar';
import { BookmarkItem, DownloadItem, HistoryEntry, Profile, Tab, TabGroup } from '../types/browser';
import { AudioState, BUILTIN_TRACKS, ambientAudio } from '../utils/ambientAudio';

interface QuickMenuPayload {
  kind: 'quick-menu' | 'island';
  glassStyle?: string;
  focusMode?: boolean;
  boostActive?: boolean;
  downloads?: DownloadItem[];
  focusSecondsLeft?: number | null;
}

const GLASS_LABELS: Record<string, string> = {
  frosted: 'Матовое стекло',
  clear: 'Прозрачное iOS',
  blur: 'Мягкое One UI',
};

export const PopupOverlaySurface: React.FC = () => {
  const [payload, setPayload] = useState<QuickMenuPayload>({ kind: 'quick-menu' });
  const [audio, setAudio] = useState<AudioState>(() => ambientAudio.getState());

  useEffect(() => ambientAudio.subscribe(setAudio), []);

  useEffect(() => {
    const unlistenPromise = listen<QuickMenuPayload>('avello-overlay-sync', ev => {
      if (ev.payload) setPayload(ev.payload);
    });
    const handleBlur = () => {
      void invoke('sync_overlay_surface', {
        surface: 'popup',
        visible: false,
        x: 0,
        y: 0,
        width: 240,
        height: 280,
      }).catch(() => {});
      void invoke('send_overlay_event', {
        target: 'ui',
        eventName: 'avello-popup-closed',
        payload: true,
      }).catch(() => {});
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') handleBlur();
    };
    window.addEventListener('blur', handleBlur);
    window.addEventListener('keydown', handleKey);
    return () => {
      window.removeEventListener('blur', handleBlur);
      window.removeEventListener('keydown', handleKey);
      void unlistenPromise.then(fn => fn());
    };
  }, []);

  const trigger = (action: string, extra?: unknown) => {
    void invoke('send_overlay_event', {
      target: 'ui',
      eventName: 'avello-popup-action',
      payload: { action, extra },
    }).catch(() => {});
  };

  if (payload.kind === 'island') {
    const downloads = payload.downloads || [];
    return (
      <div className="overlay-popup-surface">
        <div className="avello-island-drawer is-standalone">
          <div className="island-section">
            <div className="island-section-head">
              <span>Avello Island · Звук</span>
              <div className="island-player-btns">
                <button
                  type="button"
                  className="vision-pill-btn sm primary"
                  onClick={() => trigger('audio-toggle')}
                >
                  <span>{audio.playing ? 'Пауза' : 'Играть'}</span>
                </button>
              </div>
            </div>
            <div className="island-track-chips">
              {BUILTIN_TRACKS.map(tr => (
                <button
                  key={tr.id}
                  type="button"
                  className={clsx('island-chip', audio.track.id === tr.id && 'active')}
                  onClick={() => trigger('audio-track', tr)}
                >
                  {tr.title}
                </button>
              ))}
            </div>
          </div>

          <div className="island-section">
            <div className="island-section-head">
              <span>Режимы</span>
            </div>
            <div className="island-mode-grid">
              <button
                type="button"
                className={clsx('island-mode-btn', payload.focusMode && 'active')}
                onClick={() => trigger('toggle-focus')}
              >
                <EyeOff className="w-4 h-4" />
                <span>{payload.focusMode ? 'Выйти из Фокуса' : 'Avello Focus'}</span>
              </button>
              <button
                type="button"
                className={clsx('island-mode-btn', payload.boostActive && 'active')}
                onClick={() => trigger('toggle-boost')}
              >
                <Zap className="w-4 h-4" />
                <span>{payload.boostActive ? 'Отключить Boost' : 'Avello Boost'}</span>
              </button>
              <button
                type="button"
                className="island-mode-btn"
                onClick={() => trigger('task-manager')}
              >
                <Activity className="w-4 h-4" />
                <span>Диспетчер задач</span>
              </button>
            </div>
          </div>

          {downloads.length > 0 && (
            <div className="island-section">
              <div className="island-section-head">
                <span>Загрузки ({downloads.length})</span>
              </div>
              {downloads.slice(0, 3).map(dl => (
                <div key={dl.id} className="island-download-row">
                  <div className="truncate">{dl.filename}</div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="overlay-popup-surface">
      <div className="vision-quick-menu is-standalone" role="menu">
        <button type="button" className="vision-quick-item is-highlighted" onClick={() => trigger('new-tab')}>
          <i className="fa-solid fa-square-plus" aria-hidden="true" />
          <span>Новая вкладка</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('incognito')}>
          <i className="fa-solid fa-user-secret" aria-hidden="true" />
          <span>Окно инкогнито</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('cycle-glass')}>
          <i className="fa-solid fa-droplet" aria-hidden="true" />
          <span>Стекло: {GLASS_LABELS[payload.glassStyle || 'frosted'] || 'Матовое'}</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('toggle-focus')}>
          <i className="fa-solid fa-bullseye" aria-hidden="true" />
          <span>{payload.focusMode ? 'Выключить Avello Focus' : 'Avello Focus'}</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('toggle-boost')}>
          <i className="fa-solid fa-bolt" aria-hidden="true" />
          <span>{payload.boostActive ? 'Boost активен' : 'Avello Boost (ОЗУ)'}</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('task-manager')}>
          <i className="fa-solid fa-microchip" aria-hidden="true" />
          <span>Диспетчер задач</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('themes')}>
          <i className="fa-solid fa-wand-magic-sparkles" aria-hidden="true" />
          <span>Темы и свечение</span>
        </button>
        <button type="button" className="vision-quick-item" onClick={() => trigger('settings')}>
          <i className="fa-solid fa-sliders" aria-hidden="true" />
          <span>Настройки</span>
        </button>
      </div>
    </div>
  );
};

interface SidebarSyncPayload {
  activePanel: string;
  profiles: Profile[];
  activeProfile: Profile | null;
  bookmarks: BookmarkItem[];
  history: HistoryEntry[];
  tabs: Tab[];
  groups?: TabGroup[];
  activeTabId: string | null;
  language?: 'ru' | 'en';
}

export const SidebarOverlaySurface: React.FC = () => {
  const [sync, setSync] = useState<SidebarSyncPayload>({
    activePanel: 'bookmarks',
    profiles: [],
    activeProfile: null,
    bookmarks: [],
    history: [],
    tabs: [],
    activeTabId: null,
  });

  useEffect(() => {
    const unlistenPromise = listen<SidebarSyncPayload>('avello-overlay-sync', ev => {
      if (ev.payload) setSync(ev.payload);
    });
    return () => {
      void unlistenPromise.then(fn => fn());
    };
  }, []);

  const emitAction = (type: string, data?: unknown) => {
    void invoke('send_overlay_event', {
      target: 'ui',
      eventName: 'avello-sidebar-action',
      payload: { type, data },
    }).catch(() => {});
  };

  return (
    <div className="overlay-sidebar-surface">
      <Sidebar
        activePanel={sync.activePanel}
        onPanelChange={p => emitAction('panel', p)}
        onClose={() => emitAction('close')}
        onOpenSettings={sec => emitAction('settings', sec)}
        profiles={sync.profiles}
        activeProfile={sync.activeProfile}
        bookmarks={sync.bookmarks}
        onAddBookmark={bm => emitAction('add-bookmark', bm)}
        onRemoveBookmark={id => emitAction('remove-bookmark', id)}
        onUpdateBookmark={(id, title, url) => emitAction('update-bookmark', { id, title, url })}
        history={sync.history}
        onClearHistory={() => emitAction('clear-history')}
        onNavigate={url => emitAction('navigate', url)}
        tabs={sync.tabs}
        activeTabId={sync.activeTabId}
        onTabClick={id => emitAction('tab-click', id)}
        onTabClose={id => emitAction('tab-close', id)}
        onTabPin={id => emitAction('tab-pin', id)}
        onTabMute={id => emitAction('tab-mute', id)}
        onTabReorder={(from, to) => emitAction('tab-reorder', { from, to })}
        onNewTab={() => emitAction('new-tab')}
        language={sync.language || 'ru'}
      />
    </div>
  );
};

export const PeekChromeSurface: React.FC = () => {
  const [info, setInfo] = useState<{ url: string; title?: string; loading?: boolean }>({
    url: '',
    title: 'Avello Peek',
    loading: true,
  });

  useEffect(() => {
    const unlistenPromise = listen<{ url?: string; title?: string; loading?: boolean }>(
      'avello-overlay-sync',
      ev => {
        setInfo(prev => ({
          url: ev.payload?.url ?? prev.url,
          title: ev.payload?.title ?? prev.title,
          loading: ev.payload?.loading ?? prev.loading,
        }));
      }
    );
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void invoke('close_avello_peek').catch(() => {});
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      void unlistenPromise.then(fn => fn());
    };
  }, []);

  return (
    <div className="avello-peek-chrome-bar">
      <div className="peek-chrome-left">
        <span className="peek-badge">Avello Peek</span>
        <button
          type="button"
          className="peek-icon-btn"
          onClick={() => void invoke('control_avello_peek', { action: 'back' })}
          title="Назад"
        >
          <ArrowLeft className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          className="peek-icon-btn"
          onClick={() => void invoke('control_avello_peek', { action: 'reload' })}
          title="Обновить"
        >
          <RefreshCw className={clsx('w-3.5 h-3.5', info.loading && 'animate-spin')} />
        </button>
        <div className="peek-url-pill" title={info.url}>
          <Globe className="w-3.5 h-3.5 text-accent" />
          <span className="truncate">{info.title || info.url}</span>
        </div>
      </div>
      <div className="peek-chrome-right">
        <button
          type="button"
          className="vision-pill-btn sm primary"
          onClick={() => {
            if (info.url) {
              void invoke('send_overlay_event', {
                target: 'ui',
                eventName: 'avello-peek-promote',
                payload: info.url,
              });
            }
            void invoke('close_avello_peek');
          }}
        >
          <ExternalLink className="w-3.5 h-3.5" />
          <span>Открыть во вкладке</span>
        </button>
        <button
          type="button"
          className="vision-pill-btn sm"
          onClick={() => void invoke('close_avello_peek')}
          title="Закрыть (Esc)"
        >
          <X className="w-3.5 h-3.5" />
          <span>Закрыть</span>
        </button>
      </div>
    </div>
  );
};
