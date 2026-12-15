// ============================================================================
// Toolbar Extensions Button + VisionOS Frosted Extensions Runner Popover
// Allows opening Chromium extension popup / options settings pages, toggling
// extensions, executing Avello plugins on the active tab, and opening Chrome Store.
// ============================================================================

import React, { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Puzzle,
  SlidersHorizontal,
  Play,
  Store,
  Settings2,
} from 'lucide-react';
import clsx from 'clsx';
import { BrowserExtensionRecord } from '../types/browser';

interface ExtensionsToolbarMenuProps {
  activeTabId?: string | null;
  isWebTab?: boolean;
  refreshSignal?: number;
  variant?: 'vision' | 'classic';
  onOpenChange?: (open: boolean) => void;
  onNavigateUrl: (url: string) => void;
  onOpenExtensionsSettings: (subTab?: 'installed' | 'cws') => void;
}

export const ExtensionsToolbarMenu: React.FC<ExtensionsToolbarMenuProps> = ({
  activeTabId,
  isWebTab = false,
  refreshSignal = 0,
  variant = 'vision',
  onOpenChange,
  onNavigateUrl,
  onOpenExtensionsSettings,
}) => {
  const [open, setOpen] = useState(false);
  const [extensions, setExtensions] = useState<BrowserExtensionRecord[]>([]);
  const [hint, setHint] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement>(null);

  const loadExtensions = useCallback(async () => {
    try {
      const list = await invoke<BrowserExtensionRecord[]>('list_extensions');
      setExtensions(list);
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    void loadExtensions();
  }, [loadExtensions, refreshSignal]);

  useEffect(() => {
    onOpenChange?.(open);
    if (open) {
      setHint(null);
      void loadExtensions();
    }
  }, [open, onOpenChange, loadExtensions]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const activeCount = extensions.filter(e => e.enabled).length;

  const handleOpenPage = async (ext: BrowserExtensionRecord, kind: 'popup' | 'options') => {
    try {
      const url = await invoke<string | null>('get_extension_page_url', { id: ext.id, kind });
      if (url) {
        setOpen(false);
        onNavigateUrl(url);
      } else if (!ext.webview2_id) {
        setHint('Откройте любой сайт на вкладке, чтобы WebView2 инициализировал профиль расширений.');
      } else {
        setHint('У этого расширения нет отдельной HTML-страницы интерфейса.');
      }
    } catch (err: any) {
      setHint(String(err));
    }
  };

  const handleRunPlugin = async (ext: BrowserExtensionRecord) => {
    if (!activeTabId || !isWebTab) {
      setHint('Перейдите на сайт, чтобы применить плагин к открытой странице.');
      return;
    }
    try {
      await invoke('run_avello_plugin_on_tab', { extensionId: ext.id, tabId: activeTabId });
      setOpen(false);
    } catch (err: any) {
      setHint(String(err));
    }
  };

  const handleToggle = async (ext: BrowserExtensionRecord, enabled: boolean) => {
    try {
      await invoke('toggle_extension', { id: ext.id, enabled });
      await loadExtensions();
    } catch {
      // ignore
    }
  };

  return (
    <div className="vision-ext-toolbar-wrap" ref={wrapRef}>
      <button
        type="button"
        className={clsx(
          variant === 'vision' ? 'vision-ext-toolbar-btn' : 'toolbar-btn',
          open && 'active'
        )}
        onClick={() => setOpen(v => !v)}
        title="Расширения и магазин расширений"
        aria-label="Extensions menu"
      >
        <Puzzle className={variant === 'vision' ? 'w-3.5 h-3.5' : 'w-4 h-4'} />
        {activeCount > 0 && (
          <span className="vision-ext-count-pill">{activeCount}</span>
        )}
      </button>

      {open && (
        <div className="vision-ext-popover" role="dialog" aria-label="Расширения">
          <div className="privacy-section-header">
            <span className="vision-card-title" style={{ fontSize: '0.88rem' }}>
              <Puzzle className="w-4 h-4 text-accent" />
              <span>Расширения ({extensions.length})</span>
            </span>
            <button
              type="button"
              className="vision-pill-btn"
              style={{ height: 28, padding: '0 10px', fontSize: '0.74rem' }}
              onClick={() => {
                setOpen(false);
                onOpenExtensionsSettings('cws');
              }}
            >
              <Store className="w-3.5 h-3.5" />
              <span>Магазин</span>
            </button>
          </div>

          {hint && <div className="vision-warning-note">{hint}</div>}

          <div className="vision-ext-popover-list">
            {extensions.length === 0 ? (
              <div className="vision-empty-card" style={{ padding: '20px 12px' }}>
                <Puzzle className="w-7 h-7 text-muted" />
                <p style={{ fontSize: '0.76rem' }}>
                  Нет установленных расширений. Установите из Chrome Web Store в 1 клик.
                </p>
              </div>
            ) : (
              extensions.map(ext => (
                <div key={ext.id} className="vision-ext-pop-row">
                  <div className="vision-ext-icon" style={{ width: 32, height: 32, borderRadius: 9 }}>
                    {ext.icon_data_url ? (
                      <img src={ext.icon_data_url} alt={ext.name} style={{ width: 20, height: 20 }} />
                    ) : (
                      <Puzzle className="w-4 h-4" />
                    )}
                  </div>
                  <div className="vision-ext-meta">
                    <div className="vision-ext-name truncate" style={{ fontSize: '0.82rem' }}>
                      {ext.name}
                    </div>
                    <div className="vision-ext-desc" style={{ fontSize: '0.7rem', marginTop: 1 }}>
                      v{ext.version} • {ext.enabled ? 'Активно' : 'Отключено'}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 flex-shrink-0">
                    {ext.kind === 'chromium_extension' && (ext.popup_page || ext.options_page) && (
                      <>
                        {ext.popup_page && (
                          <button
                            type="button"
                            className="vision-pill-btn"
                            style={{ height: 26, padding: '0 8px', fontSize: '0.7rem' }}
                            onClick={() => handleOpenPage(ext, 'popup')}
                            title="Открыть окно расширения"
                          >
                            <Play className="w-3 h-3" />
                          </button>
                        )}
                        {ext.options_page && (
                          <button
                            type="button"
                            className="vision-pill-btn"
                            style={{ height: 26, padding: '0 8px', fontSize: '0.7rem' }}
                            onClick={() => handleOpenPage(ext, 'options')}
                            title="Настройки расширения"
                          >
                            <SlidersHorizontal className="w-3 h-3" />
                          </button>
                        )}
                      </>
                    )}
                    {ext.kind === 'avello_plugin' && ext.enabled && (
                      <button
                        type="button"
                        className="vision-pill-btn"
                        style={{ height: 26, padding: '0 8px', fontSize: '0.7rem' }}
                        onClick={() => handleRunPlugin(ext)}
                        title="Применить плагин к этой странице"
                      >
                        <Play className="w-3 h-3" />
                      </button>
                    )}
                    <label className="vision-switch" style={{ transform: 'scale(0.84)' }}>
                      <input
                        type="checkbox"
                        checked={ext.enabled}
                        onChange={e => handleToggle(ext, e.target.checked)}
                      />
                      <span className="vision-switch-track" />
                    </label>
                  </div>
                </div>
              ))
            )}
          </div>

          <button
            type="button"
            className="vision-pill-btn is-primary"
            style={{ width: '100%', justifyContent: 'center' }}
            onClick={() => {
              setOpen(false);
              onOpenExtensionsSettings('installed');
            }}
          >
            <Settings2 className="w-4 h-4" />
            <span>Управление и магазин расширений</span>
          </button>
        </div>
      )}
    </div>
  );
};

export default ExtensionsToolbarMenu;
