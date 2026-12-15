// ============================================================================
// Settings Modal Component — VisionOS Spatial Glass Shell
// Two-column frosted interface with left pill navigation + live badges,
// spacious right canvas, floating close orb, and live confirmation toast.
// ============================================================================

import React, { useState, useEffect, useCallback, useRef } from 'react';
import { switchProfile, speedDialKey } from '../hooks/useLibrary';
import { PerformanceMonitor } from './PerformanceMonitor';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import {
  X,
  SlidersHorizontal,
  Palette,
  Layout,
  Shield,
  Users,
  Cpu,
  Download,
  Upload,
  RotateCcw,
  Zap,
  Gauge,
  BatteryCharging,
  CheckCircle,
  AlertTriangle,
  Puzzle,
  ArrowLeftRight,
  Power,
  EyeOff,
} from 'lucide-react';
import clsx from 'clsx';
import { ThemeEditor } from './ThemeEditor';
import { PrivacySettings } from './PrivacySettings';
import { ExtensionsPanel } from './ExtensionsPanel';
import { ImportExportPanel } from './ImportExportPanel';
import { defaultDock, dockActions, DockId, moveDock, visibleDock } from '../utils/dock';
import { AvelloLogo } from './AvelloLogo';
import { TaskManagerModal } from './TaskManagerModal';
import {
  BookmarkItem,
  HistoryEntry,
  ImportedBookmark,
  ImportedHistoryEntry,
  Tab,
  Workspace,
} from '../types/browser';

interface Config {
  layout: any;
  theme: any;
  profile: any;
  privacy: any;
  startup: any;
  advanced: any;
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

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
  config: Config;
  updateConfig: (key: string, value: any) => void;
  onResetConfig?: () => Promise<void>;
  onReloadConfig?: () => Promise<void>;
  initialSection?: string;
  profiles: Profile[];
  onProfilesChanged?: () => Promise<void> | void;
  bookmarks?: BookmarkItem[];
  history?: HistoryEntry[];
  workspaces?: Workspace[];
  onImportBookmarks?: (items: ImportedBookmark[]) => number;
  onImportHistory?: (items: ImportedHistoryEntry[]) => number;
  onRestoreBackup?: (payload: {
    bookmarks?: BookmarkItem[] | null;
    history?: HistoryEntry[] | null;
    speed_dial?: unknown;
    workspaces?: Workspace[] | null;
  }) => void;
  onNavigateUrl?: (url: string) => void;
  onExtensionsUpdated?: () => void;
  initialExtensionsSubTab?: 'installed' | 'cws' | 'catalog' | 'browsers' | 'userscripts';
  tabs?: Tab[];
  activeTabId?: string | null;
  boostActive?: boolean;
  onSelectTab?: (tabId: string) => void;
  onSleepTab?: (tabId: string) => Promise<void> | void;
  onRunBoost?: () => Promise<{ freed_mb?: number; suspended_tabs?: number } | void>;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  open,
  onClose,
  config,
  updateConfig,
  onResetConfig,
  onReloadConfig,
  initialSection = 'appearance',
  profiles,
  onProfilesChanged,
  bookmarks = [],
  history = [],
  workspaces = [],
  onImportBookmarks = () => 0,
  onImportHistory = () => 0,
  onRestoreBackup,
  onNavigateUrl,
  onExtensionsUpdated,
  initialExtensionsSubTab = 'installed',
  tabs = [],
  activeTabId = null,
  boostActive = false,
  onSelectTab,
  onSleepTab,
  onRunBoost,
}) => {
  const [activeSection, setActiveSection] = useState(initialSection);
  const [extCount, setExtCount] = useState(0);
  const [pwCount, setPwCount] = useState(0);
  const [toastText, setToastText] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToastText(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      toastTimerRef.current = null;
      setToastText(null);
    }, 2200);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (open && initialSection) {
      setActiveSection(initialSection);
    }
  }, [open, initialSection]);

  const refreshCounts = useCallback(() => {
    invoke<any[]>('list_extensions')
      .then(list => setExtCount(list.filter(x => x.enabled).length))
      .catch(() => {});
    invoke<any[]>('list_saved_passwords')
      .then(list => setPwCount(list.length))
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (open) {
      refreshCounts();
    }
  }, [open, refreshCounts]);

  if (!open) return null;

  const sections: Array<{
    id: string;
    label: string;
    icon: React.ReactNode;
    badge?: number | string;
  }> = [
    { id: 'appearance', label: 'Темы и стиль', icon: <Palette className="w-4 h-4" /> },
    { id: 'general', label: 'Основные', icon: <SlidersHorizontal className="w-4 h-4" /> },
    { id: 'layout', label: 'Пространство', icon: <Layout className="w-4 h-4" /> },
    { id: 'privacy', label: 'Приватность', icon: <Shield className="w-4 h-4" /> },
    {
      id: 'extensions',
      label: 'Расширения',
      icon: <Puzzle className="w-4 h-4" />,
      badge: extCount > 0 ? extCount : undefined,
    },
    {
      id: 'import_export',
      label: 'Импорт и пароли',
      icon: <ArrowLeftRight className="w-4 h-4" />,
      badge: pwCount > 0 ? pwCount : undefined,
    },
    {
      id: 'profiles',
      label: 'Профили',
      icon: <Users className="w-4 h-4" />,
      badge: profiles.length > 0 ? profiles.length : undefined,
    },
    { id: 'performance', label: 'Движок и скорость', icon: <Zap className="w-4 h-4" /> },
    { id: 'advanced', label: 'Дополнительно', icon: <Cpu className="w-4 h-4" /> },
  ];

  const handleResetConfig = async () => {
    if (confirm('Сбросить все настройки Avello к значениям по умолчанию?')) {
      try {
        await onResetConfig?.();
        showToast('Настройки сброшены');
      } catch (e) {
        console.error('Failed to reset config:', e);
      }
    }
  };

  const handleExportConfig = async () => {
    try {
      let speedDial: unknown = [];
      try {
        const raw = localStorage.getItem(speedDialKey());
        if (raw) speedDial = JSON.parse(raw);
      } catch {
        speedDial = [];
      }
      const backupJson = await invoke<string>('export_full_avello_backup', {
        bookmarks,
        history,
        speedDial,
        workspaces,
      });
      const blob = new Blob([backupJson], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `avello-data-passwords-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showToast('Данные, настройки и пароли экспортированы');
    } catch (e) {
      console.error('Failed to export backup:', e);
    }
  };

  const handleImportConfig = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;

    const reader = new FileReader();
    reader.onload = async (e) => {
      try {
        const raw = String(e.target?.result || '');
        const parsed = JSON.parse(raw);
        if (parsed && (parsed.format === 'avello-backup-v1' || parsed.passwords || parsed.config)) {
          const res = await invoke<{
            passwords_added: number;
            userscripts_added: number;
            extensions_added?: number;
            bookmarks?: BookmarkItem[] | null;
            history?: HistoryEntry[] | null;
            speed_dial?: unknown;
            workspaces?: Workspace[] | null;
          }>('import_full_avello_backup', { jsonText: raw });
          onRestoreBackup?.(res);
          refreshCounts();
          onExtensionsUpdated?.();
          await onReloadConfig?.();
          showToast(`Восстановлено (паролей +${res.passwords_added})`);
        } else if (parsed && typeof parsed === 'object') {
          Object.entries(parsed).forEach(([section, values]) => {
            if (values && typeof values === 'object') {
              Object.entries(values as Record<string, any>).forEach(([key, value]) => {
                updateConfig(`${section}.${key}`, value);
              });
            }
          });
          showToast('Конфигурация применена');
        }
      } catch (err) {
        console.error('Failed to import config/backup:', err);
        showToast('Не удалось импортировать файл');
      }
    };
    reader.readAsText(file);
  };

  return (
    <div
      className="modal-overlay vision-settings-overlay"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="settings-title"
      onKeyDownCapture={event => {
        if (event.key === 'Escape') {
          event.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="settings-modal vision-settings-window" onClick={e => e.stopPropagation()}>
        <button
          type="button"
          className="vision-settings-close-orb"
          onClick={onClose}
          aria-label="Закрыть настройки"
          title="Закрыть (Esc)"
        >
          <X className="w-4 h-4" />
        </button>

        <div className="settings-body vision-settings-layout">
          {/* Left Frosted Navigation Rail */}
          <aside className="vision-settings-sidebar">
            <div className="vision-settings-brand">
              <AvelloLogo size={24} />
              <div>
                <h2 id="settings-title" className="vision-settings-brand-title">Avello</h2>
                <span className="vision-settings-brand-sub">Настройки VisionOS</span>
              </div>
            </div>

            <nav className="settings-nav vision-settings-nav" aria-label="Разделы настроек">
              {sections.map(section => (
                <button
                  key={section.id}
                  type="button"
                  className={clsx(
                    'settings-nav-item vision-nav-item',
                    activeSection === section.id && 'active'
                  )}
                  aria-current={activeSection === section.id ? 'page' : undefined}
                  onClick={() => setActiveSection(section.id)}
                >
                  <span className="settings-nav-icon">{section.icon}</span>
                  <span className="settings-nav-label">{section.label}</span>
                  {section.badge !== undefined && (
                    <span className="vision-nav-badge">{section.badge}</span>
                  )}
                </button>
              ))}
            </nav>

            <div className="vision-sidebar-footer-actions">
              <button
                type="button"
                className="vision-sidebar-mini-btn"
                onClick={handleExportConfig}
                title="Экспорт всех данных, паролей и настроек"
              >
                <Download className="w-3.5 h-3.5" />
                <span>Экспорт</span>
              </button>
              <label className="vision-sidebar-mini-btn" title="Импорт данных, паролей и настроек (.json)">
                <Upload className="w-3.5 h-3.5" />
                <span>Импорт</span>
                <input type="file" accept=".json" onChange={handleImportConfig} style={{ display: 'none' }} />
              </label>
              <button
                type="button"
                className="vision-sidebar-mini-btn is-danger"
                onClick={handleResetConfig}
                title="Сбросить настройки"
              >
                <RotateCcw className="w-3.5 h-3.5" />
              </button>
            </div>
          </aside>

          {/* Right Spacious Glass Content Area */}
          <div key={activeSection} className="settings-content vision-settings-canvas">
            {activeSection === 'appearance' && (
              <ThemeEditor
                config={config.theme}
                onUpdateConfig={updateConfig}
                onNotify={showToast}
              />
            )}
            {activeSection === 'general' && (
              <GeneralSettings config={config} updateConfig={updateConfig} onNotify={showToast} />
            )}
            {activeSection === 'layout' && (
              <LayoutSettings config={config} updateConfig={updateConfig} onNotify={showToast} />
            )}
            {activeSection === 'privacy' && (
              <PrivacySettings
                autofillPasswords={config.privacy.autofill_passwords ?? true}
                onToggleAutofill={val => {
                  updateConfig('privacy.autofill_passwords', val);
                  showToast(val ? 'Автозаполнение паролей включено' : 'Автозаполнение паролей выключено');
                }}
                onPasswordsRestored={refreshCounts}
                onRestoreBackup={onRestoreBackup}
                onReloadConfig={onReloadConfig}
                onNotify={showToast}
              />
            )}
            {activeSection === 'extensions' && (
              <ExtensionsPanel
                initialSubTab={initialExtensionsSubTab}
                onCountChanged={count => {
                  setExtCount(count);
                  onExtensionsUpdated?.();
                }}
                onNavigateUrl={url => {
                  onNavigateUrl?.(url);
                  onClose();
                }}
                onNotify={showToast}
              />
            )}
            {activeSection === 'import_export' && (
              <ImportExportPanel
                bookmarks={bookmarks}
                history={history}
                workspaces={workspaces}
                onImportBookmarks={onImportBookmarks}
                onImportHistory={onImportHistory}
                onRestoreBackup={onRestoreBackup}
                onReloadConfig={onReloadConfig}
                onPasswordsCountChanged={setPwCount}
                onExtensionsChanged={refreshCounts}
                onNotify={showToast}
              />
            )}
            {activeSection === 'profiles' && (
              <ProfileSettings
                profiles={profiles}
                activeProfileId={config.profile.active_profile}
                onProfilesChanged={onProfilesChanged}
                onNotify={showToast}
              />
            )}
            {activeSection === 'performance' && (
              <PerformanceSettings
                config={config}
                updateConfig={updateConfig}
                tabs={tabs}
                activeTabId={activeTabId}
                boostActive={boostActive}
                onSelectTab={id => {
                  onSelectTab?.(id);
                  onClose();
                }}
                onSleepTab={onSleepTab}
                onRunBoost={onRunBoost}
              />
            )}
            {activeSection === 'advanced' && (
              <AdvancedSettings config={config} updateConfig={updateConfig} />
            )}
          </div>
        </div>

        {/* Floating Bottom-Right Toast */}
        {toastText && (
          <div className="vision-settings-toast" role="status">
            <span className="vision-settings-toast-dot" />
            <span>{toastText}</span>
          </div>
        )}
      </div>
    </div>
  );
};

// ============================================================================
// Settings Sections
// ============================================================================

const GeneralSettings: React.FC<{
  config: Config;
  updateConfig: (key: string, value: any) => void;
  onNotify?: (msg: string) => void;
}> = ({ config, updateConfig, onNotify }) => {
  const setAndNotify = (k: string, v: any) => {
    updateConfig(k, v);
    onNotify?.('Настройки сохранены');
  };

  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Основные</h3>
          <p className="vision-hero-subtitle">
            Поведение при запуске, поисковая система, язык интерфейса и автообновления Avello.
          </p>
        </div>
      </div>

      <div className="vision-glass-card">
        <h4 className="vision-card-title">Запуск браузера</h4>
        <div className="settings-group" style={{ marginTop: 10 }}>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">При старте Avello</span>
              <span className="settings-row-description">Какие вкладки открывать при запуске</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={config.startup.behavior}
              onChange={e => setAndNotify('startup.behavior', e.target.value)}
            >
              <option value="restore">Восстановить прошлую сессию</option>
              <option value="homepage">Открыть домашнюю страницу</option>
              <option value="tabs">Открыть заданные URL</option>
              <option value="blank">Открыть новую вкладку</option>
            </select>
          </div>

          {config.startup.behavior === 'homepage' && (
            <div className="settings-row">
              <div className="settings-row-label">
                <span className="settings-row-title">Домашняя страница</span>
              </div>
              <input
                className="input settings-row-control"
                value={config.startup.homepage}
                onChange={e => updateConfig('startup.homepage', e.target.value)}
                placeholder="https://example.com"
              />
            </div>
          )}

          {config.startup.behavior === 'tabs' && (
            <div className="settings-row">
              <div className="settings-row-label">
                <span className="settings-row-title">Стартовые вкладки</span>
                <span className="settings-row-description">По одному URL на строку</span>
              </div>
              <textarea
                className="input settings-row-control"
                value={config.startup.startup_tabs.join('\n')}
                onChange={e => updateConfig('startup.startup_tabs', e.target.value.split('\n').filter(Boolean))}
                placeholder="https://example.com&#10;https://another.com"
                rows={4}
              />
            </div>
          )}
        </div>
      </div>

      <div className="vision-glass-card">
        <h4 className="vision-card-title">Поиск и язык</h4>
        <div className="settings-group" style={{ marginTop: 10 }}>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Поисковая система по умолчанию</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={config.advanced.search_engine || 'duckduckgo'}
              onChange={e => setAndNotify('advanced.search_engine', e.target.value)}
            >
              <option value="duckduckgo">DuckDuckGo</option>
              <option value="google">Google</option>
              <option value="bing">Bing</option>
              <option value="brave">Brave Search</option>
              <option value="startpage">Startpage</option>
            </select>
          </div>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Язык интерфейса / Language</span>
              <span className="settings-row-description">Локализация панелей Avello</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={config.advanced.language || 'ru'}
              onChange={e => setAndNotify('advanced.language', e.target.value)}
            >
              <option value="ru">Русский</option>
              <option value="en">English</option>
            </select>
          </div>
        </div>
      </div>

      <div className="vision-glass-card">
        <h4 className="vision-card-title">Быстрый запуск и работа в фоне</h4>
        <p className="vision-hero-subtitle" style={{ marginTop: 4 }}>
          Удерживает лёгкий процесс Avello в системном трее Windows, чтобы браузер открывался мгновенно.
        </p>
        <div className="settings-group" style={{ marginTop: 10 }}>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Быстрое открытие (работа в фоне)</span>
              <span className="settings-row-description">
                При закрытии окна Avello сворачивается в трей вместо полного завершения
              </span>
            </div>
            <div className="settings-row-control">
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.startup.background_mode ?? true}
                  onChange={e => setAndNotify('startup.background_mode', e.target.checked)}
                />
                <span className="vision-switch-track" />
              </label>
            </div>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Автозапуск в фоне при входе в Windows</span>
              <span className="settings-row-description">
                Тихий предзапуск в трее при старте системы без открытия окна
              </span>
            </div>
            <div className="settings-row-control">
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.startup.launch_on_login ?? false}
                  onChange={e => {
                    const checked = e.target.checked;
                    updateConfig('startup.launch_on_login', checked);
                    invoke('set_windows_background_autostart', { enabled: checked }).catch(() => {});
                    onNotify?.(checked ? 'Фоновый автозапуск Windows включён' : 'Автозапуск Windows выключен');
                  }}
                />
                <span className="vision-switch-track" />
              </label>
            </div>
          </div>

          <div className="vision-hero-actions" style={{ paddingTop: 8 }}>
            <button
              type="button"
              className="vision-pill-btn"
              onClick={() => invoke('hide_to_background').catch(() => {})}
            >
              <EyeOff className="w-4 h-4" />
              <span>Свернуть в фон</span>
            </button>
            <button
              type="button"
              className="vision-pill-btn"
              style={{ color: '#fca5a5', borderColor: 'rgba(239, 68, 68, 0.32)' }}
              onClick={() => invoke('exit_avello_completely').catch(() => {})}
            >
              <Power className="w-4 h-4" />
              <span>Выгрузить полностью</span>
            </button>
          </div>
        </div>
      </div>

      <GitHubUpdatesCard config={config} updateConfig={updateConfig} />
    </div>
  );
};

interface UpdateCheckResult {
  update_available: boolean;
  current_version: string;
  latest_version: string;
  release_url: string;
  notes: string;
  pub_date: string;
  asset_name?: string | null;
  asset_url?: string | null;
  asset_size: number;
  message: string;
}

interface UpdateProgressPayload {
  status: string;
  percent: number;
  downloaded_bytes: number;
  total_bytes: number;
  message: string;
}

const GitHubUpdatesCard: React.FC<{
  config: Config;
  updateConfig: (key: string, value: any) => void;
}> = ({ config, updateConfig }) => {
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [result, setResult] = useState<UpdateCheckResult | null>(null);
  const [progress, setProgress] = useState<UpdateProgressPayload | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    invoke<{ last_result?: UpdateCheckResult | null }>('get_update_status')
      .then(st => {
        if (st?.last_result) setResult(st.last_result);
      })
      .catch(() => {});

    let unlistenProg: UnlistenFn | null = null;
    listen<UpdateProgressPayload>('update-progress', ev => {
      if (ev.payload) {
        setProgress(ev.payload);
        if (ev.payload.status === 'error') {
          setInstalling(false);
        }
      }
    }).then(fn => {
      unlistenProg = fn;
    });

    return () => {
      if (unlistenProg) unlistenProg();
    };
  }, []);

  const handleCheck = async () => {
    setChecking(true);
    setErrorMsg(null);
    try {
      const res = await invoke<UpdateCheckResult>('check_updates');
      setResult(res);
    } catch (e: any) {
      setErrorMsg(String(e || 'Ошибка проверки обновлений'));
    } finally {
      setChecking(false);
    }
  };

  const handleInstall = async () => {
    setInstalling(true);
    setErrorMsg(null);
    try {
      await invoke<string>('download_and_install_update');
    } catch (e: any) {
      setErrorMsg(String(e || 'Не удалось установить обновление'));
      setInstalling(false);
    }
  };

  return (
    <div className="vision-glass-card">
      <h4 className="vision-card-title">Обновления (GitHub Releases)</h4>
      <p className="vision-hero-subtitle" style={{ marginTop: 4 }}>
        Автоматическая проверка и установка новых версий Avello из iDominiqe/Avello
      </p>

      <div className="settings-group" style={{ marginTop: 12 }}>
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Автообновление через GitHub</span>
            <span className="settings-row-description">
              Проверять новые релизы при запуске и каждые 6 часов
            </span>
          </div>
          <label className="vision-switch">
            <input
              type="checkbox"
              checked={config.advanced.auto_update ?? true}
              onChange={e => updateConfig('advanced.auto_update', e.target.checked)}
            />
            <span className="vision-switch-track" />
          </label>
        </div>

        <div className="update-card">
          <div className="update-card-header">
            <div className="update-card-meta">
              <span className="update-version-pill">
                <i className="fa-brands fa-github" aria-hidden="true" /> Avello v{result?.current_version || '0.3.0'}
              </span>
              <span className="update-repo-label">iDominiqe/Avello</span>
            </div>
            <div className="update-card-actions">
              <button
                type="button"
                className="vision-pill-btn"
                onClick={handleCheck}
                disabled={checking || installing}
              >
                <i className={clsx('fa-solid fa-rotate', checking && 'fa-spin')} aria-hidden="true" />{' '}
                {checking ? 'Проверка...' : 'Проверить'}
              </button>
              {result?.update_available && (
                <button
                  type="button"
                  className="vision-pill-btn is-primary"
                  onClick={handleInstall}
                  disabled={installing || !result.asset_url}
                >
                  <i className="fa-solid fa-cloud-arrow-down" aria-hidden="true" />{' '}
                  {installing ? 'Загрузка...' : `Обновить до v${result.latest_version}`}
                </button>
              )}
            </div>
          </div>

          {result?.message && <p className="update-status-text">{result.message}</p>}
          {result?.update_available && result.notes && (
            <pre className="update-notes-box">{result.notes.slice(0, 500)}</pre>
          )}
          {progress && (progress.status === 'downloading' || progress.status === 'installing' || progress.status === 'restart_required') && (
            <div className="update-progress-wrap">
              <div className="update-progress-meta">
                <span>{progress.message}</span>
                <span>{progress.percent}%</span>
              </div>
              <div className="update-progress-track">
                <div className="update-progress-fill" style={{ width: `${progress.percent}%` }} />
              </div>
            </div>
          )}
          {errorMsg && <p className="update-error-text">{errorMsg}</p>}
        </div>
      </div>
    </div>
  );
};

const LayoutSettings: React.FC<{
  config: Config;
  updateConfig: (key: string, value: any) => void;
  onNotify?: (msg: string) => void;
}> = ({ config, updateConfig, onNotify }) => {
  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Пространство и макет</h3>
          <p className="vision-hero-subtitle">
            Расположение панели вкладок, боковой панели, закладок и элементов окна.
          </p>
        </div>
      </div>

      <div className="vision-glass-card">
        <h4 className="vision-card-title">Режим вкладок</h4>
        <div className="layout-options" style={{ marginTop: 12 }}>
          {[
            { value: 'vision', label: 'VisionOS Spatial', icon: 'fa-solid fa-glasses' },
            { value: 'top', label: 'Сверху (Классика)', icon: 'fa-solid fa-window-maximize' },
            { value: 'left', label: 'Вертикально слева', icon: 'fa-solid fa-table-columns' },
            { value: 'compact', label: 'Компактный', icon: 'fa-solid fa-compress' },
          ].map(option => (
            <button
              key={option.value}
              type="button"
              className={clsx('layout-option', config.layout.tab_position === option.value && 'active')}
              onClick={() => {
                updateConfig('layout.tab_position', option.value);
                onNotify?.(`Режим: ${option.label}`);
              }}
            >
              <span className="layout-option-icon">
                <i className={option.icon} aria-hidden="true" />
              </span>
              <span className="layout-option-label">{option.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="vision-glass-card">
        <div className="settings-group">
          <div className="settings-row">
            <div className="settings-row-label">
              <label className="settings-row-title" htmlFor="dock-position">Панель навигации VisionOS</label>
              <span className="settings-row-description">Если скрыть панель, шестерёнка появится рядом с расширениями.</span>
            </div>
            <select id="dock-position" className="vision-glass-select settings-row-control"
                value={config.layout.dock_position ?? 'left'}
                onChange={e => updateConfig('layout.dock_position', e.target.value)}>
                <option value="left">Слева</option>
                <option value="right">Справа</option>
                <option value="top">Сверху</option>
                <option value="bottom">Снизу</option>
                <option value="hidden">Скрыть</option>
            </select>
          </div>
          <DockEditor items={config.layout.dock_items}
            onChange={items => updateConfig('layout.dock_items', items)} />
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Панель закладок</span>
              <span className="settings-row-description">Показывать полосу закладок под адресной строкой</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.layout.show_bookmarks_bar}
                onChange={e => updateConfig('layout.show_bookmarks_bar', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Zen Mode (фокус)</span>
              <span className="settings-row-description">Скрывать верхние панели и показывать при наведении</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.layout.zen_mode}
                onChange={e => updateConfig('layout.zen_mode', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Боковая панель поверх сайта</span>
              <span className="settings-row-description">Раскрытие закладок, истории и списка вкладок не сдвигает и не сжимает сайт</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.layout.sidebar_overlay ?? true}
                onChange={e => updateConfig('layout.sidebar_overlay', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Ширина боковой панели</span>
              <span className="settings-row-description">{config.layout.sidebar_width}px</span>
            </div>
            <input
              type="range"
              className="slider settings-row-control"
              min="220"
              max="420"
              step="10"
              value={config.layout.sidebar_width}
              onChange={e => updateConfig('layout.sidebar_width', parseInt(e.target.value, 10))}
            />
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Высота панели вкладок</span>
              <span className="settings-row-description">{config.layout.tab_bar_height}px</span>
            </div>
            <input
              type="range"
              className="slider settings-row-control"
              min="30"
              max="48"
              step="2"
              value={config.layout.tab_bar_height}
              onChange={e => updateConfig('layout.tab_bar_height', parseInt(e.target.value, 10))}
            />
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Кнопки окна (Свернуть / Закрыть)</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={config.layout.window_controls}
              onChange={e => updateConfig('layout.window_controls', e.target.value)}
            >
              <option value="right">Справа (Windows / Linux)</option>
              <option value="left">Слева (macOS)</option>
            </select>
          </div>
        </div>
      </div>
    </div>
  );
};

const ProfileSettings: React.FC<{
  profiles: Profile[];
  activeProfileId?: string;
  onProfilesChanged?: () => Promise<void> | void;
  onNotify?: (msg: string) => void;
}> = ({ profiles, activeProfileId, onProfilesChanged, onNotify }) => {
  const [newName, setNewName] = useState('');
  const [adding, setAdding] = useState(false);
  const [quotas, setQuotas] = useState<Record<string, number>>({});
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editHomepage, setEditHomepage] = useState('');

  useEffect(() => {
    for (const p of profiles) {
      invoke<{ used_bytes: number }>('get_storage_quota', { profileId: p.id })
        .then(q => setQuotas(prev => ({ ...prev, [p.id]: q.used_bytes })))
        .catch(() => {});
    }
  }, [profiles]);

  const handleAdd = async () => {
    if (!newName.trim()) return;
    await invoke('create_profile', { name: newName.trim() });
    setNewName('');
    setAdding(false);
    await onProfilesChanged?.();
    onNotify?.('Профиль создан');
  };

  const handleSwitch = switchProfile;

  const handleDelete = async (id: string) => {
    await invoke('delete_profile', { id });
    await onProfilesChanged?.();
    onNotify?.('Профиль удалён');
  };

  const handleSaveEdit = async (profile: Profile) => {
    const nextSettings = {
      ...profile.settings,
      homepage: editHomepage.trim() || profile.settings?.homepage || 'about:newtab',
    };
    await invoke('update_profile_settings', {
      profileId: profile.id,
      settings: nextSettings,
    });
    setEditingId(null);
    await onProfilesChanged?.();
    onNotify?.('Профиль обновлён');
  };

  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Профили</h3>
          <p className="vision-hero-subtitle">
            Изолированные хранилища cookies, сессий, кеша и расширений для разных задач.
          </p>
        </div>
        <button
          type="button"
          className="vision-pill-btn is-primary"
          onClick={() => setAdding(a => !a)}
        >
          Добавить профиль
        </button>
      </div>

      {adding && (
        <div className="vision-glass-card">
          <div className="flex gap-2 items-center">
            <input
              type="text"
              className="input flex-1"
              value={newName}
              onChange={e => setNewName(e.target.value)}
              onKeyDown={e => {
                if (e.key === 'Enter') handleAdd();
              }}
              placeholder="Имя нового профиля (напр. Work, Gaming)..."
            />
            <button type="button" className="vision-pill-btn is-primary" onClick={handleAdd}>
              Создать
            </button>
          </div>
        </div>
      )}

      <div className="profiles-grid">
        {profiles.map(profile => {
          const isCurrent = profile.id === activeProfileId || (!activeProfileId && profile.is_default);
          const usedMb = ((quotas[profile.id] || 0) / (1024 * 1024)).toFixed(1);
          return (
            <div key={profile.id} className={clsx('profile-card', isCurrent && 'active')}>
              <div className="profile-card-header">
                <div className="profile-avatar">
                  {profile.incognito ? <Shield className="w-7 h-7" /> : <Users className="w-7 h-7" />}
                </div>
                <div className="profile-info">
                  <h4 className="profile-name">
                    {profile.name} {isCurrent ? '• Активен' : ''}
                  </h4>
                  <p className="profile-meta">
                    {profile.incognito ? 'Инкогнито' : 'Изолированный'} • {usedMb} MB
                  </p>
                </div>
              </div>
              {editingId === profile.id && (
                <div className="mt-2 mb-2 flex gap-2">
                  <input
                    type="text"
                    className="input flex-1"
                    value={editHomepage}
                    onChange={e => setEditHomepage(e.target.value)}
                    placeholder="Домашняя страница"
                  />
                  <button
                    type="button"
                    className="vision-pill-btn is-primary"
                    onClick={() => handleSaveEdit(profile)}
                  >
                    OK
                  </button>
                </div>
              )}
              <div className="profile-card-actions">
                {!isCurrent && (
                  <button
                    type="button"
                    className="vision-pill-btn is-primary"
                    onClick={() => handleSwitch(profile.id)}
                  >
                    Активировать
                  </button>
                )}
                {!profile.is_default && !isCurrent && (
                  <button
                    type="button"
                    className="vision-pill-btn"
                    onClick={() => handleDelete(profile.id)}
                  >
                    Удалить
                  </button>
                )}
                <button
                  type="button"
                  className="vision-pill-btn"
                  onClick={() => {
                    setEditingId(editingId === profile.id ? null : profile.id);
                    setEditHomepage(profile.settings?.homepage || 'about:newtab');
                  }}
                >
                  Изменить
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};

const AdvancedSettings: React.FC<{ config: Config; updateConfig: (key: string, value: any) => void }> = ({
  config,
  updateConfig,
}) => {
  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Дополнительно</h3>
          <p className="vision-hero-subtitle">
            Контент-настройки веб-платформы, масштаб, WebRTC и сведения о сборке Avello.
          </p>
        </div>
      </div>

      <div className="vision-glass-card">
        <div className="settings-group">
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">WebRTC</span>
              <span className="settings-row-description">Видеозвонки и трансляция экрана в веб-приложениях</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.webrtc_enabled}
                onChange={e => updateConfig('advanced.webrtc_enabled', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Масштаб страниц по умолчанию</span>
              <span className="settings-row-description">{Math.round(config.advanced.default_zoom * 100)}%</span>
            </div>
            <input
              type="range"
              className="slider settings-row-control"
              min="0.5"
              max="2"
              step="0.1"
              value={config.advanced.default_zoom}
              onChange={e => updateConfig('advanced.default_zoom', parseFloat(e.target.value))}
            />
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">JavaScript</span>
              <span className="settings-row-description">Разрешить сайтам выполнение JavaScript</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.javascript_enabled}
                onChange={e => updateConfig('advanced.javascript_enabled', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">WebAssembly</span>
              <span className="settings-row-description">Поддержка WASM в веб-приложениях и играх</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.wasm_enabled}
                onChange={e => updateConfig('advanced.wasm_enabled', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>
        </div>
      </div>

      <div className="about-card vision-glass-card">
        <div className="about-logo">
          <AvelloLogo size={54} />
        </div>
        <div className="about-info">
          <h4 className="about-name">Avello Browser</h4>
          <p className="about-version">Версия 0.3.0 • VisionOS Spatial Edition</p>
          <p className="about-description">
            Rust + Tauri 2 + Edge WebView2 • Native Extensions • DPAPI Password Vault
          </p>
        </div>
      </div>
    </div>
  );
};

interface EngineRuntimeStatus {
  engine_name: string;
  webview2_installed: boolean;
  webview2_version?: string | null;
  using_bundled_runtime: boolean;
  bundled_runtime_path?: string | null;
  fallback_chromium_path?: string | null;
  performance_mode: 'eco' | 'optimal' | 'maximum';
  browser_args: string;
}

const PerformanceSettings: React.FC<{
  config: Config;
  updateConfig: (key: string, value: any) => void;
  tabs?: Tab[];
  activeTabId?: string | null;
  boostActive?: boolean;
  onSelectTab?: (tabId: string) => void;
  onSleepTab?: (tabId: string) => Promise<void> | void;
  onRunBoost?: () => Promise<{ freed_mb?: number; suspended_tabs?: number } | void>;
}> = ({
  config,
  updateConfig,
  tabs = [],
  activeTabId = null,
  boostActive = false,
  onSelectTab,
  onSleepTab,
  onRunBoost,
}) => {
  const [engineStatus, setEngineStatus] = useState<EngineRuntimeStatus | null>(null);
  const currentMode = config.advanced.performance_mode || 'optimal';
  const sleepEnabled = config.advanced.tab_sleeping_enabled ?? true;
  const sleepTimeout = Math.min(currentMode === 'eco' ? 3 : 60, config.advanced.tab_sleep_timeout_mins ?? 10);
  const maxActive = Math.min(currentMode === 'eco' ? 4 : 20, config.advanced.max_active_webviews ?? 8);

  useEffect(() => {
    invoke<EngineRuntimeStatus>('get_engine_status')
      .then(setEngineStatus)
      .catch(err => console.warn('get_engine_status failed:', err));
  }, [currentMode, config.advanced.hardware_acceleration]);

  const modes: {
    id: 'optimal' | 'maximum' | 'eco';
    title: string;
    badge: string;
    desc: string;
    icon: React.ReactNode;
  }[] = [
    {
      id: 'optimal',
      title: 'Оптимальная',
      badge: 'Рекомендуется',
      desc: 'Баланс скорости и памяти: GPU-ускорение + сон неактивных вкладок.',
      icon: <Gauge className="w-6 h-6 text-accent" />,
    },
    {
      id: 'maximum',
      title: 'Максимальная',
      badge: 'Для активной работы',
      desc: 'Больше вкладок остаётся в памяти. Фоновые страницы по-прежнему могут засыпать.',
      icon: <Zap className="w-6 h-6 text-warning" />,
    },
    {
      id: 'eco',
      title: 'Энергосбережение',
      badge: 'Для ноутбука',
      desc: 'Меньше эффектов размытия и быстрый сон фоновых вкладок.',
      icon: <BatteryCharging className="w-6 h-6 text-success" />,
    },
  ];

  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Движок и производительность</h3>
          <p className="vision-hero-subtitle">
            Выберите режим и настройте его под себя. При нехватке памяти Avello раньше усыпит неактивные вкладки.
          </p>
        </div>
      </div>

      <PerformanceMonitor />

      {onSelectTab && onSleepTab && onRunBoost && (
        <div className="vision-glass-card">
          <TaskManagerModal
            embedded
            tabs={tabs}
            activeTabId={activeTabId}
            boostActive={boostActive}
            onSelectTab={onSelectTab}
            onSleepTab={onSleepTab}
            onRunBoost={onRunBoost}
          />
        </div>
      )}

      <div className="perf-mode-grid">
        {modes.map(mode => (
          <button
            key={mode.id}
            type="button"
            className={clsx('perf-mode-card', currentMode === mode.id && 'active')}
            onClick={() => {
              if (mode.id === currentMode) return;
              const [limit, timeout] = mode.id === 'eco' ? [4, 3] : mode.id === 'maximum' ? [16, 30] : [8, 10];
              updateConfig('advanced.performance_mode', mode.id);
              updateConfig('advanced.tab_sleep_timeout_mins', timeout);
              updateConfig('advanced.max_active_webviews', limit);
            }}
          >
            <div className="perf-mode-header">
              {mode.icon}
              <span className="perf-mode-badge">{mode.badge}</span>
            </div>
            <div className="perf-mode-title">{mode.title}</div>
            <div className="perf-mode-desc">{mode.desc}</div>
          </button>
        ))}
      </div>

      <div className="vision-glass-card">
        <h4 className="vision-card-title">Управление памятью и GPU</h4>
        <div className="settings-group" style={{ marginTop: 10 }}>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Аппаратное ускорение GPU</span>
              <span className="settings-row-description">Аппаратная растеризация Chromium</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.hardware_acceleration}
                onChange={e => updateConfig('advanced.hardware_acceleration', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Сон фоновых вкладок</span>
              <span className="settings-row-description">Выгружает неактивные вкладки из ОЗУ</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={sleepEnabled}
                onChange={e => updateConfig('advanced.tab_sleeping_enabled', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Время до сна: {sleepTimeout} мин</span>
            </div>
            <input
              type="range"
              className="slider settings-row-control"
              min={1}
              max={currentMode === 'eco' ? 3 : 60}
              step={1}
              value={sleepTimeout}
              disabled={!sleepEnabled}
              onChange={e => updateConfig('advanced.tab_sleep_timeout_mins', parseInt(e.target.value, 10))}
            />
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Макс. активных WebView: {maxActive}</span>
            </div>
            <input
              type="range"
              className="slider settings-row-control"
              min={2}
              max={currentMode === 'eco' ? 4 : 20}
              step={1}
              value={maxActive}
              disabled={!sleepEnabled}
              onChange={e => updateConfig('advanced.max_active_webviews', parseInt(e.target.value, 10))}
            />
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Лимит памяти JavaScript (V8)</span>
              <span className="settings-row-description">Относится к куче V8. Общий расход памяти браузера может быть выше.</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={String(config.advanced.memory_limit_mb ?? 4096)}
              onChange={e => updateConfig('advanced.memory_limit_mb', parseInt(e.target.value, 10))}
            >
              <option value="0">Авто (Chromium Default)</option>
              <option value="2048">2 ГБ (Экономный)</option>
              <option value="4096">4 ГБ (Оптимальный)</option>
              <option value="8192">8 ГБ (Максимум)</option>
            </select>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Потоки растеризации</span>
            </div>
            <select
              className="vision-glass-select settings-row-control"
              value={String(config.advanced.raster_threads ?? 4)}
              onChange={e => updateConfig('advanced.raster_threads', parseInt(e.target.value, 10))}
            >
              <option value="2">2 потока</option>
              <option value="4">4 потока</option>
              <option value="8">8 потоков</option>
            </select>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Аппаратное видеоускорение (Zero-Copy / DComp)</span>
              <span className="settings-row-description">Снижает нагрузку CPU при просмотре видео 1080p/4K (применится к новым вкладкам)</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.hardware_video_decode ?? true}
                onChange={e => updateConfig('advanced.hardware_video_decode', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Адаптивное отключение анимаций</span>
              <span className="settings-row-description">Автоматически отключает лишние эффекты и живые фоны при высокой нагрузке CPU/ОЗУ</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.adaptive_animations ?? true}
                onChange={e => updateConfig('advanced.adaptive_animations', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Экономия батареи для ноутбука</span>
              <span className="settings-row-description">
                При заряде ≤ {config.advanced.battery_saver_threshold ?? 25}% снижает размытие и усыпляет фон быстрее
              </span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.battery_saver_auto ?? true}
                onChange={e => updateConfig('advanced.battery_saver_auto', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Avello Boost (авто-режим для игр)</span>
              <span className="settings-row-description">Автоматически освобождает память и приостанавливает фон при запуске игр</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.game_boost_auto ?? true}
                onChange={e => updateConfig('advanced.game_boost_auto', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Плавная инерционная прокрутка</span>
            </div>
            <label className="vision-switch">
              <input
                type="checkbox"
                checked={config.advanced.smooth_scrolling ?? true}
                onChange={e => updateConfig('advanced.smooth_scrolling', e.target.checked)}
              />
              <span className="vision-switch-track" />
            </label>
          </div>
        </div>
      </div>

      <div className="engine-status-card vision-glass-card">
        {engineStatus ? (
          <div className="engine-status-grid">
            <div className="engine-status-row">
              <span className="engine-status-label">Активный движок</span>
              <span className="engine-status-badge">
                {engineStatus.webview2_installed || engineStatus.using_bundled_runtime ? (
                  <CheckCircle className="w-4 h-4 text-success" />
                ) : (
                  <AlertTriangle className="w-4 h-4 text-warning" />
                )}
                <span>{engineStatus.engine_name}</span>
              </span>
            </div>
            <div className="engine-status-row">
              <span className="engine-status-label">Версия Chromium / WebView2</span>
              <span className="engine-status-val">{engineStatus.webview2_version || 'Не определена'}</span>
            </div>
            <div className="engine-status-row">
              <span className="engine-status-label">Резервный Chromium на Windows</span>
              <span className="engine-status-val truncate" title={engineStatus.fallback_chromium_path || ''}>
                {engineStatus.fallback_chromium_path || 'Встроенный bootstrapper в установщике'}
              </span>
            </div>
            <div className="engine-status-row">
              <span className="engine-status-label">Флаги Chromium</span>
              <code className="engine-status-code">{engineStatus.browser_args}</code>
            </div>
          </div>
        ) : (
          <p className="text-muted">Загрузка статуса движка...</p>
        )}
      </div>
    </div>
  );
};

export default SettingsModal;


function DockEditor({ items, onChange }: { items: string[]; onChange: (ids: DockId[]) => void }) {
  const visible = visibleDock(items);
  const hidden = defaultDock.filter(id => !visible.includes(id));
  return (
    <details className="dock-editor">
      <summary>Настроить кнопки панели <span>{visible.length} из {defaultDock.length}</span></summary>
      <p>Перетаскивайте кнопки на самой панели или меняйте порядок стрелками ниже.</p>
      {[...visible, ...hidden].map(id => {
        const [label, icon] = dockActions[id];
        const index = visible.indexOf(id);
        return (
          <div key={id} className="dock-editor-row">
            <i className={`fa-solid fa-${icon}`} aria-hidden="true" />
            <span>{label}</span>
            {index >= 0 && <>
              <button type="button" disabled={index === 0} aria-label={`Выше — ${label}`}
                onClick={() => onChange(moveDock(visible, id, visible[index - 1]))}>
                <i className="fa-solid fa-chevron-up" aria-hidden="true" />
              </button>
              <button type="button" disabled={index === visible.length - 1} aria-label={`Ниже — ${label}`}
                onClick={() => onChange(moveDock(visible, id, visible[index + 1]))}>
                <i className="fa-solid fa-chevron-down" aria-hidden="true" />
              </button>
            </>}
            <label className="vision-switch">
              <input type="checkbox" checked={index >= 0} aria-label={`Показывать — ${label}`}
                onChange={event => onChange(event.target.checked ? [...visible, id] : visible.filter(v => v !== id))} />
              <span className="vision-switch-track" />
            </label>
          </div>
        );
      })}
      <button type="button" className="vision-pill-btn" onClick={() => onChange([...defaultDock])}>
        <RotateCcw size={15} /> Вернуть стандартные кнопки
      </button>
    </details>
  );
}
