import React, { useEffect, useState } from 'react';
import {
  Activity,
  Download,
  EyeOff,
  FolderOpen,
  Gamepad2,
  Pause,
  Play,
  SkipForward,
  Sparkles,
  Timer,
  Volume2,
  Zap,
} from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import clsx from 'clsx';
import { DownloadItem, PowerStatus } from '../types/browser';
import { AudioState, BUILTIN_TRACKS, ambientAudio } from '../utils/ambientAudio';

export interface IslandNotice {
  id: string;
  text: string;
  tone?: 'info' | 'boost' | 'focus' | 'success';
}

interface AvelloIslandProps {
  downloads: DownloadItem[];
  notice: IslandNotice | null;
  focusMode: boolean;
  focusSecondsLeft: number | null;
  boostActive: boolean;
  gameDetected: boolean;
  power?: PowerStatus | null;
  drawerOpen: boolean;
  onToggleDrawer: () => void;
  onToggleFocus: () => void;
  onStartPomodoro: (mins: number | null) => void;
  onToggleBoost: () => void;
  onOpenTaskManager: () => void;
}

export const AvelloIsland: React.FC<AvelloIslandProps> = ({
  downloads,
  notice,
  focusMode,
  focusSecondsLeft,
  boostActive,
  gameDetected,
  power,
  drawerOpen,
  onToggleDrawer,
  onToggleFocus,
  onStartPomodoro,
  onToggleBoost,
  onOpenTaskManager,
}) => {
  const [audio, setAudio] = useState<AudioState>(() => ambientAudio.getState());

  useEffect(() => ambientAudio.subscribe(setAudio), []);

  const activeDownloads = downloads.filter(d => d.state === 'in_progress');
  const latestDownload = activeDownloads[0] || downloads[0];

  const formatTimer = (sec: number) => {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  };

  let pillLabel = 'Avello Island';
  let pillIcon: React.ReactNode = <Sparkles className="w-3.5 h-3.5 text-accent" />;
  let pillProgress: number | null = null;

  if (notice) {
    pillLabel = notice.text;
    pillIcon =
      notice.tone === 'boost' ? (
        <Zap className="w-3.5 h-3.5 text-warning" />
      ) : notice.tone === 'focus' ? (
        <EyeOff className="w-3.5 h-3.5 text-accent" />
      ) : (
        <Sparkles className="w-3.5 h-3.5 text-success" />
      );
  } else if (activeDownloads.length > 0 && latestDownload) {
    const pct =
      latestDownload.total_bytes > 0
        ? Math.min(100, Math.round((latestDownload.received_bytes / latestDownload.total_bytes) * 100))
        : null;
    pillProgress = pct;
    pillLabel =
      pct !== null
        ? `${latestDownload.filename} · ${pct}%`
        : `Загрузка: ${latestDownload.filename}`;
    pillIcon = <Download className="w-3.5 h-3.5 text-accent animate-bounce" />;
  } else if (audio.playing) {
    pillLabel = audio.track.title;
    pillIcon = (
      <span className="island-eq" aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
    );
  } else if (boostActive) {
    pillLabel = gameDetected ? 'Boost · Игра' : 'Avello Boost';
    pillIcon = <Zap className="w-3.5 h-3.5 text-warning" />;
  } else if (focusSecondsLeft !== null && focusSecondsLeft > 0) {
    pillLabel = `Фокус ${formatTimer(focusSecondsLeft)}`;
    pillIcon = <Timer className="w-3.5 h-3.5 text-accent" />;
  } else if (focusMode) {
    pillLabel = 'Режим фокуса';
    pillIcon = <EyeOff className="w-3.5 h-3.5 text-accent" />;
  } else if (power?.on_battery && power.battery_percent <= 30) {
    pillLabel = `Заряд ${power.battery_percent}%`;
    pillIcon = <Zap className="w-3.5 h-3.5 text-warning" />;
  }

  return (
    <div className={clsx('avello-island-wrap', drawerOpen && 'is-open')}>
      <div
        className={clsx(
          'avello-island-pill',
          (audio.playing || boostActive || focusMode || activeDownloads.length > 0 || Boolean(notice)) && 'is-live'
        )}
        onClick={onToggleDrawer}
        role="button"
        tabIndex={0}
        onKeyDown={e => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            onToggleDrawer();
          }
        }}
        title="Avello Island: музыка, загрузки, фокус и Boost"
      >
        <span className="avello-island-icon">{pillIcon}</span>
        <span className="avello-island-text">{pillLabel}</span>

        {audio.playing && (
          <button
            type="button"
            className="avello-island-mini-btn"
            onClick={e => {
              e.stopPropagation();
              ambientAudio.toggle();
            }}
            title="Пауза"
          >
            <Pause className="w-3 h-3" />
          </button>
        )}

        {pillProgress !== null && (
          <span className="avello-island-progress">
            <span style={{ width: `${pillProgress}%` }} />
          </span>
        )}
      </div>

      {drawerOpen && (
        <div className="avello-island-drawer" onClick={e => e.stopPropagation()}>
          <div className="island-section">
            <div className="island-section-head">
              <span>Звук и атмосфера</span>
              <div className="island-player-btns">
                <button
                  type="button"
                  className="vision-pill-btn sm primary"
                  onClick={() => ambientAudio.toggle()}
                >
                  {audio.playing ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
                  <span>{audio.playing ? 'Пауза' : 'Играть'}</span>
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
            <div className="island-track-name">{audio.track.title} · {audio.track.subtitle}</div>
            <div className="island-track-chips">
              {BUILTIN_TRACKS.map(tr => (
                <button
                  key={tr.id}
                  type="button"
                  className={clsx('island-chip', audio.track.id === tr.id && 'active')}
                  onClick={() => ambientAudio.selectTrack(tr, true)}
                >
                  {tr.title}
                </button>
              ))}
            </div>
            <label className="island-volume-row">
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
            </label>
          </div>

          <div className="island-section">
            <div className="island-section-head">
              <span>Режимы Avello</span>
            </div>
            <div className="island-mode-grid">
              <button
                type="button"
                className={clsx('island-mode-btn', focusMode && 'active')}
                onClick={onToggleFocus}
              >
                <EyeOff className="w-4 h-4" />
                <span>{focusMode ? 'Выйти из Фокуса' : 'Avello Focus'}</span>
              </button>
              <button
                type="button"
                className={clsx('island-mode-btn', boostActive && 'active')}
                onClick={onToggleBoost}
              >
                {gameDetected ? <Gamepad2 className="w-4 h-4" /> : <Zap className="w-4 h-4" />}
                <span>{boostActive ? 'Boost включён' : 'Avello Boost'}</span>
              </button>
              <button
                type="button"
                className="island-mode-btn"
                onClick={() => onStartPomodoro(focusSecondsLeft ? null : 25)}
              >
                <Timer className="w-4 h-4" />
                <span>{focusSecondsLeft ? `Стоп (${formatTimer(focusSecondsLeft)})` : 'Таймер 25 мин'}</span>
              </button>
              <button
                type="button"
                className="island-mode-btn"
                onClick={onOpenTaskManager}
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
              <div className="island-downloads-list">
                {downloads.slice(0, 3).map(dl => (
                  <div key={dl.id} className="island-download-row">
                    <div className="truncate">{dl.filename}</div>
                    <button
                      type="button"
                      className="vision-pill-btn sm"
                      onClick={() => void invoke('reveal_download', { path: dl.path }).catch(() => {})}
                      title="Открыть в папке"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export default AvelloIsland;
