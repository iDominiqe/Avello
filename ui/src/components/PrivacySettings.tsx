// ============================================================================
// Privacy Settings Component
// Full implementation with consent management and inspector log viewer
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
  Trash2,
  RefreshCw,
  AlertTriangle,
  CheckCircle,
  XCircle,
  HelpCircle,
  ExternalLink,
  ToggleLeft,
  ToggleRight,
} from 'lucide-react';
import clsx from 'clsx';
import './PrivacySettings.scss';

// ============================================================================
// Types
// ============================================================================

interface ConsentStatus {
  enabled: boolean;
  crash_reports_enabled: boolean;
  consent_timestamp?: number;
  consent_version: number;
}

interface InspectorEntry {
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

type InspectorPurpose =
  | 'telemetry'
  | 'crash_report'
  | 'update_check'
  | 'extension_update'
  | 'safe_browsing'
  | 'certificate_transparency'
  | 'ocsp'
  | 'doh'
  | 'ntp'
  | 'other';

type InspectorStatus = 'allowed' | 'blocked' | 'redacted' | 'failed';

interface AuditLog {
  consent_status: ConsentStatus;
  blocked_count: number;
  allowed_count: number;
  entries: InspectorEntry[];
  exported_at: number;
}

interface FilterState {
  status: InspectorStatus | 'all';
  purpose: InspectorPurpose | 'all';
  search: string;
}

// ============================================================================
// Helper Functions
// ============================================================================

const formatTimestamp = (ts: number): string => {
  const date = new Date(ts);
  return date.toLocaleString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  });
};

const formatDate = (ts: number): string => {
  const date = new Date(ts);
  return date.toLocaleDateString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
};

const capitalize = (str: string): string => {
  return str.charAt(0).toUpperCase() + str.slice(1).replace(/_/g, ' ');
};

const purposeLabel = (purpose: InspectorPurpose): string => {
  const labels: Record<InspectorPurpose, string> = {
    telemetry: 'Telemetry',
    crash_report: 'Crash Report',
    update_check: 'Update Check',
    extension_update: 'Extension Update',
    safe_browsing: 'Safe Browsing',
    certificate_transparency: 'Certificate Transparency',
    ocsp: 'OCSP',
    doh: 'DNS over HTTPS',
    ntp: 'NTP',
    other: 'Other',
  };
  return labels[purpose] || capitalize(purpose);
};

const purposeIcon = (purpose: InspectorPurpose): React.ReactNode => {
  const icons: Record<InspectorPurpose, React.ReactNode> = {
    telemetry: <Shield className="w-4 h-4" />,
    crash_report: <AlertTriangle className="w-4 h-4" />,
    update_check: <RefreshCw className="w-4 h-4" />,
    extension_update: <Download className="w-4 h-4" />,
    safe_browsing: <Shield className="w-4 h-4" />,
    certificate_transparency: <CheckCircle className="w-4 h-4" />,
    ocsp: <HelpCircle className="w-4 h-4" />,
    doh: <ExternalLink className="w-4 h-4" />,
    ntp: <RefreshCw className="w-4 h-4" />,
    other: <HelpCircle className="w-4 h-4" />,
  };
  return icons[purpose] || <HelpCircle className="w-4 h-4" />;
};

const statusColor = (status: InspectorStatus): string => {
  switch (status) {
    case 'allowed': return 'var(--color-success)';
    case 'blocked': return 'var(--color-error)';
    case 'redacted': return 'var(--color-warning)';
    case 'failed': return 'var(--text-muted)';
  }
};

const filterEntries = (entries: InspectorEntry[], filter: FilterState): InspectorEntry[] => {
  return entries.filter(entry => {
    if (filter.status !== 'all' && entry.status !== filter.status) return false;
    if (filter.purpose !== 'all' && entry.purpose !== filter.purpose) return false;
    if (filter.search) {
      const search = filter.search.toLowerCase();
      if (!entry.target.toLowerCase().includes(search) &&
          !entry.reason.toLowerCase().includes(search) &&
          !entry.purpose.toLowerCase().includes(search)) {
        return false;
      }
    }
    return true;
  });
};

// ============================================================================
// Sub-components
// ============================================================================

const StatusBadge: React.FC<{ enabled: boolean; label: string }> = ({ enabled, label }) => (
  <span className={clsx('privacy-status-badge', enabled ? 'privacy-status-enabled' : 'privacy-status-disabled')}>
    {enabled ? <ToggleRight className="w-3 h-3" /> : <ToggleLeft className="w-3 h-3" />}
    {label}
  </span>
);

const InspectorEntryRow: React.FC<{ entry: InspectorEntry }> = ({ entry }) => (
  <div className="inspector-entry">
    <span className="inspector-entry-time">{formatTimestamp(entry.timestamp)}</span>
    <div
      className="inspector-entry-status"
      style={{ backgroundColor: statusColor(entry.status) }}
      title={entry.status}
    />
    <div className="inspector-entry-content">
      <div className="inspector-entry-purpose">
        {purposeIcon(entry.purpose)}
        {purposeLabel(entry.purpose)}
      </div>
      <div className="inspector-entry-target">{entry.target}</div>
      <div className="inspector-entry-reason">{entry.reason}</div>
    </div>
  </div>
);

const FilterBar: React.FC<{
  filter: FilterState;
  onFilterChange: (filter: Partial<FilterState>) => void;
  counts: { allowed: number; blocked: number; redacted: number; failed: number };
}> = ({ filter, onFilterChange, counts }) => (
  <div className="inspector-filter-bar">
    <div className="filter-group">
      <label htmlFor="filter-search" className="sr-only">Search</label>
      <div className="filter-search-wrapper">
        <Eye className="filter-search-icon" />
        <input
          id="filter-search"
          type="text"
          placeholder="Search entries..."
          value={filter.search}
          onChange={e => onFilterChange({ search: e.target.value })}
          className="input filter-search-input"
        />
        {filter.search && (
          <button
            onClick={() => onFilterChange({ search: '' })}
            className="filter-search-clear"
            aria-label="Clear search"
          >
            <XCircle className="w-4 h-4" />
          </button>
        )}
      </div>
    </div>

    <div className="filter-group">
      <label htmlFor="filter-status" className="sr-only">Filter by status</label>
      <select
        id="filter-status"
        value={filter.status}
        onChange={e => onFilterChange({ status: e.target.value as FilterState['status'] })}
        className="select filter-select"
      >
        <option value="all">All ({counts.allowed + counts.blocked + counts.redacted + counts.failed})</option>
        <option value="allowed">Allowed ({counts.allowed})</option>
        <option value="blocked">Blocked ({counts.blocked})</option>
        <option value="redacted">Redacted ({counts.redacted})</option>
        <option value="failed">Failed ({counts.failed})</option>
      </select>
    </div>

    <div className="filter-group">
      <label htmlFor="filter-purpose" className="sr-only">Filter by purpose</label>
      <select
        id="filter-purpose"
        value={filter.purpose}
        onChange={e => onFilterChange({ purpose: e.target.value as FilterState['purpose'] })}
        className="select filter-select"
      >
        <option value="all">All Purposes</option>
        <option value="telemetry">Telemetry</option>
        <option value="crash_report">Crash Reports</option>
        <option value="update_check">Update Checks</option>
        <option value="extension_update">Extension Updates</option>
        <option value="safe_browsing">Safe Browsing</option>
        <option value="certificate_transparency">Certificate Transparency</option>
        <option value="ocsp">OCSP</option>
        <option value="doh">DNS over HTTPS</option>
        <option value="ntp">NTP</option>
        <option value="other">Other</option>
      </select>
    </div>
  </div>
);

const ConsentCard: React.FC<{
  status: ConsentStatus;
  onEnableTelemetry: (consent: boolean) => Promise<void>;
  onToggleCrashReports: () => Promise<void>;
  loading: boolean;
}> = ({ status, onEnableTelemetry, onToggleCrashReports, loading }) => {
  const [showConsentDialog, setShowConsentDialog] = useState(false);

  const handleEnableClick = async () => {
    if (!status.enabled) {
      setShowConsentDialog(true);
    } else {
      await onEnableTelemetry(false);
    }
  };

  return (
    <div className="privacy-section">
      <div className="privacy-section-header">
        <div>
          <h3 className="privacy-section-title">
            <Shield className="w-5 h-5 inline-block mr-2" />
            Telemetry & Diagnostics
          </h3>
          <p className="privacy-section-description">
            Help improve the browser by sharing anonymous usage statistics and crash reports.
            <strong> This is completely optional and disabled by default.</strong>
          </p>
        </div>
        <StatusBadge enabled={status.enabled} label={status.enabled ? 'Enabled' : 'Disabled'} />
      </div>

      <div className="settings-row">
        <div className="settings-row-label">
          <span className="settings-row-title">Telemetry Collection</span>
          <span className="settings-row-description">
            Send anonymous usage data to help prioritize features and fix bugs
          </span>
        </div>
        <div className="settings-row-control">
          <label className="switch">
            <input
              type="checkbox"
              className="switch-input"
              checked={status.enabled}
              onChange={() => handleEnableClick()}
              disabled={loading}
            />
            <span className="switch-slider" />
          </label>
        </div>
      </div>

      {status.enabled && (
        <>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Crash Reports</span>
              <span className="settings-row-description">
                Automatically send crash dumps to help fix stability issues
              </span>
            </div>
            <div className="settings-row-control">
              <label className="switch">
                <input
                  type="checkbox"
                  className="switch-input"
                  checked={status.crash_reports_enabled}
                  onChange={onToggleCrashReports}
                  disabled={loading}
                />
                <span className="switch-slider" />
              </label>
            </div>
          </div>

          {status.consent_timestamp && (
            <div className="settings-row">
              <div className="settings-row-label">
                <span className="settings-row-title">Consent Given</span>
                <span className="settings-row-description">
                  {formatDate(status.consent_timestamp)} at {formatTimestamp(status.consent_timestamp)}
                  (v{status.consent_version})
                </span>
              </div>
            </div>
          )}
        </>
      )}

      {showConsentDialog && (
        <div className="modal-overlay" onClick={() => setShowConsentDialog(false)}>
          <div className="modal" onClick={e => e.stopPropagation()}>
            <div className="modal-header">
              <h4 className="modal-title">Enable Telemetry?</h4>
            </div>
            <div className="modal-content">
              <p className="text-secondary mb-4">
                By enabling telemetry, you agree to send anonymous usage data to the Browser team.
                This helps us understand how features are used and prioritize improvements.
              </p>
              <ul className="space-y-2 text-sm text-secondary">
                <li className="flex items-center gap-2"><CheckCircle className="w-4 h-4 text-success" /> No personal information is collected</li>
                <li className="flex items-center gap-2"><CheckCircle className="w-4 h-4 text-success" /> No browsing history or URLs</li>
                <li className="flex items-center gap-2"><CheckCircle className="w-4 h-4 text-success" /> No typed text or form data</li>
                <li className="flex items-center gap-2"><CheckCircle className="w-4 h-4 text-success" /> Data is aggregated and anonymized</li>
                <li className="flex items-center gap-2"><CheckCircle className="w-4 h-4 text-success" /> You can disable at any time</li>
              </ul>
              <p className="text-xs text-muted mt-4">
                View our <a href="#" className="text-accent hover:underline">Privacy Policy</a> for full details.
              </p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => setShowConsentDialog(false)}
                disabled={loading}
              >
                Cancel
              </button>
              <button
                className="btn btn-primary"
                onClick={async () => {
                  await onEnableTelemetry(true);
                  setShowConsentDialog(false);
                }}
                disabled={loading}
              >
                Enable Telemetry
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

const InspectorLog: React.FC<{ entries: InspectorEntry[]; onClear: () => void; onExport: () => void }> = ({
  entries,
  onClear,
  onExport,
}) => {
  const [filter, setFilter] = useState<FilterState>({
    status: 'all',
    purpose: 'all',
    search: '',
  });

  const filteredEntries = filterEntries(entries, filter);

  const counts = entries.reduce(
    (acc, entry) => {
      acc[entry.status]++;
      return acc;
    },
    { allowed: 0, blocked: 0, redacted: 0, failed: 0 }
  );

  return (
    <div className="privacy-section">
      <div className="privacy-section-header">
        <div>
          <h3 className="privacy-section-title">
            <Eye className="w-5 h-5 inline-block mr-2" />
            Outgoing Request Inspector
          </h3>
          <p className="privacy-section-description">
            Live log of all network requests made by the browser for telemetry, updates, and diagnostics.
            Requests are blocked when telemetry is disabled.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button className="btn btn-secondary btn-sm" onClick={onExport} title="Export audit log">
            <Download className="w-4 h-4 mr-1" />
            Export
          </button>
          {entries.length > 0 && (
            <button className="btn btn-secondary btn-sm" onClick={onClear} title="Clear log">
              <Trash2 className="w-4 h-4 mr-1" />
              Clear
            </button>
          )}
        </div>
      </div>

      <FilterBar filter={filter} onFilterChange={f => setFilter(prev => ({ ...prev, ...f }))} counts={counts} />

      <div className="inspector-log" role="log" aria-live="polite">
        {filteredEntries.length === 0 ? (
          <div className="inspector-empty">
            <EyeOff className="inspector-empty-icon" />
            <p>No entries match the current filter</p>
          </div>
        ) : (
          filteredEntries.map(entry => (
            <div key={entry.id}>
              <InspectorEntryRow
                entry={entry}
              />
            </div>
          ))
        )}
      </div>

      <div className="inspector-stats">
        <span>Showing {filteredEntries.length} of {entries.length} entries</span>
        <span className="text-muted">
          Allowed: {counts.allowed} | Blocked: {counts.blocked} | Redacted: {counts.redacted} | Failed: {counts.failed}
        </span>
      </div>
    </div>
  );
};

// ============================================================================
// Main PrivacySettings Component
// ============================================================================

export const PrivacySettings: React.FC = () => {
  const [status, setStatus] = useState<ConsentStatus | null>(null);
  const [entries, setEntries] = useState<InspectorEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const unlistenRef = useRef<UnlistenFn | null>(null);

  // Load initial data
  const loadData = useCallback(async () => {
    try {
      setLoading(true);
      const [consentStatus, inspectorEntries] = await Promise.all([
        invoke<ConsentStatus>('get_consent_status'),
        invoke<InspectorEntry[]>('get_inspector_logs', { limit: 500 }),
      ]);
      setStatus(consentStatus);
      setEntries(inspectorEntries);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to load privacy settings');
    } finally {
      setLoading(false);
    }
  }, []);

  // Set up real-time updates
  useEffect(() => {
    let mounted = true;

    const setupListener = async () => {
      try {
        unlistenRef.current = await listen<InspectorEntry>('inspector-entry', event => {
          if (mounted) {
            setEntries(prev => [event.payload, ...prev].slice(0, 500));
          }
        });
      } catch (e) {
        console.warn('Failed to set up inspector listener:', e);
      }
    };

    setupListener();

    return () => {
      mounted = false;
      if (unlistenRef.current) {
        unlistenRef.current();
      }
    };
  }, []);

  useEffect(() => {
    loadData();
  }, [loadData]);

  const handleEnableTelemetry = async (consent: boolean) => {
    try {
      setSaving(true);
      const newlyEnabled = await invoke<boolean>('enable_telemetry', { consent });
      if (newlyEnabled) {
        const newStatus = await invoke<ConsentStatus>('get_consent_status');
        setStatus(newStatus);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to update telemetry setting');
    } finally {
      setSaving(false);
    }
  };

  const handleToggleCrashReports = async () => {
    try {
      setSaving(true);
      if (status?.crash_reports_enabled) {
        await invoke('disable_crash_reports');
      } else {
        await invoke('enable_crash_reports');
      }
      const newStatus = await invoke<ConsentStatus>('get_consent_status');
      setStatus(newStatus);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to update crash reports setting');
    } finally {
      setSaving(false);
    }
  };

  const handleClearLogs = async () => {
    try {
      await invoke('clear_inspector_logs');
      setEntries([]);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to clear logs');
    }
  };

  const handleExportAuditLog = async () => {
    try {
      const auditLog = await invoke<AuditLog>('export_audit_log');
      const blob = new Blob([JSON.stringify(auditLog, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `browser-audit-log-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to export audit log');
    }
  };

  const handleRefresh = () => {
    loadData();
  };

  if (loading && !status) {
    return (
      <div className="privacy-settings loading">
        <div className="flex-center" style={{ height: '200px' }}>
          <RefreshCw className="w-8 h-8 text-accent animate-spin" />
        </div>
      </div>
    );
  }

  return (
    <div className="privacy-settings">
      {error && (
        <div className="toast toast-error" role="alert">
          <AlertTriangle className="toast-icon" />
          <div className="toast-content">
            <div className="toast-title">Error</div>
            <div className="toast-message">{error}</div>
          </div>
          <button className="toast-close" onClick={() => setError(null)} />
        </div>
      )}

      <div className="settings-panel">
        <div className="settings-header">
          <h1 className="settings-title">
            <Shield className="w-6 h-6 mr-2" />
            Privacy & Security
          </h1>
          <button className="btn btn-secondary btn-sm" onClick={handleRefresh} disabled={loading}>
            <RefreshCw className={clsx('w-4 h-4', loading && 'animate-spin')} />
            Refresh
          </button>
        </div>

        <div className="flex">
          <nav className="settings-nav" aria-label="Privacy settings navigation">
            <button
              className={clsx('settings-nav-item', 'active')}
              onClick={() => document.getElementById('telemetry')?.scrollIntoView()}
            >
              <Shield className="settings-nav-item-icon" />
              Telemetry & Diagnostics
            </button>
            <button
              className={clsx('settings-nav-item', 'active')}
              onClick={() => document.getElementById('inspector')?.scrollIntoView()}
            >
              <Eye className="settings-nav-item-icon" />
              Request Inspector
            </button>
            <button
              className={clsx('settings-nav-item', 'active')}
              onClick={() => document.getElementById('protections')?.scrollIntoView()}
            >
              <ShieldOff className="settings-nav-item-icon" />
              Tracker Protections
            </button>
          </nav>

          <div className="settings-content">
            <section id="telemetry" className="settings-section">
              {status && (
                <ConsentCard
                  status={status}
                  onEnableTelemetry={handleEnableTelemetry}
                  onToggleCrashReports={handleToggleCrashReports}
                  loading={saving}
                />
              )}
            </section>

            <section id="inspector" className="settings-section">
              <InspectorLog
                entries={entries}
                onClear={handleClearLogs}
                onExport={handleExportAuditLog}
              />
            </section>

            <section id="protections" className="settings-section">
              <div className="privacy-section">
                <h3 className="privacy-section-title">
                  <ShieldOff className="w-5 h-5 inline-block mr-2" />
                  Built-in Protections
                </h3>
                <p className="privacy-section-description">
                  These protections are always active and cannot be disabled. They work locally on your device
                  without sending any data to external servers.
                </p>

                <div className="space-y-4">
                  {[
                    { icon: Shield, title: 'Tracker Blocking', desc: 'Blocks known tracking scripts and cookies from third parties' },
                    { icon: ShieldOff, title: 'Fingerprinting Protection', desc: 'Prevents websites from uniquely identifying your browser' },
                    { icon: EyeOff, title: 'Third-Party Cookie Blocking', desc: 'Blocks cookies from domains other than the one you\'re visiting' },
                    { icon: ExternalLink, title: 'HTTPS Upgrade', desc: 'Automatically upgrades connections to HTTPS where available' },
                  ].map((protection, i) => (
                    <div key={i} className="flex items-start gap-4 p-4 bg-secondary/50 rounded-lg border border-border-subtle">
                      <protection.icon className="w-6 h-6 text-accent flex-shrink-0 mt-0.5" />
                      <div>
                        <h4 className="font-medium text-primary">{protection.title}</h4>
                        <p className="text-sm text-secondary mt-1">{protection.desc}</p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </section>

            <section className="settings-section">
              <div className="privacy-section">
                <h3 className="privacy-section-title">
                  <HelpCircle className="w-5 h-5 inline-block mr-2" />
                  Privacy Policy & Data
                </h3>
                <div className="space-y-3">
                  <button className="btn btn-ghost w-full justify-start">
                    <ExternalLink className="w-4 h-4 mr-2" />
                    View Full Privacy Policy
                  </button>
                  <button className="btn btn-ghost w-full justify-start">
                    <Download className="w-4 h-4 mr-2" />
                    Download My Data
                  </button>
                  <button className="btn btn-ghost w-full justify-start text-error">
                    <Trash2 className="w-4 h-4 mr-2" />
                    Delete All Browser Data
                  </button>
                </div>
              </div>
            </section>
          </div>
        </div>
      </div>
    </div>
  );
};

export default PrivacySettings;