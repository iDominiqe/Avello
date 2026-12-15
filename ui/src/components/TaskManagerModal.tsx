import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Activity,
  BatteryCharging,
  Cpu,
  Gamepad2,
  MemoryStick,
  Moon,
  RefreshCw,
  Skull,
  X,
  Zap,
} from 'lucide-react';
import clsx from 'clsx';
import { PowerStatus, Tab, TaskManagerRow } from '../types/browser';

interface TaskManagerSummary {
  total_memory_mb: number;
  total_cpu_percent: number;
  available_memory_mb: number;
  system_total_memory_mb: number;
  loaded_webviews: number;
  process_count: number;
  power?: PowerStatus;
  game_active?: boolean;
}

interface TaskManagerModalProps {
  open?: boolean;
  embedded?: boolean;
  tabs: Tab[];
  activeTabId: string | null;
  boostActive?: boolean;
  onClose?: () => void;
  onSelectTab: (tabId: string) => void;
  onSleepTab: (tabId: string) => Promise<void> | void;
  onRunBoost: () => Promise<{ freed_mb?: number; suspended_tabs?: number } | void>;
}

export const TaskManagerModal: React.FC<TaskManagerModalProps> = ({
  open = true,
  embedded = false,
  tabs,
  activeTabId,
  boostActive = false,
  onClose,
  onSelectTab,
  onSleepTab,
  onRunBoost,
}) => {
  const [summary, setSummary] = useState<TaskManagerSummary | null>(null);
  const [rows, setRows] = useState<TaskManagerRow[]>([]);
  const [filter, setFilter] = useState<'all' | 'tabs' | 'system'>('all');
  const [sortBy, setSortBy] = useState<'memory' | 'cpu' | 'title'>('memory');
  const [busyMessage, setBusyMessage] = useState<string>('');
  const [loading, setLoading] = useState(false);

  const refresh = useCallback(async () => {
    if (!open && !embedded) return;
    setLoading(true);
    try {
      const payload = await invoke<{
        summary: TaskManagerSummary;
        rows: TaskManagerRow[];
      }>('task_manager_snapshot', {
        tabs: tabs.map(t => ({
          id: t.id,
          title: t.title || 'Новая вкладка',
          url: t.url,
          active: t.id === activeTabId,
          pinned: t.pinned,
          sleeping: Boolean(t.sleeping),
        })),
      });
      setSummary(payload.summary);
      setRows(payload.rows);
    } catch (err) {
      console.warn('task_manager_snapshot failed:', err);
    } finally {
      setLoading(false);
    }
  }, [open, embedded, tabs, activeTabId]);

  useEffect(() => {
    if (!open && !embedded) return;
    void refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 2200);
    return () => window.clearInterval(timer);
  }, [open, embedded, refresh]);

  useEffect(() => {
    if (!open || embedded || !onClose) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, embedded, onClose]);

  const filteredRows = useMemo(() => {
    const list = rows.filter(r => {
      if (filter === 'tabs') return r.kind === 'tab';
      if (filter === 'system') return r.kind !== 'tab';
      return true;
    });
    return [...list].sort((a, b) => {
      if (sortBy === 'cpu') return b.cpu_percent - a.cpu_percent || b.memory_mb - a.memory_mb;
      if (sortBy === 'title') return a.title.localeCompare(b.title, 'ru');
      return b.memory_mb - a.memory_mb || b.cpu_percent - a.cpu_percent;
    });
  }, [rows, filter, sortBy]);

  if (!open && !embedded) return null;

  const formatMem = (mb: number) =>
    mb >= 1024 ? `${(mb / 1024).toFixed(2)} ГБ` : `${mb.toFixed(mb < 10 ? 1 : 0)} МБ`;

  const handleBoost = async () => {
    setBusyMessage('Оптимизация...');
    try {
      const res = await onRunBoost();
      if (res && typeof res.freed_mb === 'number') {
        setBusyMessage(`Освобождено ${res.freed_mb} МБ · Усыплено ${res.suspended_tabs || 0}`);
      } else {
        setBusyMessage('Память очищена');
      }
      await refresh();
    } catch {
      setBusyMessage('Не удалось очистить');
    } finally {
      window.setTimeout(() => setBusyMessage(''), 3500);
    }
  };

  const handleKill = async (row: TaskManagerRow) => {
    try {
      await invoke('kill_tab_process', {
        tabId: row.tab_id,
        pid: row.tab_id ? null : row.pid,
      });
      await refresh();
    } catch (err) {
      setBusyMessage(String(err));
      window.setTimeout(() => setBusyMessage(''), 3000);
    }
  };

  const body = (
    <div className={clsx('task-manager-surface', embedded && 'is-embedded')}>
      <div className="task-manager-header">
        <div className="task-manager-title-wrap">
          <Activity className="w-5 h-5 text-accent" />
          <div>
            <h3>Диспетчер задач Avello</h3>
            <span>Потребление RAM и CPU вкладками и процессами WebView2</span>
          </div>
        </div>
        <div className="task-manager-head-actions">
          {busyMessage && <span className="task-manager-toast">{busyMessage}</span>}
          <button
            type="button"
            className={clsx('vision-pill-btn primary', boostActive && 'active')}
            onClick={() => void handleBoost()}
            title="Усыпить фоновые вкладки и освободить рабочую память процессов"
          >
            <Zap className="w-3.5 h-3.5" />
            <span>{boostActive ? 'Boost активен' : 'Освободить ОЗУ'}</span>
          </button>
          <button
            type="button"
            className="vision-pill-btn"
            onClick={() => void refresh()}
            title="Обновить показатели"
          >
            <RefreshCw className={clsx('w-3.5 h-3.5', loading && 'animate-spin')} />
          </button>
          {!embedded && onClose && (
            <button
              type="button"
              className="vision-settings-close-orb"
              style={{ position: 'static', width: 32, height: 32 }}
              onClick={onClose}
              title="Закрыть (Esc)"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {summary && (
        <div className="task-manager-kpis">
          <div className="tm-kpi">
            <MemoryStick className="w-4 h-4 text-accent" />
            <div>
              <strong>{formatMem(summary.total_memory_mb)}</strong>
              <span>ОЗУ Avello (из {(summary.system_total_memory_mb / 1024).toFixed(1)} ГБ)</span>
            </div>
          </div>
          <div className="tm-kpi">
            <Cpu className="w-4 h-4 text-warning" />
            <div>
              <strong>{summary.total_cpu_percent.toFixed(1)} %</strong>
              <span>Процессор ({summary.process_count} проц.)</span>
            </div>
          </div>
          <div className="tm-kpi">
            <BatteryCharging className="w-4 h-4 text-success" />
            <div>
              <strong>
                {summary.power?.has_battery
                  ? `${summary.power.battery_percent}%`
                  : 'От сети'}
              </strong>
              <span>
                {summary.power?.has_battery
                  ? summary.power.on_battery
                    ? 'От батареи'
                    : 'Зарядка / сеть'
                  : 'Настольный режим'}
              </span>
            </div>
          </div>
          <div className="tm-kpi">
            <Gamepad2 className="w-4 h-4 text-accent" />
            <div>
              <strong>{summary.game_active ? 'Игра обнаружена' : `${summary.loaded_webviews} WebView`}</strong>
              <span>{summary.game_active ? 'Авто-Boost готов' : 'Активные страницы'}</span>
            </div>
          </div>
        </div>
      )}

      <div className="task-manager-toolbar">
        <div className="tm-filter-pills">
          <button
            type="button"
            className={clsx('vision-pill-btn sm', filter === 'all' && 'primary')}
            onClick={() => setFilter('all')}
          >
            Все ({rows.length})
          </button>
          <button
            type="button"
            className={clsx('vision-pill-btn sm', filter === 'tabs' && 'primary')}
            onClick={() => setFilter('tabs')}
          >
            Вкладки ({rows.filter(r => r.kind === 'tab').length})
          </button>
          <button
            type="button"
            className={clsx('vision-pill-btn sm', filter === 'system' && 'primary')}
            onClick={() => setFilter('system')}
          >
            Движок и GPU ({rows.filter(r => r.kind !== 'tab').length})
          </button>
        </div>

        <select
          className="vision-glass-select"
          value={sortBy}
          onChange={e => setSortBy(e.target.value as 'memory' | 'cpu' | 'title')}
        >
          <option value="memory">Сортировка: Память ↓</option>
          <option value="cpu">Сортировка: Процессор ↓</option>
          <option value="title">Сортировка: Название</option>
        </select>
      </div>

      <div className="task-manager-table-wrap">
        <table className="task-manager-table">
          <thead>
            <tr>
              <th>Задача / Вкладка</th>
              <th>Статус</th>
              <th>PID</th>
              <th>RAM</th>
              <th>CPU</th>
              <th>Действия</th>
            </tr>
          </thead>
          <tbody>
            {filteredRows.map(row => (
              <tr
                key={row.id}
                className={clsx(row.tab_id === activeTabId && 'is-active-row')}
              >
                <td className="tm-cell-title">
                  <div className="tm-row-name" title={row.detail}>
                    {row.title}
                  </div>
                  <div className="tm-row-sub" title={row.detail}>
                    {row.detail}
                  </div>
                </td>
                <td>
                  <span className={clsx('tm-status-badge', row.status.includes('Спит') && 'is-sleep')}>
                    {row.status}
                  </span>
                </td>
                <td className="tm-num">{row.pid > 0 ? row.pid : '—'}</td>
                <td className="tm-num">{row.memory_mb > 0 ? formatMem(row.memory_mb) : '0 МБ'}</td>
                <td className="tm-num">{row.cpu_percent > 0 ? `${row.cpu_percent.toFixed(1)}%` : '0%'}</td>
                <td className="tm-actions">
                  {row.tab_id && (
                    <button
                      type="button"
                      className="tm-action-btn"
                      onClick={() => {
                        onSelectTab(row.tab_id!);
                        onClose?.();
                      }}
                      title="Перейти ко вкладке"
                    >
                      Перейти
                    </button>
                  )}
                  {row.tab_id && !row.status.includes('Спит') && !row.status.includes('Встроенная') && (
                    <button
                      type="button"
                      className="tm-action-btn"
                      onClick={() => void Promise.resolve(onSleepTab(row.tab_id!)).then(() => refresh())}
                      title="Усыпить вкладку и освободить ОЗУ"
                    >
                      <Moon className="w-3.5 h-3.5" />
                    </button>
                  )}
                  {row.kind !== 'core' && (row.pid > 0 || row.tab_id) && !row.status.includes('Спит') && (
                    <button
                      type="button"
                      className="tm-action-btn danger"
                      onClick={() => void handleKill(row)}
                      title="Завершить процесс"
                    >
                      <Skull className="w-3.5 h-3.5" />
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );

  if (embedded) return body;

  return (
    <div className="modal-backdrop vision-settings-overlay" onClick={onClose}>
      <div
        className="task-manager-modal"
        onClick={e => e.stopPropagation()}
        role="dialog"
        aria-label="Диспетчер задач Avello"
      >
        {body}
      </div>
    </div>
  );
};

export default TaskManagerModal;
