// ============================================================================
// Settings Modal Component
// Beautiful settings modal with all customization options
// ============================================================================

import React, { useState, useEffect } from 'react';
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
} from 'lucide-react';
import clsx from 'clsx';
import { ThemeEditor } from './ThemeEditor';
import { PrivacySettings } from './PrivacySettings';
import { AvelloLogo } from './AvelloLogo';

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
  initialSection?: string;
  profiles: Profile[];
  onProfilesChanged?: () => Promise<void> | void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  open,
  onClose,
  config,
  updateConfig,
  onResetConfig,
  initialSection = 'appearance',
  profiles,
  onProfilesChanged,
}) => {
  const [activeSection, setActiveSection] = useState(initialSection);

  useEffect(() => {
    if (open && initialSection) {
      setActiveSection(initialSection);
    }
  }, [open, initialSection]);

  if (!open) return null;

  const sections = [
    { id: 'general', label: 'General', icon: <SlidersHorizontal className="w-5 h-5" /> },
    { id: 'appearance', label: 'Appearance', icon: <Palette className="w-5 h-5" /> },
    { id: 'performance', label: 'Производительность', icon: <Zap className="w-5 h-5" /> },
    { id: 'layout', label: 'Layout', icon: <Layout className="w-5 h-5" /> },
    { id: 'privacy', label: 'Privacy', icon: <Shield className="w-5 h-5" /> },
    { id: 'profiles', label: 'Profiles', icon: <Users className="w-5 h-5" /> },
    { id: 'advanced', label: 'Advanced', icon: <Cpu className="w-5 h-5" /> },
  ];

  const handleResetConfig = async () => {
    if (confirm('Reset all settings to defaults? This cannot be undone.')) {
      try {
        await onResetConfig?.();
      } catch (e) {
        console.error('Failed to reset config:', e);
      }
    }
  };

  const handleExportConfig = async () => {
    try {
      const configJson = JSON.stringify(config, null, 2);
      const blob = new Blob([configJson], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `browser-config-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      console.error('Failed to export config:', e);
    }
  };

  const handleImportConfig = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (!file) return;

    const reader = new FileReader();
    reader.onload = (e) => {
      try {
        const importedConfig = JSON.parse(e.target?.result as string);
        Object.entries(importedConfig).forEach(([section, values]) => {
          Object.entries(values as Record<string, any>).forEach(([key, value]) => {
            updateConfig(`${section}.${key}`, value);
          });
        });
      } catch (err) {
        console.error('Failed to import config:', err);
      }
    };
    reader.readAsText(file);
  };

  return (
    <div className="modal-overlay" onClick={onClose} role="dialog" aria-modal="true" aria-labelledby="settings-title">
      <div className="settings-modal" onClick={e => e.stopPropagation()}>
        <div className="settings-header">
          <h2 id="settings-title" className="settings-title">Settings</h2>
          <div className="settings-header-actions">
            <button className="btn btn-secondary btn-sm" onClick={handleExportConfig} title="Export settings">
              <Download className="w-4 h-4 mr-1" />
              Export
            </button>
            <label className="btn btn-secondary btn-sm" title="Import settings">
              <Upload className="w-4 h-4 mr-1" />
              Import
              <input type="file" accept=".json" onChange={handleImportConfig} style={{ display: 'none' }} />
            </label>
            <button className="btn btn-secondary btn-sm" onClick={handleResetConfig} title="Reset to defaults">
              <RotateCcw className="w-4 h-4 mr-1" />
              Reset
            </button>
            <button className="modal-close" onClick={onClose} aria-label="Close settings">
              <X className="w-5 h-5" />
            </button>
          </div>
        </div>

        <div className="settings-body">
          <nav className="settings-nav" aria-label="Settings sections">
            {sections.map(section => (
              <button
                key={section.id}
                className={clsx('settings-nav-item', activeSection === section.id && 'active')}
                onClick={() => setActiveSection(section.id)}
              >
                <span className="settings-nav-icon">{section.icon}</span>
                <span className="settings-nav-label">{section.label}</span>
              </button>
            ))}
          </nav>

          <div className="settings-content">
            {activeSection === 'general' && <GeneralSettings config={config} updateConfig={updateConfig} />}
            {activeSection === 'appearance' && <ThemeEditor config={config.theme} onUpdateConfig={updateConfig} />}
            {activeSection === 'performance' && <PerformanceSettings config={config} updateConfig={updateConfig} />}
            {activeSection === 'layout' && <LayoutSettings config={config} updateConfig={updateConfig} />}
            {activeSection === 'privacy' && <PrivacySettings />}
            {activeSection === 'profiles' && (
              <ProfileSettings
                profiles={profiles}
                activeProfileId={config.profile.active_profile}
                onProfilesChanged={onProfilesChanged}
              />
            )}
            {activeSection === 'advanced' && <AdvancedSettings config={config} updateConfig={updateConfig} />}
          </div>
        </div>
      </div>
    </div>
  );
};

// ============================================================================
// Settings Sections
// ============================================================================

const GeneralSettings: React.FC<{ config: Config; updateConfig: (key: string, value: any) => void }> = ({ config, updateConfig }) => {
  return (
    <div className="settings-section">
      <h3 className="settings-section-title">Startup</h3>
      <p className="settings-section-description">Choose what happens when you open the browser</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">On startup</span>
            <span className="settings-row-description">Choose what pages to open when starting the browser</span>
          </div>
          <select
            className="select settings-row-control"
            value={config.startup.behavior}
            onChange={e => updateConfig('startup.behavior', e.target.value)}
          >
            <option value="restore">Restore previous session</option>
            <option value="homepage">Open homepage</option>
            <option value="tabs">Open specific tabs</option>
            <option value="blank">Open new tab page</option>
          </select>
        </div>

        {config.startup.behavior === 'homepage' && (
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Homepage</span>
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
              <span className="settings-row-title">Startup tabs</span>
              <span className="settings-row-description">One URL per line</span>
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

      <h3 className="settings-section-title">Search Engine</h3>
      <p className="settings-section-description">Choose your default search engine</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Search engine</span>
          </div>
          <select
            className="select settings-row-control"
            value={config.advanced.search_engine || 'duckduckgo'}
            onChange={e => updateConfig('advanced.search_engine', e.target.value)}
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
            <span className="settings-row-description">Переключение подписей панелей Avello</span>
          </div>
          <select
            className="select settings-row-control"
            value={config.advanced.language || 'ru'}
            onChange={e => updateConfig('advanced.language', e.target.value)}
          >
            <option value="ru">Русский</option>
            <option value="en">English</option>
          </select>
        </div>
      </div>

      <h3 className="settings-section-title">Performance</h3>
      <p className="settings-section-description">Browser performance settings</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Hardware acceleration</span>
            <span className="settings-row-description">Use GPU for rendering (requires restart)</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.hardware_acceleration}
              onChange={e => updateConfig('advanced.hardware_acceleration', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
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
    <>
      <h3 className="settings-section-title" style={{ marginTop: 20 }}>
        Обновления (GitHub Releases)
      </h3>
      <p className="settings-section-description">
        Автоматическая проверка и установка новых версий Avello из репозитория iDominiqe/Avello
      </p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Автообновление через GitHub</span>
            <span className="settings-row-description">
              Автоматически проверять новые релизы при запуске и каждые 6 часов
            </span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.auto_update ?? true}
              onChange={e => updateConfig('advanced.auto_update', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="update-card">
          <div className="update-card-header">
            <div className="update-card-meta">
              <span className="update-version-pill">
                <i className="fa-brands fa-github" aria-hidden="true" /> Avello v{result?.current_version || '0.1.0'}
              </span>
              <span className="update-repo-label">iDominiqe/Avello</span>
            </div>
            <div className="update-card-actions">
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={handleCheck}
                disabled={checking || installing}
              >
                <i className={clsx('fa-solid fa-rotate', checking && 'fa-spin')} aria-hidden="true" />{' '}
                {checking ? 'Проверка...' : 'Проверить'}
              </button>
              {result?.update_available && (
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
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
    </>
  );
};

const LayoutSettings: React.FC<{ config: Config; updateConfig: (key: string, value: any) => void }> = ({ config, updateConfig }) => {
  return (
    <div className="settings-section">
      <h3 className="settings-section-title">Tab Bar</h3>
      <p className="settings-section-description">Choose tab bar position and style</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Tab position</span>
          </div>
          <div className="settings-row-control">
            <div className="layout-options">
              {[
                { value: 'top', label: 'Top', icon: '⬆️' },
                { value: 'left', label: 'Left', icon: '⬅️' },
                { value: 'compact', label: 'Compact', icon: '📏' },
                { value: 'vision', label: 'Vision Pro', icon: '🥽' },
              ].map(option => (
                <button
                  key={option.value}
                  className={clsx('layout-option', config.layout.tab_position === option.value && 'active')}
                  onClick={() => updateConfig('layout.tab_position', option.value)}
                >
                  <span className="layout-option-icon">{option.icon}</span>
                  <span className="layout-option-label">{option.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Show bookmarks bar</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.layout.show_bookmarks_bar}
              onChange={e => updateConfig('layout.show_bookmarks_bar', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Zen mode (minimal UI)</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.layout.zen_mode}
              onChange={e => updateConfig('layout.zen_mode', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Sidebar width</span>
            <span className="settings-row-description">{config.layout.sidebar_width}px</span>
          </div>
          <input
            type="range"
            className="slider settings-row-control"
            min="200"
            max="400"
            step="10"
            value={config.layout.sidebar_width}
            onChange={e => updateConfig('layout.sidebar_width', parseInt(e.target.value))}
          />
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Tab bar height</span>
            <span className="settings-row-description">{config.layout.tab_bar_height}px</span>
          </div>
          <input
            type="range"
            className="slider settings-row-control"
            min="28"
            max="48"
            step="2"
            value={config.layout.tab_bar_height}
            onChange={e => updateConfig('layout.tab_bar_height', parseInt(e.target.value))}
          />
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Window controls position</span>
          </div>
          <select
            className="select settings-row-control"
            value={config.layout.window_controls}
            onChange={e => updateConfig('layout.window_controls', e.target.value)}
          >
            <option value="right">Right (Windows/Linux)</option>
            <option value="left">Left (macOS)</option>
          </select>
        </div>
      </div>
    </div>
  );
};

const ProfileSettings: React.FC<{
  profiles: Profile[];
  activeProfileId?: string;
  onProfilesChanged?: () => Promise<void> | void;
}> = ({ profiles, activeProfileId, onProfilesChanged }) => {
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
  };

  const handleSwitch = async (id: string) => {
    await invoke('set_active_profile', { id });
    await onProfilesChanged?.();
  };

  const handleDelete = async (id: string) => {
    await invoke('delete_profile', { id });
    await onProfilesChanged?.();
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
  };

  return (
    <div className="settings-section">
      <div className="settings-section-header">
        <h3 className="settings-section-title">Profiles</h3>
        <button
          type="button"
          className="btn btn-primary btn-sm"
          onClick={() => setAdding(a => !a)}
        >
          Add Profile
        </button>
      </div>

      {adding && (
        <div className="settings-group" style={{ padding: 12, marginBottom: 14 }}>
          <div className="flex gap-2 items-center">
            <input
              type="text"
              className="input flex-1"
              value={newName}
              onChange={e => setNewName(e.target.value)}
              onKeyDown={e => {
                if (e.key === 'Enter') handleAdd();
              }}
              placeholder="Имя нового профиля (напр. Work)"
            />
            <button type="button" className="btn btn-primary btn-sm" onClick={handleAdd}>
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
                  {profile.incognito ? <Shield className="w-8 h-8" /> : <Users className="w-8 h-8" />}
                </div>
                <div className="profile-info">
                  <h4 className="profile-name">
                    {profile.name} {isCurrent ? '• Активен' : ''}
                  </h4>
                  <p className="profile-meta">
                    {profile.incognito ? 'Incognito' : 'Regular'} • {usedMb} MB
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
                    className="btn btn-primary btn-xs"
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
                    className="btn btn-primary btn-sm"
                    onClick={() => handleSwitch(profile.id)}
                  >
                    Switch
                  </button>
                )}
                {!profile.is_default && !isCurrent && (
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    onClick={() => handleDelete(profile.id)}
                  >
                    Delete
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => {
                    setEditingId(editingId === profile.id ? null : profile.id);
                    setEditHomepage(profile.settings?.homepage || 'about:newtab');
                  }}
                >
                  Edit
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};

const AdvancedSettings: React.FC<{ config: Config; updateConfig: (key: string, value: any) => void }> = ({ config, updateConfig }) => {
  return (
    <div className="settings-section">
      <h3 className="settings-section-title">Performance</h3>
      <p className="settings-section-description">Configure hardware acceleration and resource usage</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Hardware acceleration</span>
            <span className="settings-row-description">Use GPU for rendering (requires restart)</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.hardware_acceleration}
              onChange={e => updateConfig('advanced.hardware_acceleration', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">WebRTC</span>
            <span className="settings-row-description">Enable WebRTC for video calls and screen sharing</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.webrtc_enabled}
              onChange={e => updateConfig('advanced.webrtc_enabled', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Default zoom</span>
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
      </div>

      <h3 className="settings-section-title">Content Settings</h3>
      <p className="settings-section-description">Control what websites can do</p>

      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">JavaScript</span>
            <span className="settings-row-description">Allow sites to run JavaScript</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.javascript_enabled}
              onChange={e => updateConfig('advanced.javascript_enabled', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">WebAssembly</span>
            <span className="settings-row-description">Allow sites to run WebAssembly</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.wasm_enabled}
              onChange={e => updateConfig('advanced.wasm_enabled', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>
      </div>

      <h3 className="settings-section-title">About</h3>
      <div className="about-card">
        <div className="about-logo">
          <AvelloLogo size={56} />
        </div>
        <div className="about-info">
          <h4 className="about-name">Avello</h4>
          <p className="about-version">Version 0.1.0</p>
          <p className="about-description">Spatial VisionOS-inspired Browser • Rust + Tauri + Chromium</p>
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
}> = ({ config, updateConfig }) => {
  const [engineStatus, setEngineStatus] = useState<EngineRuntimeStatus | null>(null);
  const currentMode = config.advanced.performance_mode || 'optimal';
  const sleepEnabled = config.advanced.tab_sleeping_enabled ?? true;
  const sleepTimeout = config.advanced.tab_sleep_timeout_mins ?? 15;
  const maxActive = config.advanced.max_active_webviews ?? 8;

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
      badge: 'Максимум FPS',
      desc: 'Все GPU/Zero-Copy флаги Chromium, вкладки всегда активны в памяти.',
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
    <div className="settings-section">
      <h3 className="settings-section-title">Режим производительности</h3>
      <p className="settings-section-description">
        Выберите профиль работы движка Chromium и управления памятью вкладок
      </p>

      <div className="perf-mode-grid">
        {modes.map(mode => (
          <button
            key={mode.id}
            className={clsx('perf-mode-card', currentMode === mode.id && 'active')}
            onClick={() => updateConfig('advanced.performance_mode', mode.id)}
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

      <h3 className="settings-section-title" style={{ marginTop: 20 }}>
        Управление памятью и GPU
      </h3>
      <div className="settings-group">
        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Аппаратное ускорение GPU</span>
            <span className="settings-row-description">
              Аппаратная растеризация и композитинг Chromium (новые вкладки и перезапуск)
            </span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.hardware_acceleration}
              onChange={e => updateConfig('advanced.hardware_acceleration', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Автоматический сон фоновых вкладок</span>
            <span className="settings-row-description">
              Выгружает неактивные вкладки из ОЗУ (кроме закреплённых и режима «Максимальная»)
            </span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={sleepEnabled}
              disabled={currentMode === 'maximum'}
              onChange={e => updateConfig('advanced.tab_sleeping_enabled', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Время до сна вкладки: {sleepTimeout} мин</span>
            <span className="settings-row-description">Через сколько минут простоя усыплять фоновую вкладку</span>
          </div>
          <input
            type="range"
            className="slider settings-row-control"
            min={3}
            max={60}
            step={1}
            value={sleepTimeout}
            disabled={!sleepEnabled || currentMode === 'maximum'}
            onChange={e => updateConfig('advanced.tab_sleep_timeout_mins', parseInt(e.target.value, 10))}
          />
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Макс. активных вкладок в памяти: {maxActive}</span>
            <span className="settings-row-description">Лимит одновременно работающих WebView-процессов</span>
          </div>
          <input
            type="range"
            className="slider settings-row-control"
            min={2}
            max={20}
            step={1}
            value={maxActive}
            disabled={!sleepEnabled || currentMode === 'maximum'}
            onChange={e => updateConfig('advanced.max_active_webviews', parseInt(e.target.value, 10))}
          />
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Лимит ОЗУ на вкладку (V8 Heap)</span>
            <span className="settings-row-description">Выделение дополнительной памяти для тяжёлых сайтов и видео (после перезапуска)</span>
          </div>
          <select
            className="select settings-row-control"
            value={String(config.advanced.memory_limit_mb ?? 4096)}
            onChange={e => updateConfig('advanced.memory_limit_mb', parseInt(e.target.value, 10))}
          >
            <option value="0">Авто (Chromium Default)</option>
            <option value="2048">2 ГБ (Экономный)</option>
            <option value="4096">4 ГБ (Оптимальный)</option>
            <option value="8192">8 ГБ (Максимум / Тяжёлые веб-приложения)</option>
          </select>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Потоки растеризации ЦП/GPU</span>
            <span className="settings-row-description">Больше потоков — плавнее скролл и быстрее отрисовка сложных страниц</span>
          </div>
          <select
            className="select settings-row-control"
            value={String(config.advanced.raster_threads ?? 4)}
            onChange={e => updateConfig('advanced.raster_threads', parseInt(e.target.value, 10))}
          >
            <option value="2">2 потока (Тихий)</option>
            <option value="4">4 потока (Стандарт)</option>
            <option value="8">8 потоков (Максимум CPU)</option>
          </select>
        </div>

        <div className="settings-row">
          <div className="settings-row-label">
            <span className="settings-row-title">Плавная инерционная прокрутка</span>
            <span className="settings-row-description">Chromium Smooth Scrolling + плавные скроллбары Fluent</span>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={config.advanced.smooth_scrolling ?? true}
              onChange={e => updateConfig('advanced.smooth_scrolling', e.target.checked)}
            />
            <span className="switch-slider" />
          </label>
        </div>
      </div>

      <h3 className="settings-section-title" style={{ marginTop: 20 }}>
        Движок Chromium / WebView2
      </h3>
      <div className="engine-status-card">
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