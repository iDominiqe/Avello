// ============================================================================
// PrivacySettings Component — Adaptive VisionOS Spatial Glass Panel
// ============================================================================

import React, { useState, useEffect, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import {
  Shield,
  ShieldOff,
  Eye,
  EyeOff,
  Download,
  Upload,
  Trash2,
  RefreshCw,
  CheckCircle,
  XCircle,
  AlertTriangle,
  ExternalLink,
  HelpCircle,
  Activity,
  ToggleLeft,
  ToggleRight,
  KeyRound,
  Lock,
} from 'lucide-react';
import clsx from 'clsx';
import {
  ConsentStatus,
  InspectorEntry,
  InspectorPurpose,
  InspectorStatus,
  AuditLog,
} from '../types/browser';
import './PrivacySettings.scss';

type PrivacySubTab = 'shields' | 'telemetry' | 'inspector' | 'data';

interface PrivacySettingsProps {
  autofillPasswords?: boolean;
  onToggleAutofill?: (enabled: boolean) => void;
  onPasswordsRestored?: () => void;
  onRestoreBackup?: (payload: any) => void;
  onReloadConfig?: () => Promise<void>;
  onNotify?: (msg: string) => void;
}

interface FilterState {
  status: InspectorStatus | 'all';
  purpose: InspectorPurpose | 'all';
  search: string;
}

const formatTimestamp = (ts: number): string => {
  const date = new Date(ts);
  return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
};

const formatDate = (ts: number): string => {
  const date = new Date(ts);
  return date.toLocaleDateString([], { year: 'numeric', month: 'short', day: 'numeric' });
};

const purposeLabel = (purpose: InspectorPurpose): string => {
  const labels: Record<InspectorPurpose, string> = {
    telemetry: 'Телеметрия',
    crash_report: 'Отчёт о сбое',
    update_check: 'Проверка обновлений',
    extension_update: 'Обновление расширений',
    safe_browsing: 'Безопасный просмотр',
    certificate_transparency: 'Certificate Transparency',
    ocsp: 'Проверка сертификата (OCSP)',
    doh: 'DNS over HTTPS',
    ntp: 'Новая вкладка',
    favicon: 'Favicon (с домена)',
    other: 'Прочее',
  };
  return labels[purpose] || purpose;
};

const statusColor = (status: InspectorStatus): string => {
  switch (status) {
    case 'allowed':
      return '#10b981';
    case 'blocked':
      return '#ef4444';
    case 'redacted':
      return '#f59e0b';
    default:
      return '#94a3b8';
  }
};

export const PrivacySettings: React.FC<PrivacySettingsProps> = ({
  autofillPasswords = true,
  onToggleAutofill,
  onPasswordsRestored,
  onRestoreBackup,
  onReloadConfig,
  onNotify,
}) => {
  const [subTab, setSubTab] = useState<PrivacySubTab>('shields');
  const [status, setStatus] = useState<ConsentStatus | null>(null);
  const [entries, setEntries] = useState<InspectorEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [showPolicy, setShowPolicy] = useState(false);
  const [confirmWipe, setConfirmWipe] = useState(false);
  const [showConsentDialog, setShowConsentDialog] = useState(false);
  const [customRulesText, setCustomRulesText] = useState('');
  const [filter, setFilter] = useState<FilterState>({
    status: 'all',
    purpose: 'all',
    search: '',
  });
  const unlistenRef = useRef<UnlistenFn | null>(null);

  const loadData = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [consentStatus, inspectorEntries, customRules] = await Promise.all([
        invoke<ConsentStatus>('get_consent_status'),
        invoke<InspectorEntry[]>('get_inspector_logs', { limit: 250 }),
        invoke<string[]>('get_adblock_rules').catch(() => []),
      ]);
      setStatus(consentStatus);
      setEntries(inspectorEntries);
      setCustomRulesText(customRules.join('\n'));
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось загрузить настройки приватности');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadData();
    listen<InspectorEntry>('inspector-entry', event => {
      setEntries(prev => [event.payload, ...prev.slice(0, 499)]);
    })
      .then(un => {
        unlistenRef.current = un;
      })
      .catch(() => {});

    return () => {
      if (unlistenRef.current) unlistenRef.current();
    };
  }, [loadData]);

  const handleEnableTelemetry = async (consent: boolean) => {
    setSaving(true);
    setError(null);
    try {
      if (consent) {
        await invoke<boolean>('enable_telemetry', { consent: true });
      } else {
        await invoke('disable_telemetry');
      }
      setStatus(await invoke<ConsentStatus>('get_consent_status'));
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось обновить настройку телеметрии');
    } finally {
      setSaving(false);
    }
  };

  const handleToggleCrashReports = async () => {
    if (!status) return;
    setSaving(true);
    try {
      if (status.crash_reports_enabled) {
        await invoke('disable_crash_reports');
      } else {
        await invoke<boolean>('enable_crash_reports');
      }
      setStatus(await invoke<ConsentStatus>('get_consent_status'));
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Ошибка обновления отчётов о сбоях');
    } finally {
      setSaving(false);
    }
  };

  const handleSaveCustomRules = async () => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const rules = customRulesText
        .split('\n')
        .map(s => s.trim())
        .filter(Boolean);
      const count = await invoke<number>('set_adblock_rules', { rules });
      setNotice(`Сохранено правил фильтрации: ${count}`);
      onNotify?.(`Правила AdBlock сохранены (${count})`);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось сохранить правила AdBlock');
    } finally {
      setSaving(false);
    }
  };

  const handleClearLogs = async () => {
    await invoke('clear_inspector_logs');
    setEntries([]);
  };

  const handleExportAuditLog = async () => {
    try {
      const auditLog = await invoke<AuditLog>('export_audit_log');
      const blob = new Blob([JSON.stringify(auditLog, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `avello-audit-log-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось экспортировать журнал');
    }
  };

  const handleDownloadMyData = async () => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const jsonBundle = await invoke<string>('export_privacy_bundle');
      const blob = new Blob([jsonBundle], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `avello-data-export-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
      setNotice('Экспорт данных (включая пароли и настройки) сохранён');
      onNotify?.('Данные с паролями экспортированы');
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось экспортировать данные');
    } finally {
      setSaving(false);
    }
  };

  const handleImportMyData = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const jsonText = await file.text();
      const res = await invoke<{
        passwords_added: number;
        userscripts_added: number;
        extensions_added?: number;
        bookmarks?: unknown;
        history?: unknown;
        speed_dial?: unknown;
        workspaces?: unknown;
      }>('import_full_avello_backup', { jsonText });
      onRestoreBackup?.(res);
      onPasswordsRestored?.();
      await onReloadConfig?.();
      setNotice(
        `Данные восстановлены: паролей +${res.passwords_added}, расширений +${res.extensions_added ?? 0}, скриптов +${res.userscripts_added}`
      );
      onNotify?.(`Восстановлено паролей: +${res.passwords_added}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Ошибка импорта файла данных');
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteAllData = async () => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      await invoke('clear_all_browsing_data');
      setEntries([]);
      setConfirmWipe(false);
      setNotice('Куки, кэш WebView2, история и сессия удалены.');
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Не удалось очистить данные');
    } finally {
      setSaving(false);
    }
  };

  const filteredEntries = entries.filter(entry => {
    if (filter.status !== 'all' && entry.status !== filter.status) return false;
    if (filter.purpose !== 'all' && entry.purpose !== filter.purpose) return false;
    if (filter.search) {
      const s = filter.search.toLowerCase();
      return entry.target.toLowerCase().includes(s) || entry.reason.toLowerCase().includes(s);
    }
    return true;
  });

  const counts = entries.reduce(
    (acc, entry) => {
      acc[entry.status]++;
      return acc;
    },
    { allowed: 0, blocked: 0, redacted: 0, failed: 0 }
  );

  return (
    <div className="privacy-settings vision-panel-flow">
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Приватность и защита</h3>
          <p className="vision-hero-subtitle">
            Щиты трекеров, правила AdBlock, автозаполнение паролей и полный контроль сетевых запросов.
          </p>
        </div>
        <div className="vision-hero-actions">
          <button type="button" className="vision-pill-btn" onClick={loadData} disabled={loading}>
            <RefreshCw className={clsx('w-4 h-4', loading && 'fa-spin')} />
            <span>Обновить</span>
          </button>
        </div>
      </div>

      {/* Adaptive VisionOS Segmented Pills */}
      <div className="vision-segmented-bar" role="tablist">
        {[
          { id: 'shields' as const, label: 'Щиты и пароли', icon: <Shield className="w-4 h-4" /> },
          { id: 'telemetry' as const, label: 'Телеметрия', icon: <Activity className="w-4 h-4" /> },
          { id: 'inspector' as const, label: `Инспектор (${entries.length})`, icon: <Eye className="w-4 h-4" /> },
          { id: 'data' as const, label: 'Мои данные', icon: <Lock className="w-4 h-4" /> },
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

      {notice && (
        <div className="vision-inline-alert is-success" role="status">
          <CheckCircle className="w-4 h-4 flex-shrink-0" />
          <span className="flex-1">{notice}</span>
        </div>
      )}

      {error && (
        <div className="vision-inline-alert is-error" role="alert">
          <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          <span className="flex-1">{error}</span>
        </div>
      )}

      {subTab === 'shields' && (
        <div className="vision-panel-flow">
          <div className="vision-glass-card">
            <h4 className="vision-card-title">
              <KeyRound className="w-4 h-4 text-accent" />
              <span>Пароли и автозаполнение на сайтах</span>
            </h4>
            <div className="settings-group" style={{ marginTop: 8 }}>
              <div className="settings-row">
                <div className="settings-row-label">
                  <span className="settings-row-title">Автозаполнение логинов и паролей</span>
                  <span className="settings-row-description">
                    Автоматически предлагает и подставляет сохранённые или импортированные пароли из DPAPI-хранилища (не работает в Инкогнито)
                  </span>
                </div>
                <div className="settings-row-control">
                  <label className="vision-switch">
                    <input
                      type="checkbox"
                      checked={autofillPasswords}
                      onChange={e => onToggleAutofill?.(e.target.checked)}
                    />
                    <span className="vision-switch-track" />
                  </label>
                </div>
              </div>
            </div>
          </div>

          <div className="vision-glass-card">
            <div className="privacy-section-header">
              <div>
                <h4 className="privacy-section-title">
                  <ShieldOff className="w-4 h-4 text-accent" />
                  <span>Встроенная защита Avello</span>
                </h4>
                <p className="privacy-section-description">
                  Работает локально на устройстве внутри WebView2 без отправки данных на внешние серверы.
                </p>
              </div>
            </div>

            <div className="privacy-protections-grid" style={{ marginTop: 12 }}>
              {[
                { icon: Shield, title: 'Блокировка трекеров', desc: 'Останавливает известные рекламные и трекинговые скрипты' },
                { icon: ShieldOff, title: 'Защита от фингерпринтинга', desc: 'Снижает точность уникального отпечатка браузера' },
                { icon: EyeOff, title: 'Блокировка 3rd-party cookies', desc: 'Изолирует сторонние cookie от других доменов' },
                { icon: ExternalLink, title: 'HTTPS Upgrade', desc: 'Автоматически переключает переходы на защищённый HTTPS' },
              ].map((item, idx) => (
                <div key={idx} className="privacy-protection-tile">
                  <item.icon className="w-5 h-5 text-accent flex-shrink-0 mt-0.5" />
                  <div>
                    <h4>{item.title}</h4>
                    <p>{item.desc}</p>
                  </div>
                </div>
              ))}
            </div>
          </div>

          <div className="vision-glass-card">
            <h4 className="vision-card-title">Свои правила AdBlock (EasyList / ABP)</h4>
            <p className="privacy-section-description" style={{ marginBottom: 10 }}>
              Поддерживаются домены (`||ads.example.com^$third-party`), исключения (`@@||ok.example.com^`) и подстроки по одной на строку.
            </p>
            <textarea
              className="input w-full"
              rows={4}
              value={customRulesText}
              onChange={e => setCustomRulesText(e.target.value)}
              placeholder="||tracker.example.com^$third-party&#10;@@||analytics.mysite.org^"
            />
            <div className="flex justify-end" style={{ marginTop: 10 }}>
              <button
                type="button"
                className="vision-pill-btn is-primary"
                onClick={handleSaveCustomRules}
                disabled={saving}
              >
                Сохранить правила
              </button>
            </div>
          </div>
        </div>
      )}

      {subTab === 'telemetry' && (
        <div className="vision-panel-flow">
          {status && (
            <div className="vision-glass-card">
              <div className="privacy-section-header">
                <div>
                  <h4 className="privacy-section-title">
                    <Shield className="w-4 h-4 text-accent" />
                    <span>Телеметрия и диагностика</span>
                  </h4>
                  <p className="privacy-section-description">
                    Полностью отключена по умолчанию и включается только с вашего явного согласия.
                  </p>
                </div>
                <span
                  className={clsx(
                    'privacy-status-badge',
                    status.enabled ? 'privacy-status-enabled' : 'privacy-status-disabled'
                  )}
                >
                  {status.enabled ? <ToggleRight className="w-3.5 h-3.5" /> : <ToggleLeft className="w-3.5 h-3.5" />}
                  {status.enabled ? 'Включено' : 'Отключено'}
                </span>
              </div>

              <div className="settings-group" style={{ marginTop: 10 }}>
                <div className="settings-row">
                  <div className="settings-row-label">
                    <span className="settings-row-title">Сбор анонимной телеметрии</span>
                    <span className="settings-row-description">Без URL, истории, паролей и вводимого текста</span>
                  </div>
                  <div className="settings-row-control">
                    <label className="vision-switch">
                      <input
                        type="checkbox"
                        checked={status.enabled}
                        onChange={() => {
                          if (!status.enabled) setShowConsentDialog(true);
                          else void handleEnableTelemetry(false);
                        }}
                        disabled={saving}
                      />
                      <span className="vision-switch-track" />
                    </label>
                  </div>
                </div>

                {status.enabled && (
                  <>
                    <div className="settings-row">
                      <div className="settings-row-label">
                        <span className="settings-row-title">Отчёты о сбоях (Crash Reports)</span>
                        <span className="settings-row-description">Отправка анонимной диагностики падений</span>
                      </div>
                      <div className="settings-row-control">
                        <label className="vision-switch">
                          <input
                            type="checkbox"
                            checked={status.crash_reports_enabled}
                            onChange={handleToggleCrashReports}
                            disabled={saving}
                          />
                          <span className="vision-switch-track" />
                        </label>
                      </div>
                    </div>
                    {status.consent_timestamp && (
                      <div className="settings-row">
                        <div className="settings-row-label">
                          <span className="settings-row-title">Согласие подтверждено</span>
                          <span className="settings-row-description">
                            {formatDate(status.consent_timestamp)} в {formatTimestamp(status.consent_timestamp)} (v{status.consent_version})
                          </span>
                        </div>
                      </div>
                    )}
                  </>
                )}
              </div>
            </div>
          )}

          {showConsentDialog && (
            <div className="vision-glass-card">
              <h4 className="vision-card-title">Включить анонимную телеметрию?</h4>
              <p className="privacy-section-description" style={{ marginTop: 6 }}>
                Avello никогда не собирает посещённые URL, закладки, пароли или введённый текст. Можно отключить в любой момент.
              </p>
              <div className="flex gap-2 justify-end" style={{ marginTop: 12 }}>
                <button
                  type="button"
                  className="vision-pill-btn"
                  onClick={() => setShowConsentDialog(false)}
                  disabled={saving}
                >
                  Отмена
                </button>
                <button
                  type="button"
                  className="vision-pill-btn is-primary"
                  onClick={async () => {
                    await handleEnableTelemetry(true);
                    setShowConsentDialog(false);
                  }}
                  disabled={saving}
                >
                  Включить
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {subTab === 'inspector' && (
        <div className="vision-glass-card vision-panel-flow">
          <div className="privacy-section-header">
            <div>
              <h4 className="privacy-section-title">
                <Eye className="w-4 h-4 text-accent" />
                <span>Инспектор исходящих запросов</span>
              </h4>
              <p className="privacy-section-description">
                Лог системных запросов (проверка обновлений, DoH, favicon). При отключённой телеметрии лишние запросы блокируются.
              </p>
            </div>
            <div className="flex items-center gap-2 flex-wrap">
              <button type="button" className="vision-pill-btn" onClick={handleExportAuditLog}>
                <Download className="w-3.5 h-3.5" />
                <span>Экспорт лога</span>
              </button>
              {entries.length > 0 && (
                <button type="button" className="vision-pill-btn" onClick={handleClearLogs}>
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>Очистить</span>
                </button>
              )}
            </div>
          </div>

          <div className="inspector-filter-bar">
            <div className="filter-search-wrapper">
              <Eye className="filter-search-icon" />
              <input
                type="text"
                placeholder="Поиск домена или причины..."
                value={filter.search}
                onChange={e => setFilter(prev => ({ ...prev, search: e.target.value }))}
                className="input filter-search-input"
              />
              {filter.search && (
                <button
                  type="button"
                  onClick={() => setFilter(prev => ({ ...prev, search: '' }))}
                  className="filter-search-clear"
                  aria-label="Очистить поиск"
                >
                  <XCircle className="w-4 h-4" />
                </button>
              )}
            </div>

            <select
              value={filter.status}
              onChange={e => setFilter(prev => ({ ...prev, status: e.target.value as FilterState['status'] }))}
              className="vision-glass-select filter-select"
            >
              <option value="all">Все ({entries.length})</option>
              <option value="allowed">Разрешено ({counts.allowed})</option>
              <option value="blocked">Заблокировано ({counts.blocked})</option>
              <option value="redacted">Очищено ({counts.redacted})</option>
              <option value="failed">Ошибки ({counts.failed})</option>
            </select>

            <select
              value={filter.purpose}
              onChange={e => setFilter(prev => ({ ...prev, purpose: e.target.value as FilterState['purpose'] }))}
              className="vision-glass-select filter-select"
            >
              <option value="all">Все категории</option>
              <option value="update_check">Обновления</option>
              <option value="extension_update">Расширения</option>
              <option value="favicon">Favicons</option>
              <option value="telemetry">Телеметрия</option>
              <option value="doh">DNS over HTTPS</option>
              <option value="other">Прочее</option>
            </select>
          </div>

          <div className="inspector-log" role="log" aria-live="polite">
            {filteredEntries.length === 0 ? (
              <div className="inspector-empty">
                <EyeOff className="inspector-empty-icon" />
                <p>Записей по выбранному фильтру нет</p>
              </div>
            ) : (
              filteredEntries.map(entry => (
                <div key={entry.id} className="inspector-entry">
                  <span className="inspector-entry-time">{formatTimestamp(entry.timestamp)}</span>
                  <div className="inspector-entry-status" style={{ backgroundColor: statusColor(entry.status) }} />
                  <div className="inspector-entry-content">
                    <div className="inspector-entry-purpose">{purposeLabel(entry.purpose)}</div>
                    <div className="inspector-entry-target">{entry.target}</div>
                    <div className="inspector-entry-reason">{entry.reason}</div>
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="inspector-stats">
            <span>Показано {filteredEntries.length} из {entries.length}</span>
            <span>
              OK: {counts.allowed} • Блок: {counts.blocked} • Очищ.: {counts.redacted}
            </span>
          </div>
        </div>
      )}

      {subTab === 'data' && (
        <div className="vision-glass-card vision-panel-flow">
          <h4 className="vision-card-title">
            <HelpCircle className="w-4 h-4 text-accent" />
            <span>Политика приватности и личные данные</span>
          </h4>

          <div className="vision-hero-actions">
            <button
              type="button"
              className="vision-pill-btn is-primary"
              onClick={handleDownloadMyData}
              disabled={saving}
            >
              <Download className="w-4 h-4" />
              <span>Экспортировать мои данные (включая пароли)</span>
            </button>
            <label className="vision-pill-btn">
              <Upload className="w-4 h-4" />
              <span>Импортировать данные / пароли (.json)</span>
              <input type="file" accept=".json" onChange={handleImportMyData} style={{ display: 'none' }} />
            </label>
            <button
              type="button"
              className="vision-pill-btn"
              onClick={() => setShowPolicy(p => !p)}
            >
              <ExternalLink className="w-4 h-4" />
              <span>{showPolicy ? 'Скрыть политику' : 'Политика Avello'}</span>
            </button>
          </div>

          {showPolicy && (
            <div className="privacy-protection-tile" style={{ flexDirection: 'column', gap: 6 }}>
              <p>
                <strong>Zero-Telemetry:</strong> телеметрия и отчёты о сбоях по умолчанию отключены.
              </p>
              <p>
                <strong>DPAPI Vault:</strong> пароли шифруются средствами Windows DPAPI для текущего пользователя,
                экспортируются в файл только по вашему явному действию и автозаполняются на соответствующих доменах.
              </p>
              <p>
                <strong>Обновления и расширения:</strong> запросы на обновления идут только к GitHub (`iDominiqe/Avello`), а магазин расширений работает с `chromewebstore.google.com`.
              </p>
            </div>
          )}

          {!confirmWipe ? (
            <div>
              <button
                type="button"
                className="vision-pill-btn"
                style={{ color: '#fca5a5', borderColor: 'rgba(239, 68, 68, 0.35)' }}
                onClick={() => setConfirmWipe(true)}
                disabled={saving}
              >
                <Trash2 className="w-4 h-4" />
                <span>Удалить данные просмотров (куки, кэш, историю)</span>
              </button>
            </div>
          ) : (
            <div className="privacy-confirm-bar">
              <span className="text-sm text-primary">
                Удалить куки WebView2, кэш сайтов, историю и сохранённую сессию?
              </span>
              <div className="flex items-center gap-2">
                <button type="button" className="btn btn-danger btn-sm" onClick={handleDeleteAllData} disabled={saving}>
                  Подтвердить удаление
                </button>
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => setConfirmWipe(false)} disabled={saving}>
                  Отмена
                </button>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export default PrivacySettings;
