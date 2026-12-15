// ============================================================================
// Extensions & Plugins Panel Component
// Includes Installed Extensions (with Open Popup/Settings), Google Chrome Web Store
// Live Parser + CRX3 Installer in VisionOS style, Avello Plugins, Browser Importer,
// and Custom Userscripts.
// ============================================================================

import React, { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Puzzle,
  FolderOpen,
  Upload,
  Sparkles,
  Download,
  Trash2,
  Code2,
  Plus,
  RefreshCw,
  CheckCircle2,
  Shield,
  Edit2,
  Store,
  Search,
  Star,
  ExternalLink,
  SlidersHorizontal,
  Play,
} from 'lucide-react';
import clsx from 'clsx';
import {
  BrowserExtensionRecord,
  BuiltinPluginCatalogEntry,
  ChromeStoreItem,
  DiscoveredBrowserExtension,
  Userscript,
} from '../types/browser';

interface ExtensionsPanelProps {
  initialSubTab?: ExtensionsSubTab;
  onCountChanged?: (count: number) => void;
  onNavigateUrl?: (url: string) => void;
  onNotify?: (message: string) => void;
}

export type ExtensionsSubTab = 'installed' | 'cws' | 'catalog' | 'browsers' | 'userscripts';

const CWS_CATEGORIES = [
  { id: 'popular', label: 'Популярные' },
  { id: 'privacy', label: 'Приватность' },
  { id: 'productivity', label: 'Продуктивность' },
  { id: 'developer', label: 'Разработка' },
  { id: 'accessibility', label: 'Темы и удобство' },
];

export const ExtensionsPanel: React.FC<ExtensionsPanelProps> = ({
  initialSubTab = 'installed',
  onCountChanged,
  onNavigateUrl,
  onNotify,
}) => {
  const [subTab, setSubTab] = useState<ExtensionsSubTab>(initialSubTab);
  const [extensions, setExtensions] = useState<BrowserExtensionRecord[]>([]);
  const [catalog, setCatalog] = useState<BuiltinPluginCatalogEntry[]>([]);
  const [externalExts, setExternalExts] = useState<DiscoveredBrowserExtension[]>([]);
  const [userscripts, setUserscripts] = useState<Userscript[]>([]);
  const [scanningExternal, setScanningExternal] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Google Chrome Web Store live parser state
  const [cwsQuery, setCwsQuery] = useState('');
  const [cwsCategory, setCwsCategory] = useState('popular');
  const [cwsItems, setCwsItems] = useState<ChromeStoreItem[]>([]);
  const [cwsLoading, setCwsLoading] = useState(false);
  const [cwsLoadedOnce, setCwsLoadedOnce] = useState(false);

  // Userscript editor state
  const [addingScript, setAddingScript] = useState(false);
  const [editingScript, setEditingScript] = useState<Userscript | null>(null);
  const [scriptName, setScriptName] = useState('');
  const [scriptMatches, setScriptMatches] = useState('*://*/*');
  const [scriptCode, setScriptCode] = useState('');

  useEffect(() => {
    setSubTab(initialSubTab);
  }, [initialSubTab]);

  const refreshAll = useCallback(async () => {
    try {
      const [exts, cat, scripts] = await Promise.all([
        invoke<BrowserExtensionRecord[]>('list_extensions'),
        invoke<BuiltinPluginCatalogEntry[]>('list_builtin_plugins'),
        invoke<Userscript[]>('list_userscripts'),
      ]);
      setExtensions(exts);
      setCatalog(cat);
      setUserscripts(scripts);
      onCountChanged?.(exts.filter(e => e.enabled).length + scripts.filter(s => s.enabled).length);
    } catch (e: any) {
      setErrorMsg(String(e || 'Не удалось загрузить расширения'));
    }
  }, [onCountChanged]);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  const loadChromeStore = useCallback(
    async (queryOverride?: string, catOverride?: string) => {
      setCwsLoading(true);
      setErrorMsg(null);
      try {
        const items = await invoke<ChromeStoreItem[]>('browse_chrome_web_store', {
          query: (queryOverride ?? cwsQuery).trim() || null,
          category: catOverride ?? cwsCategory,
        });
        setCwsItems(items);
        setCwsLoadedOnce(true);
      } catch (e: any) {
        setErrorMsg(String(e || 'Не удалось загрузить каталог Chrome Web Store'));
      } finally {
        setCwsLoading(false);
      }
    },
    [cwsQuery, cwsCategory]
  );

  useEffect(() => {
    if (subTab === 'cws' && !cwsLoadedOnce) {
      void loadChromeStore('', cwsCategory);
    }
  }, [subTab, cwsLoadedOnce, cwsCategory, loadChromeStore]);

  const scanExternal = useCallback(async () => {
    setScanningExternal(true);
    setErrorMsg(null);
    try {
      const found = await invoke<DiscoveredBrowserExtension[]>('discover_external_extensions');
      setExternalExts(found);
    } catch (e: any) {
      setErrorMsg(String(e || 'Ошибка сканирования расширений'));
    } finally {
      setScanningExternal(false);
    }
  }, []);

  useEffect(() => {
    if (subTab === 'browsers' && externalExts.length === 0) {
      void scanExternal();
    }
  }, [subTab, externalExts.length, scanExternal]);

  const handleInstallCws = async (idOrUrl: string, displayName?: string) => {
    setBusyId(`cws:${idOrUrl}`);
    setErrorMsg(null);
    try {
      const rec = await invoke<BrowserExtensionRecord>('install_chrome_web_store_extension', {
        idOrUrl,
      });
      await refreshAll();
      setCwsItems(prev =>
        prev.map(it =>
          it.id === idOrUrl || `cws:${it.id}` === rec.source
            ? { ...it, installed: true, enabled: true }
            : it
        )
      );
      onNotify?.(`Установлено из Chrome Web Store: «${displayName || rec.name}»`);
    } catch (e: any) {
      setErrorMsg(String(e || 'Не удалось скачать и установить расширение из Chrome Web Store'));
    } finally {
      setBusyId(null);
    }
  };

  const handleOpenExtPage = async (ext: BrowserExtensionRecord, kind: 'options' | 'popup') => {
    setErrorMsg(null);
    try {
      const url = await invoke<string | null>('get_extension_page_url', { id: ext.id, kind });
      if (url && onNavigateUrl) {
        onNavigateUrl(url);
        return;
      }
      if (!ext.webview2_id) {
        setErrorMsg(
          'Расширение ещё инициализируется в WebView2 — откройте любой сайт или перезагрузите вкладку, затем откройте страницу настроек через кнопку 🧩.'
        );
      } else {
        setErrorMsg('У этого расширения нет отдельной HTML-страницы настроек или popup.');
      }
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  const handlePickFolder = async () => {
    setErrorMsg(null);
    setBusyId('folder');
    try {
      const rec = await invoke<BrowserExtensionRecord | null>('pick_and_install_extension_folder');
      if (rec) {
        await refreshAll();
        onNotify?.(`Расширение «${rec.name}» установлено`);
      }
    } catch (e: any) {
      setErrorMsg(String(e || 'Не удалось установить расширение из папки'));
    } finally {
      setBusyId(null);
    }
  };

  const handleUploadArchive = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setErrorMsg(null);
    setBusyId('archive');
    try {
      const buf = new Uint8Array(await file.arrayBuffer());
      const rec = await invoke<BrowserExtensionRecord>('install_extension_archive_bytes', {
        filename: file.name,
        bytes: Array.from(buf),
      });
      await refreshAll();
      onNotify?.(`Пакет «${rec.name}» распакован и активирован`);
    } catch (err: any) {
      setErrorMsg(String(err || 'Ошибка распаковки архива .zip / .crx'));
    } finally {
      setBusyId(null);
    }
  };

  const handleToggleExtension = async (id: string, enabled: boolean) => {
    setBusyId(id);
    setErrorMsg(null);
    try {
      await invoke('toggle_extension', { id, enabled });
      await refreshAll();
      onNotify?.(enabled ? 'Расширение включено' : 'Расширение отключено');
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleRemoveExtension = async (id: string) => {
    setBusyId(id);
    setErrorMsg(null);
    try {
      await invoke('remove_extension', { id });
      await refreshAll();
      onNotify?.('Расширение удалено');
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleInstallBuiltin = async (pluginId: string) => {
    setBusyId(pluginId);
    setErrorMsg(null);
    try {
      const rec = await invoke<BrowserExtensionRecord>('install_builtin_plugin', { pluginId });
      await refreshAll();
      onNotify?.(`Плагин «${rec.name}» активирован`);
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleImportExternal = async (ext: DiscoveredBrowserExtension) => {
    const key = `${ext.browser_id}:${ext.external_id}`;
    setBusyId(key);
    setErrorMsg(null);
    try {
      const rec = await invoke<BrowserExtensionRecord>('install_extension_folder', {
        path: ext.path,
        source: ext.browser_id,
      });
      await refreshAll();
      onNotify?.(`Импортировано из ${ext.browser_name}: «${rec.name}»`);
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveUserscript = async () => {
    if (!scriptName.trim() || !scriptCode.trim()) return;
    try {
      const payload: Userscript = {
        id: editingScript?.id || '',
        name: scriptName.trim(),
        matches: scriptMatches
          .split(',')
          .map(s => s.trim())
          .filter(Boolean),
        enabled: editingScript ? editingScript.enabled : true,
        code: scriptCode,
        run_at: editingScript?.run_at || 'document-end',
        created_at: editingScript?.created_at || Date.now(),
      };
      await invoke('save_userscript', { script: payload });
      setAddingScript(false);
      setEditingScript(null);
      setScriptName('');
      setScriptMatches('*://*/*');
      setScriptCode('');
      await refreshAll();
      onNotify?.('Userscript сохранён');
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Магазин и расширения</h3>
          <p className="vision-hero-subtitle">
            Прямой парсер-магазин Google Chrome Web Store, плагины Avello, загрузка .crx / .zip и импорт из других браузеров.
          </p>
        </div>
        <div className="vision-hero-actions">
          <button
            type="button"
            className="vision-pill-btn is-primary"
            onClick={handlePickFolder}
            disabled={busyId === 'folder'}
          >
            <FolderOpen className="w-4 h-4" />
            <span>{busyId === 'folder' ? 'Выбор...' : 'Папка с manifest.json'}</span>
          </button>
          <label className="vision-pill-btn">
            <Upload className="w-4 h-4" />
            <span>{busyId === 'archive' ? 'Установка...' : 'Загрузить .zip / .crx'}</span>
            <input
              type="file"
              accept=".zip,.crx"
              onChange={handleUploadArchive}
              style={{ display: 'none' }}
            />
          </label>
        </div>
      </div>

      {/* Segmented VisionOS Tabs */}
      <div className="vision-segmented-bar" role="tablist">
        {[
          { id: 'installed' as const, label: `Установленные (${extensions.length})`, icon: <Puzzle className="w-4 h-4" /> },
          { id: 'cws' as const, label: 'Chrome Web Store', icon: <Store className="w-4 h-4" /> },
          { id: 'catalog' as const, label: 'Плагины Avello', icon: <Sparkles className="w-4 h-4" /> },
          { id: 'browsers' as const, label: 'Из браузеров', icon: <Download className="w-4 h-4" /> },
          { id: 'userscripts' as const, label: `Скрипты (${userscripts.length})`, icon: <Code2 className="w-4 h-4" /> },
        ].map(tab => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={subTab === tab.id}
            className={clsx('vision-segment-pill', subTab === tab.id && 'active')}
            onClick={() => setSubTab(tab.id)}
          >
            {tab.icon}
            <span>{tab.label}</span>
          </button>
        ))}
      </div>

      {errorMsg && (
        <div className="vision-inline-alert is-error">
          <span>{errorMsg}</span>
        </div>
      )}

      {subTab === 'installed' && (
        <div className="vision-cards-grid">
          {extensions.length === 0 ? (
            <div className="vision-empty-card">
              <Puzzle className="w-10 h-10 text-muted" />
              <h4>Нет установленных расширений</h4>
              <p>
                Откройте вкладку «Chrome Web Store», чтобы найти и установить любое расширение Google, либо загрузите `.crx` / `.zip` или папку.
              </p>
              <button
                type="button"
                className="vision-pill-btn is-primary"
                onClick={() => setSubTab('cws')}
              >
                <Store className="w-4 h-4" />
                <span>Открыть Chrome Web Store</span>
              </button>
            </div>
          ) : (
            extensions.map(ext => {
              const hasUiPage = Boolean(ext.options_page || ext.popup_page);
              return (
                <div key={ext.id} className={clsx('vision-ext-card', ext.enabled && 'is-enabled')}>
                  <div className="vision-ext-head">
                    <div className="vision-ext-icon">
                      {ext.icon_data_url ? (
                        <img src={ext.icon_data_url} alt={ext.name} />
                      ) : (
                        <Puzzle className="w-5 h-5" />
                      )}
                    </div>
                    <div className="vision-ext-meta">
                      <div className="vision-ext-title-row">
                        <span className="vision-ext-name">{ext.name}</span>
                        <span className="vision-tag-pill">v{ext.version}</span>
                        <span className="vision-tag-pill is-accent">
                          {ext.kind === 'chromium_extension' ? `MV${ext.manifest_version} WebView2` : 'Avello Plugin'}
                        </span>
                      </div>
                      <p className="vision-ext-desc">
                        {ext.description || 'Расширение браузера'}
                      </p>
                    </div>
                    <label className="vision-switch" title={ext.enabled ? 'Отключить' : 'Включить'}>
                      <input
                        type="checkbox"
                        checked={ext.enabled}
                        disabled={busyId === ext.id}
                        onChange={e => handleToggleExtension(ext.id, e.target.checked)}
                      />
                      <span className="vision-switch-track" />
                    </label>
                  </div>

                  <div className="vision-ext-footer">
                    <div className="vision-ext-perms">
                      <span className="vision-source-badge">Источник: {ext.source}</span>
                      {ext.permissions.slice(0, 3).map(p => (
                        <span key={p} className="vision-perm-chip">
                          <Shield className="w-3 h-3" /> {p}
                        </span>
                      ))}
                    </div>
                    <div className="flex items-center gap-2 flex-wrap">
                      {ext.kind === 'chromium_extension' && hasUiPage && (
                        <>
                          {ext.popup_page && (
                            <button
                              type="button"
                              className="vision-pill-btn"
                              onClick={() => handleOpenExtPage(ext, 'popup')}
                              title="Открыть интерфейс расширения"
                            >
                              <Play className="w-3.5 h-3.5" />
                              <span>Открыть</span>
                            </button>
                          )}
                          {ext.options_page && (
                            <button
                              type="button"
                              className="vision-pill-btn"
                              onClick={() => handleOpenExtPage(ext, 'options')}
                              title="Открыть страницу настроек расширения"
                            >
                              <SlidersHorizontal className="w-3.5 h-3.5" />
                              <span>Настройки</span>
                            </button>
                          )}
                        </>
                      )}
                      <button
                        type="button"
                        className="vision-icon-danger-btn"
                        disabled={busyId === ext.id}
                        onClick={() => handleRemoveExtension(ext.id)}
                        title="Удалить расширение"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  </div>
                </div>
              );
            })
          )}
        </div>
      )}

      {subTab === 'cws' && (
        <div className="vision-panel-flow">
          <div className="vision-glass-card vision-panel-flow">
            <form
              className="vision-cws-bar"
              onSubmit={e => {
                e.preventDefault();
                void loadChromeStore(cwsQuery, cwsCategory);
              }}
            >
              <div className="filter-search-wrapper flex-1" style={{ minWidth: 220 }}>
                <Search className="filter-search-icon" />
                <input
                  type="text"
                  className="input filter-search-input"
                  value={cwsQuery}
                  onChange={e => setCwsQuery(e.target.value)}
                  placeholder="Поиск в Google Chrome Web Store (напр. Dark Reader, uBlock, переводчик или ссылка/ID)..."
                />
              </div>
              <button
                type="submit"
                className="vision-pill-btn is-primary"
                disabled={cwsLoading}
              >
                <RefreshCw className={clsx('w-4 h-4', cwsLoading && 'fa-spin')} />
                <span>{cwsLoading ? 'Поиск...' : 'Найти в Google Store'}</span>
              </button>
            </form>

            <div className="vision-import-checks">
              {CWS_CATEGORIES.map(cat => (
                <button
                  key={cat.id}
                  type="button"
                  className={clsx('vision-segment-pill', !cwsQuery && cwsCategory === cat.id && 'active')}
                  onClick={() => {
                    setCwsQuery('');
                    setCwsCategory(cat.id);
                    void loadChromeStore('', cat.id);
                  }}
                >
                  <span>{cat.label}</span>
                </button>
              ))}
            </div>
          </div>

          {cwsLoading && cwsItems.length === 0 ? (
            <div className="vision-empty-card">
              <RefreshCw className="w-8 h-8 text-accent fa-spin" />
              <h4>Загрузка каталога Google Chrome Web Store...</h4>
              <p>Парсим актуальные карточки расширений и версии CRX3 напрямую в стиле VisionOS.</p>
            </div>
          ) : cwsItems.length === 0 ? (
            <div className="vision-empty-card">
              <Store className="w-10 h-10 text-muted" />
              <h4>По вашему запросу ничего не найдено</h4>
              <p>Попробуйте другой запрос или вставьте прямую ссылку вида `https://chromewebstore.google.com/detail/...`.</p>
            </div>
          ) : (
            <div className="vision-cws-grid">
              {cwsItems.map(item => {
                const isBusy = busyId === `cws:${item.id}`;
                return (
                  <div key={item.id} className={clsx('vision-cws-card', item.installed && 'is-installed')}>
                    <div className="vision-ext-head">
                      <div className="vision-ext-icon">
                        {item.icon_url ? (
                          <img src={item.icon_url} alt={item.name} />
                        ) : (
                          <Puzzle className="w-5 h-5" />
                        )}
                      </div>
                      <div className="vision-ext-meta">
                        <div className="vision-ext-title-row">
                          <span className="vision-ext-name">{item.name}</span>
                        </div>
                        <div className="vision-ext-title-row" style={{ marginTop: 3 }}>
                          {item.rating > 0 && (
                            <span className="vision-cws-stars">
                              <Star className="w-3 h-3 fill-current" /> {item.rating.toFixed(1)}
                            </span>
                          )}
                          <span className="vision-tag-pill is-accent">{item.category}</span>
                          {item.version !== 'Latest' && (
                            <span className="vision-tag-pill">v{item.version}</span>
                          )}
                        </div>
                      </div>
                    </div>

                    <p className="vision-ext-desc" style={{ flex: 1 }}>
                      {item.description || 'Расширение из каталога Google Chrome Web Store'}
                    </p>

                    <div className="vision-ext-footer">
                      <span className="vision-source-badge">{item.users_label}</span>
                      <div className="flex items-center gap-2">
                        {onNavigateUrl && (
                          <button
                            type="button"
                            className="vision-pill-btn"
                            title="Открыть страницу в Google Store"
                            onClick={() => onNavigateUrl(item.store_url)}
                          >
                            <ExternalLink className="w-3.5 h-3.5" />
                          </button>
                        )}
                        {item.installed ? (
                          <span className="vision-installed-chip">
                            <CheckCircle2 className="w-4 h-4" /> Установлено
                          </span>
                        ) : (
                          <button
                            type="button"
                            className="vision-pill-btn is-primary"
                            disabled={isBusy}
                            onClick={() => handleInstallCws(item.id, item.name)}
                          >
                            <Download className="w-3.5 h-3.5" />
                            <span>{isBusy ? 'Скачивание...' : 'Установить'}</span>
                          </button>
                        )}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {subTab === 'catalog' && (
        <div className="vision-cards-grid">
          {catalog.map(item => (
            <div key={item.id} className={clsx('vision-ext-card', item.enabled && 'is-enabled')}>
              <div className="vision-ext-head">
                <div className="vision-ext-icon is-builtin">
                  <i className={item.icon_class} aria-hidden="true" />
                </div>
                <div className="vision-ext-meta">
                  <div className="vision-ext-title-row">
                    <span className="vision-ext-name">{item.name}</span>
                    <span className="vision-tag-pill">v{item.version}</span>
                    <span className="vision-tag-pill is-accent">{item.category}</span>
                  </div>
                  <p className="vision-ext-desc">{item.description}</p>
                </div>
                {item.installed ? (
                  <div className="flex items-center gap-2">
                    <span className="vision-installed-chip">
                      <CheckCircle2 className="w-3.5 h-3.5" /> {item.enabled ? 'Активен' : 'Отключён'}
                    </span>
                    <label className="vision-switch">
                      <input
                        type="checkbox"
                        checked={item.enabled}
                        disabled={busyId === item.id}
                        onChange={e => handleToggleExtension(item.id, e.target.checked)}
                      />
                      <span className="vision-switch-track" />
                    </label>
                  </div>
                ) : (
                  <button
                    type="button"
                    className="vision-pill-btn is-primary"
                    disabled={busyId === item.id}
                    onClick={() => handleInstallBuiltin(item.id)}
                  >
                    <Plus className="w-4 h-4" />
                    <span>{busyId === item.id ? 'Установка...' : 'Установить'}</span>
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      )}

      {subTab === 'browsers' && (
        <div className="vision-panel-flow">
          <div className="vision-subbar">
            <span className="text-muted">
              Найдено расширений в Chrome, Edge, Opera, Brave, Vivaldi, Yandex: <strong>{externalExts.length}</strong>
            </span>
            <button
              type="button"
              className="vision-pill-btn"
              onClick={scanExternal}
              disabled={scanningExternal}
            >
              <RefreshCw className={clsx('w-4 h-4', scanningExternal && 'fa-spin')} />
              <span>{scanningExternal ? 'Сканирование...' : 'Обновить список'}</span>
            </button>
          </div>

          <div className="vision-cards-grid">
            {externalExts.length === 0 && !scanningExternal ? (
              <div className="vision-empty-card">
                <Download className="w-10 h-10 text-muted" />
                <h4>В других браузерах расширения не найдены</h4>
                <p>Вы можете установить любое расширение из Chrome Web Store, `.zip` / `.crx` или папки с `manifest.json`.</p>
              </div>
            ) : (
              externalExts.map(ext => {
                const key = `${ext.browser_id}:${ext.external_id}`;
                const alreadyInstalled = extensions.some(
                  installed => installed.name.toLowerCase() === ext.name.toLowerCase()
                );
                return (
                  <div key={key} className="vision-ext-card">
                    <div className="vision-ext-head">
                      <div className="vision-ext-icon">
                        {ext.icon_data_url ? (
                          <img src={ext.icon_data_url} alt={ext.name} />
                        ) : (
                          <Puzzle className="w-5 h-5" />
                        )}
                      </div>
                      <div className="vision-ext-meta">
                        <div className="vision-ext-title-row">
                          <span className="vision-ext-name">{ext.name}</span>
                          <span className="vision-tag-pill">v{ext.version}</span>
                          <span className="vision-tag-pill is-accent">
                            {ext.browser_name} ({ext.profile_name})
                          </span>
                        </div>
                        <p className="vision-ext-desc">{ext.description || ext.external_id}</p>
                      </div>
                      <button
                        type="button"
                        className={clsx('vision-pill-btn', !alreadyInstalled && 'is-primary')}
                        disabled={busyId === key}
                        onClick={() => handleImportExternal(ext)}
                      >
                        {alreadyInstalled ? (
                          <>
                            <CheckCircle2 className="w-4 h-4" />
                            <span>Установлено</span>
                          </>
                        ) : (
                          <>
                            <Download className="w-4 h-4" />
                            <span>{busyId === key ? 'Импорт...' : 'Импортировать'}</span>
                          </>
                        )}
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      {subTab === 'userscripts' && (
        <div className="vision-panel-flow">
          <div className="vision-subbar">
            <span className="text-muted">Пользовательские JS-скрипты (как Tampermonkey)</span>
            <button
              type="button"
              className="vision-pill-btn is-primary"
              onClick={() => {
                setEditingScript(null);
                setScriptName('');
                setScriptMatches('*://*/*');
                setScriptCode("console.log('Avello script active on', location.href);");
                setAddingScript(s => !s);
              }}
            >
              <Plus className="w-4 h-4" />
              <span>Добавить скрипт</span>
            </button>
          </div>

          {addingScript && (
            <div className="vision-glass-card">
              <div className="vision-form-stack">
                <input
                  type="text"
                  className="input"
                  value={scriptName}
                  onChange={e => setScriptName(e.target.value)}
                  placeholder="Название (напр. Dark GitHub)..."
                />
                <input
                  type="text"
                  className="input"
                  value={scriptMatches}
                  onChange={e => setScriptMatches(e.target.value)}
                  placeholder="URL-паттерны (*://*.github.com/*, *://*/*)"
                />
                <textarea
                  className="input"
                  rows={5}
                  value={scriptCode}
                  onChange={e => setScriptCode(e.target.value)}
                  placeholder="// JavaScript код..."
                />
                <div className="flex gap-2 justify-end">
                  <button
                    type="button"
                    className="vision-pill-btn"
                    onClick={() => {
                      setAddingScript(false);
                      setEditingScript(null);
                    }}
                  >
                    Отмена
                  </button>
                  <button
                    type="button"
                    className="vision-pill-btn is-primary"
                    onClick={handleSaveUserscript}
                  >
                    Сохранить
                  </button>
                </div>
              </div>
            </div>
          )}

          <div className="vision-cards-grid">
            {userscripts.map(sc => (
              <div key={sc.id} className={clsx('vision-ext-card', sc.enabled && 'is-enabled')}>
                <div className="vision-ext-head">
                  <div className="vision-ext-icon is-builtin">
                    <Code2 className="w-5 h-5" />
                  </div>
                  <div className="vision-ext-meta">
                    <div className="vision-ext-title-row">
                      <span className="vision-ext-name">{sc.name}</span>
                      <span className="vision-tag-pill">{sc.run_at}</span>
                    </div>
                    <p className="vision-ext-desc">{sc.matches.join(', ')}</p>
                  </div>
                  <label className="vision-switch">
                    <input
                      type="checkbox"
                      checked={sc.enabled}
                      onChange={async e => {
                        await invoke('toggle_userscript', { id: sc.id, enabled: e.target.checked });
                        await refreshAll();
                      }}
                    />
                    <span className="vision-switch-track" />
                  </label>
                </div>
                <div className="vision-ext-footer">
                  <span className="vision-source-badge">{sc.code.length} симв. JS</span>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      className="vision-pill-btn"
                      onClick={() => {
                        setEditingScript(sc);
                        setScriptName(sc.name);
                        setScriptMatches(sc.matches.join(', '));
                        setScriptCode(sc.code);
                        setAddingScript(true);
                      }}
                    >
                      <Edit2 className="w-3.5 h-3.5" />
                      <span>Изменить</span>
                    </button>
                    <button
                      type="button"
                      className="vision-icon-danger-btn"
                      onClick={async () => {
                        await invoke('delete_userscript', { id: sc.id });
                        await refreshAll();
                      }}
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

export default ExtensionsPanel;
