// ============================================================================
// Import / Export & DPAPI Password Vault Panel
// One-click import from Chrome, Edge, Opera, Opera GX, Firefox, Brave, Vivaldi,
// Yandex + CSV/HTML/Full-Backup import & export + encrypted Password Manager.
// ============================================================================

import React, { useCallback, useEffect, useState } from 'react';
import { speedDialKey } from '../hooks/useLibrary';
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowLeftRight,
  KeyRound,
  Download,
  Upload,
  RefreshCw,
  Eye,
  EyeOff,
  Copy,
  Trash2,
  Plus,
  CheckCircle2,
  AlertTriangle,
  Globe,
  Bookmark,
  History,
  Puzzle,
  FileSpreadsheet,
  Archive,
} from 'lucide-react';
import clsx from 'clsx';
import {
  BookmarkItem,
  BrowserImportResult,
  DetectedBrowserProfile,
  HistoryEntry,
  ImportedBookmark,
  ImportedHistoryEntry,
  SavedPasswordEntry,
  Workspace,
} from '../types/browser';

interface ImportExportPanelProps {
  bookmarks: BookmarkItem[];
  history: HistoryEntry[];
  workspaces: Workspace[];
  onImportBookmarks: (items: ImportedBookmark[]) => number;
  onImportHistory: (items: ImportedHistoryEntry[]) => number;
  onRestoreBackup?: (payload: {
    bookmarks?: BookmarkItem[] | null;
    history?: HistoryEntry[] | null;
    speed_dial?: unknown;
    workspaces?: Workspace[] | null;
  }) => void;
  onReloadConfig?: () => Promise<void>;
  onPasswordsCountChanged?: (count: number) => void;
  onExtensionsChanged?: () => void;
  onNotify?: (message: string) => void;
}

type ImportSubTab = 'browsers' | 'passwords' | 'backup';

const BROWSER_BADGE_MAP: Record<string, { icon: string; color: string }> = {
  chrome: { icon: 'fa-brands fa-chrome', color: '#4285f4' },
  edge: { icon: 'fa-brands fa-edge', color: '#0078d7' },
  opera: { icon: 'fa-brands fa-opera', color: '#ff1b2d' },
  opera_gx: { icon: 'fa-brands fa-opera', color: '#fa1e4e' },
  firefox: { icon: 'fa-brands fa-firefox-browser', color: '#ff7139' },
  brave: { icon: 'fa-solid fa-shield-cat', color: '#fb542b' },
  vivaldi: { icon: 'fa-solid fa-compass', color: '#ef3939' },
  yandex: { icon: 'fa-brands fa-yandex', color: '#fc3f1d' },
};

function downloadTextFile(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

export const ImportExportPanel: React.FC<ImportExportPanelProps> = ({
  bookmarks,
  history,
  workspaces,
  onImportBookmarks,
  onImportHistory,
  onRestoreBackup,
  onReloadConfig,
  onPasswordsCountChanged,
  onExtensionsChanged,
  onNotify,
}) => {
  const [subTab, setSubTab] = useState<ImportSubTab>('browsers');
  const [browsers, setBrowsers] = useState<DetectedBrowserProfile[]>([]);
  const [scanning, setScanning] = useState(false);
  const [importingId, setImportingId] = useState<string | null>(null);
  const [lastResult, setLastResult] = useState<BrowserImportResult | null>(null);
  const [statusBanner, setStatusBanner] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [optPasswords, setOptPasswords] = useState(true);
  const [optBookmarks, setOptBookmarks] = useState(true);
  const [optHistory, setOptHistory] = useState(true);
  const [optExtensions, setOptExtensions] = useState(false);

  // Vault state
  const [passwords, setPasswords] = useState<SavedPasswordEntry[]>([]);
  const [pwQuery, setPwQuery] = useState('');
  const [revealedIds, setRevealedIds] = useState<Record<string, boolean>>({});
  const [addingPw, setAddingPw] = useState(false);
  const [newUrl, setNewUrl] = useState('');
  const [newName, setNewName] = useState('');
  const [newUser, setNewUser] = useState('');
  const [newPass, setNewPass] = useState('');

  const refreshVault = useCallback(async () => {
    try {
      const list = await invoke<SavedPasswordEntry[]>('list_saved_passwords');
      setPasswords(list);
      onPasswordsCountChanged?.(list.length);
    } catch {
      // ignore
    }
  }, [onPasswordsCountChanged]);

  const scanBrowsers = useCallback(async () => {
    setScanning(true);
    setErrorMsg(null);
    try {
      const list = await invoke<DetectedBrowserProfile[]>('detect_installed_browsers');
      setBrowsers(list);
    } catch (e: any) {
      setErrorMsg(String(e || 'Не удалось просканировать браузеры'));
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    scanBrowsers();
    refreshVault();
  }, [scanBrowsers, refreshVault]);

  const handleImportProfile = async (prof: DetectedBrowserProfile) => {
    setImportingId(prof.id);
    setErrorMsg(null);
    setStatusBanner(null);
    try {
      const res = await invoke<BrowserImportResult>('import_browser_data', {
        options: {
          profile_id: prof.id,
          import_bookmarks: optBookmarks,
          import_history: optHistory,
          import_passwords: optPasswords,
          import_extensions: optExtensions,
        },
      });
      const addedBm = optBookmarks ? onImportBookmarks(res.bookmarks) : 0;
      const addedHist = optHistory ? onImportHistory(res.history) : 0;
      setLastResult({
        ...res,
        bookmarks: res.bookmarks.slice(0, addedBm),
        history: res.history.slice(0, addedHist),
      });
      await refreshVault();
      if (res.extensions_imported > 0) {
        onExtensionsChanged?.();
      }
      onNotify?.(`Импорт из ${prof.browser_name} завершён`);
    } catch (e: any) {
      setErrorMsg(String(e || 'Ошибка импорта данных'));
    } finally {
      setImportingId(null);
    }
  };

  const handleImportCsvPasswords = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setErrorMsg(null);
    try {
      const text = await file.text();
      const res = await invoke<{ added: number; skipped: number }>('import_passwords_csv', {
        csvText: text,
        sourceBrowser: 'csv',
      });
      await refreshVault();
      setStatusBanner(`Импортировано паролей из CSV: ${res.added} (пропущено дублей: ${res.skipped})`);
      onNotify?.(`Импортировано ${res.added} паролей из CSV`);
    } catch (err: any) {
      setErrorMsg(String(err || 'Ошибка чтения CSV файла'));
    }
  };

  const handleImportHtmlBookmarks = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setErrorMsg(null);
    try {
      const html = await file.text();
      const parsed = await invoke<ImportedBookmark[]>('import_bookmarks_html_text', { html });
      const added = onImportBookmarks(parsed);
      setStatusBanner(`Импортировано закладок из HTML: ${added} (найдено в файле: ${parsed.length})`);
      onNotify?.(`Добавлено ${added} закладок`);
    } catch (err: any) {
      setErrorMsg(String(err || 'Ошибка импорта HTML закладок'));
    }
  };

  const handleExportCsvPasswords = async () => {
    try {
      const csv = await invoke<string>('export_passwords_csv');
      downloadTextFile(`avello-passwords-${Date.now()}.csv`, csv, 'text/csv;charset=utf-8');
      onNotify?.('Пароли экспортированы в CSV');
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  const handleExportHtmlBookmarks = async () => {
    try {
      const payload: ImportedBookmark[] = bookmarks
        .filter(b => b.url)
        .map(b => ({
          title: b.title,
          url: b.url,
          created_at: b.created_at || Date.now(),
        }));
      const html = await invoke<string>('export_bookmarks_html_text', { bookmarks: payload });
      downloadTextFile(`avello-bookmarks-${Date.now()}.html`, html, 'text/html;charset=utf-8');
      onNotify?.('Закладки экспортированы в HTML');
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  const handleExportFullBackup = async () => {
    try {
      let speedDial: unknown = [];
      try {
        const raw = localStorage.getItem(speedDialKey());
        if (raw) speedDial = JSON.parse(raw);
      } catch {
        speedDial = [];
      }
      const json = await invoke<string>('export_full_avello_backup', {
        bookmarks,
        history,
        speedDial,
        workspaces,
      });
      downloadTextFile(`avello-full-backup-${Date.now()}.json`, json, 'application/json');
      onNotify?.('Полный бэкап Avello сохранён');
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  const handleImportFullBackup = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setErrorMsg(null);
    try {
      const jsonText = await file.text();
      const res = await invoke<{
        passwords_added: number;
        userscripts_added: number;
        extensions_added?: number;
        bookmarks?: BookmarkItem[] | null;
        history?: HistoryEntry[] | null;
        speed_dial?: unknown;
        workspaces?: Workspace[] | null;
      }>('import_full_avello_backup', { jsonText });

      onRestoreBackup?.(res);
      await refreshVault();
      onExtensionsChanged?.();
      await onReloadConfig?.();
      setStatusBanner(
        `Бэкап восстановлен: паролей +${res.passwords_added}, расширений +${res.extensions_added ?? 0}, скриптов +${res.userscripts_added}`
      );
      onNotify?.(`Бэкап восстановлен (паролей +${res.passwords_added})`);
    } catch (err: any) {
      setErrorMsg(String(err || 'Ошибка восстановления бэкапа'));
    }
  };

  const handleSaveNewPassword = async () => {
    if (!newUrl.trim() || !newPass.trim()) return;
    try {
      const normalized = newUrl.trim().includes('://') ? newUrl.trim() : `https://${newUrl.trim()}`;
      await invoke('save_password_entry', {
        entry: {
          id: '',
          origin_url: normalized,
          name: newName.trim(),
          username: newUser.trim(),
          password: newPass,
          note: '',
          source_browser: 'avello',
          created_at: Date.now(),
          updated_at: Date.now(),
        },
      });
      setNewUrl('');
      setNewName('');
      setNewUser('');
      setNewPass('');
      setAddingPw(false);
      await refreshVault();
      onNotify?.('Пароль сохранён в DPAPI-хранилище');
    } catch (e: any) {
      setErrorMsg(String(e));
    }
  };

  const filteredPasswords = passwords.filter(p => {
    const q = pwQuery.toLowerCase();
    return (
      p.name.toLowerCase().includes(q) ||
      p.origin_url.toLowerCase().includes(q) ||
      p.username.toLowerCase().includes(q)
    );
  });

  return (
    <div className="settings-section vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Импорт, экспорт и пароли</h3>
          <p className="vision-hero-subtitle">
            Переносите пароли, закладки, историю и расширения из Chrome, Edge, Opera, Firefox, Brave, Vivaldi, Yandex и сохраняйте бэкапы.
          </p>
        </div>
        <div className="vision-hero-actions">
          <button
            type="button"
            className="vision-pill-btn"
            onClick={scanBrowsers}
            disabled={scanning}
          >
            <RefreshCw className={clsx('w-4 h-4', scanning && 'fa-spin')} />
            <span>{scanning ? 'Поиск...' : 'Найти браузеры'}</span>
          </button>
        </div>
      </div>

      {/* Sub-navigation */}
      <div className="vision-segmented-bar" role="tablist">
        {[
          { id: 'browsers' as const, label: `Браузеры (${browsers.length})`, icon: <ArrowLeftRight className="w-4 h-4" /> },
          { id: 'passwords' as const, label: `Пароли (${passwords.length})`, icon: <KeyRound className="w-4 h-4" /> },
          { id: 'backup' as const, label: 'Экспорт и бэкап', icon: <Archive className="w-4 h-4" /> },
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
          <AlertTriangle className="w-4 h-4" />
          <span>{errorMsg}</span>
        </div>
      )}

      {statusBanner && (
        <div className="vision-inline-alert is-success">
          <CheckCircle2 className="w-4 h-4" />
          <span>{statusBanner}</span>
        </div>
      )}

      {subTab === 'browsers' && (
        <div className="vision-panel-flow">
          {/* Categories toggles */}
          <div className="vision-glass-card">
            <div className="vision-import-checks">
              <label className="vision-check-chip">
                <input type="checkbox" checked={optPasswords} onChange={e => setOptPasswords(e.target.checked)} />
                <KeyRound className="w-4 h-4" />
                <span>Пароли</span>
              </label>
              <label className="vision-check-chip">
                <input type="checkbox" checked={optBookmarks} onChange={e => setOptBookmarks(e.target.checked)} />
                <Bookmark className="w-4 h-4" />
                <span>Закладки</span>
              </label>
              <label className="vision-check-chip">
                <input type="checkbox" checked={optHistory} onChange={e => setOptHistory(e.target.checked)} />
                <History className="w-4 h-4" />
                <span>История</span>
              </label>
              <label className="vision-check-chip">
                <input type="checkbox" checked={optExtensions} onChange={e => setOptExtensions(e.target.checked)} />
                <Puzzle className="w-4 h-4" />
                <span>Расширения</span>
              </label>
            </div>
          </div>

          {/* Detected browser profiles */}
          <div className="vision-cards-grid">
            {browsers.length === 0 && !scanning ? (
              <div className="vision-empty-card">
                <Globe className="w-10 h-10 text-muted" />
                <h4>Установленные профили других браузеров не найдены</h4>
                <p>Вы всегда можете импортировать данные через стандартные файлы CSV (пароли) и HTML (закладки) ниже.</p>
              </div>
            ) : (
              browsers.map(prof => {
                const badge = BROWSER_BADGE_MAP[prof.browser_id] || {
                  icon: 'fa-solid fa-globe',
                  color: '#a855f7',
                };
                return (
                  <div key={prof.id} className="vision-ext-card">
                    <div className="vision-ext-head">
                      <div
                        className="vision-ext-icon"
                        style={{
                          background: `linear-gradient(135deg, ${badge.color}33, rgba(255,255,255,0.08))`,
                          borderColor: `${badge.color}66`,
                        }}
                      >
                        <i className={badge.icon} style={{ color: badge.color, fontSize: '1.1rem' }} />
                      </div>
                      <div className="vision-ext-meta">
                        <div className="vision-ext-title-row">
                          <span className="vision-ext-name">{prof.browser_name}</span>
                          <span className="vision-tag-pill is-accent">{prof.profile_name}</span>
                        </div>
                        <div className="vision-browser-counts">
                          <span>Закладки: <strong>{prof.estimated_bookmarks}</strong></span>
                          <span>История: <strong>{prof.estimated_history}</strong></span>
                          <span>Пароли: <strong>{prof.estimated_passwords}</strong></span>
                          {prof.has_extensions && (
                            <span>Расширения: <strong>{prof.estimated_extensions}</strong></span>
                          )}
                        </div>
                      </div>
                      <button
                        type="button"
                        className="vision-pill-btn is-primary"
                        disabled={importingId === prof.id}
                        onClick={() => handleImportProfile(prof)}
                      >
                        <Download className="w-4 h-4" />
                        <span>{importingId === prof.id ? 'Импорт...' : 'Импортировать'}</span>
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>

          {lastResult && (
            <div className="vision-glass-card">
              <h4 className="vision-card-title">
                <CheckCircle2 className="w-4 h-4 text-success" />
                Результат импорта из {lastResult.browser_name} ({lastResult.profile_name})
              </h4>
              <div className="vision-browser-counts" style={{ marginTop: 8 }}>
                <span>Новых закладок: <strong>{lastResult.bookmarks.length}</strong></span>
                <span>Новых записей истории: <strong>{lastResult.history.length}</strong></span>
                <span>Импортировано паролей: <strong>{lastResult.passwords_imported}</strong></span>
                {lastResult.extensions_imported > 0 && (
                  <span>Расширений: <strong>{lastResult.extensions_imported}</strong></span>
                )}
              </div>
              {lastResult.warnings.length > 0 && (
                <div className="vision-warnings-list">
                  {lastResult.warnings.map((w, i) => (
                    <p key={i} className="vision-warning-note">{w}</p>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* Direct CSV / HTML import */}
          <div className="vision-glass-card">
            <h4 className="vision-card-title">Импорт из файлов (Chrome / Opera / Firefox / Edge CSV &amp; HTML)</h4>
            <div className="vision-hero-actions" style={{ marginTop: 10 }}>
              <label className="vision-pill-btn">
                <FileSpreadsheet className="w-4 h-4" />
                <span>Импорт паролей (.csv)</span>
                <input
                  type="file"
                  accept=".csv,text/csv"
                  onChange={handleImportCsvPasswords}
                  style={{ display: 'none' }}
                />
              </label>
              <label className="vision-pill-btn">
                <Upload className="w-4 h-4" />
                <span>Импорт закладок (.html)</span>
                <input
                  type="file"
                  accept=".html,.htm"
                  onChange={handleImportHtmlBookmarks}
                  style={{ display: 'none' }}
                />
              </label>
            </div>
          </div>
        </div>
      )}

      {subTab === 'passwords' && (
        <div className="vision-panel-flow">
          <div className="vision-subbar">
            <input
              type="text"
              className="input"
              style={{ maxWidth: 320 }}
              placeholder="Поиск сайта или логина..."
              value={pwQuery}
              onChange={e => setPwQuery(e.target.value)}
            />
            <div className="flex gap-2">
              <button
                type="button"
                className="vision-pill-btn is-primary"
                onClick={() => setAddingPw(v => !v)}
              >
                <Plus className="w-4 h-4" />
                <span>Добавить пароль</span>
              </button>
              <button
                type="button"
                className="vision-pill-btn"
                onClick={handleExportCsvPasswords}
                disabled={passwords.length === 0}
              >
                <Download className="w-4 h-4" />
                <span>Экспорт CSV</span>
              </button>
            </div>
          </div>

          {addingPw && (
            <div className="vision-glass-card">
              <div className="vision-form-grid">
                <input
                  type="text"
                  className="input"
                  placeholder="URL сайта (https://github.com)"
                  value={newUrl}
                  onChange={e => setNewUrl(e.target.value)}
                />
                <input
                  type="text"
                  className="input"
                  placeholder="Название (необязательно)"
                  value={newName}
                  onChange={e => setNewName(e.target.value)}
                />
                <input
                  type="text"
                  className="input"
                  placeholder="Логин / Email"
                  value={newUser}
                  onChange={e => setNewUser(e.target.value)}
                />
                <input
                  type="password"
                  className="input"
                  placeholder="Пароль"
                  value={newPass}
                  onChange={e => setNewPass(e.target.value)}
                />
              </div>
              <div className="flex gap-2 justify-end" style={{ marginTop: 10 }}>
                <button type="button" className="vision-pill-btn" onClick={() => setAddingPw(false)}>
                  Отмена
                </button>
                <button type="button" className="vision-pill-btn is-primary" onClick={handleSaveNewPassword}>
                  Сохранить в Vault
                </button>
              </div>
            </div>
          )}

          <div className="vision-cards-grid">
            {filteredPasswords.length === 0 ? (
              <div className="vision-empty-card">
                <KeyRound className="w-10 h-10 text-muted" />
                <h4>Хранилище паролей пусто</h4>
                <p>Пароли шифруются через Windows DPAPI. Импортируйте их из другого браузера, CSV-файла или добавьте вручную.</p>
              </div>
            ) : (
              filteredPasswords.map(entry => {
                const shown = Boolean(revealedIds[entry.id]);
                return (
                  <div key={entry.id} className="vision-ext-card">
                    <div className="vision-ext-head">
                      <div className="vision-ext-icon is-builtin">
                        <KeyRound className="w-4 h-4" />
                      </div>
                      <div className="vision-ext-meta">
                        <div className="vision-ext-title-row">
                          <span className="vision-ext-name">{entry.name || entry.origin_url}</span>
                          <span className="vision-tag-pill is-accent">{entry.source_browser}</span>
                        </div>
                        <p className="vision-ext-desc">
                          {entry.username || '—'} • {shown ? entry.password : '••••••••••••'}
                        </p>
                      </div>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          className="vision-pill-btn"
                          onClick={() => setRevealedIds(prev => ({ ...prev, [entry.id]: !shown }))}
                          title={shown ? 'Скрыть' : 'Показать пароль'}
                        >
                          {shown ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                        </button>
                        <button
                          type="button"
                          className="vision-pill-btn"
                          onClick={() => {
                            navigator.clipboard.writeText(entry.password);
                            onNotify?.('Пароль скопирован');
                          }}
                          title="Копировать пароль"
                        >
                          <Copy className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          className="vision-icon-danger-btn"
                          onClick={async () => {
                            await invoke('delete_password_entry', { id: entry.id });
                            await refreshVault();
                          }}
                          title="Удалить запись"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      {subTab === 'backup' && (
        <div className="vision-cards-grid">
          <div className="vision-ext-card">
            <div className="vision-ext-head">
              <div className="vision-ext-icon is-builtin">
                <FileSpreadsheet className="w-5 h-5" />
              </div>
              <div className="vision-ext-meta">
                <span className="vision-ext-name">Экспорт паролей (CSV)</span>
                <p className="vision-ext-desc">
                  Стандартный формат для импорта в Google Chrome, Edge, Opera, Firefox и менеджеры паролей.
                </p>
              </div>
              <button type="button" className="vision-pill-btn is-primary" onClick={handleExportCsvPasswords}>
                <Download className="w-4 h-4" />
                <span>Скачать CSV</span>
              </button>
            </div>
          </div>

          <div className="vision-ext-card">
            <div className="vision-ext-head">
              <div className="vision-ext-icon is-builtin">
                <Bookmark className="w-5 h-5" />
              </div>
              <div className="vision-ext-meta">
                <span className="vision-ext-name">Экспорт закладок (HTML)</span>
                <p className="vision-ext-desc">
                  Универсальный Netscape Bookmarks HTML ({bookmarks.length} закладок).
                </p>
              </div>
              <button type="button" className="vision-pill-btn is-primary" onClick={handleExportHtmlBookmarks}>
                <Download className="w-4 h-4" />
                <span>Скачать HTML</span>
              </button>
            </div>
          </div>

          <div className="vision-ext-card">
            <div className="vision-ext-head">
              <div className="vision-ext-icon is-builtin">
                <Archive className="w-5 h-5" />
              </div>
              <div className="vision-ext-meta">
                <span className="vision-ext-name">Полный бэкап всех данных Avello (.json)</span>
                <p className="vision-ext-desc">
                  Настройки, темы, пароли ({passwords.length}), закладки ({bookmarks.length}), история ({history.length}), пространства, расширения и скрипты.
                </p>
              </div>
              <div className="flex gap-2">
                <button type="button" className="vision-pill-btn is-primary" onClick={handleExportFullBackup}>
                  <Download className="w-4 h-4" />
                  <span>Экспорт</span>
                </button>
                <label className="vision-pill-btn">
                  <Upload className="w-4 h-4" />
                  <span>Восстановить</span>
                  <input
                    type="file"
                    accept=".json"
                    onChange={handleImportFullBackup}
                    style={{ display: 'none' }}
                  />
                </label>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export default ImportExportPanel;
