// ============================================================================
// Status Bar Component
// Beautiful status bar with zoom controls, security info, and page info
// ============================================================================

import React from 'react';
import {
  Lock,
  Unlock,
  Zap,
  Activity,
  Globe,
  Clock,
  HardDrive,
  Plus,
  Minus,
} from 'lucide-react';
import clsx from 'clsx';

interface StatusBarProps {
  zoom: number;
  secure: boolean;
  onZoomChange: (zoom: number) => void;
  pageTitle?: string;
  loadTime?: number;
  memoryUsage?: number;
  performanceMode?: 'eco' | 'optimal' | 'maximum';
  onOpenPerformance?: () => void;
  onOpenTaskManager?: () => void;
}

export const StatusBar: React.FC<StatusBarProps> = ({
  zoom,
  secure,
  onZoomChange,
  pageTitle,
  loadTime,
  memoryUsage,
  performanceMode = 'optimal',
  onOpenPerformance,
  onOpenTaskManager,
}) => {
  const perfLabel =
    performanceMode === 'maximum'
      ? 'Максимум'
      : performanceMode === 'eco'
      ? 'Эко'
      : 'Оптимум';
  const handleZoomIn = () => {
    onZoomChange(Math.min(zoom + 0.1, 3));
  };

  const handleZoomOut = () => {
    onZoomChange(Math.max(zoom - 0.1, 0.3));
  };

  const handleZoomReset = () => {
    onZoomChange(1);
  };

  const formatBytes = (bytes: number) => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  return (
    <div className="status-bar">
      <div className="status-bar-left">
        <div className="status-item">
          {secure ? (
            <Lock className="w-3 h-3 text-success" />
          ) : (
            <Unlock className="w-3 h-3 text-warning" />
          )}
          <span className="status-text">{secure ? 'Защищено' : 'Не защищено'}</span>
        </div>

        {pageTitle && (
          <div className="status-item status-page-title">
            <Globe className="w-3 h-3 text-muted" />
            <span className="status-text truncate" title={pageTitle}>
              {pageTitle}
            </span>
          </div>
        )}
      </div>

      <div className="status-bar-center">
        {loadTime !== undefined && (
          <div className="status-item">
            <Clock className="w-3 h-3 text-muted" />
            <span className="status-text">{loadTime}ms</span>
          </div>
        )}

        {memoryUsage !== undefined && (
          <div className="status-item">
            <HardDrive className="w-3 h-3 text-muted" />
            <span className="status-text">{formatBytes(memoryUsage)}</span>
          </div>
        )}
      </div>

      <div className="status-bar-right">
        <div className="status-zoom-controls">
          <button
            className="status-zoom-btn"
            onClick={handleZoomOut}
            disabled={zoom <= 0.3}
            title="Уменьшить масштаб (Ctrl+-)"
          >
            <Minus className="w-3 h-3" />
          </button>
          <button
            className="status-zoom-level"
            onClick={handleZoomReset}
            title="Сбросить масштаб (Ctrl+0)"
          >
            {Math.round(zoom * 100)}%
          </button>
          <button
            className="status-zoom-btn"
            onClick={handleZoomIn}
            disabled={zoom >= 3}
            title="Увеличить масштаб (Ctrl+=)"
          >
            <Plus className="w-3 h-3" />
          </button>
        </div>

        {onOpenTaskManager && (
          <button
            className="status-perf-btn"
            onClick={onOpenTaskManager}
            title="Диспетчер задач (Shift+Esc)"
          >
            <Activity className="w-3 h-3" />
            <span className="status-text">Диспетчер</span>
          </button>
        )}

        <button
          className={clsx('status-perf-btn', `perf-${performanceMode}`)}
          onClick={onOpenPerformance}
          title="Настройки производительности и движка Chromium"
        >
          <Zap className="w-3 h-3" />
          <span className="status-text">{perfLabel}</span>
        </button>
      </div>
    </div>
  );
};

export default StatusBar;