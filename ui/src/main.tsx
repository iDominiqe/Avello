// ============================================================================
// Browser UI Entry Point (Main Shell + Pooled Sibling Overlay Surfaces)
// ============================================================================

import React, { useEffect } from 'react';
import ReactDOM from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import '@fortawesome/fontawesome-free/css/all.min.css';
import App from './App';
import { ErrorBoundary } from './components/ErrorBoundary';
import {
  PeekChromeSurface,
  PopupOverlaySurface,
  SidebarOverlaySurface,
} from './components/OverlaySurfaces';
import './styles/browser.scss';
import './components/PerformanceMonitor.scss';
import './styles/settings.scss';
import './styles/avello_features.scss';

const surfaceParam =
  typeof window !== 'undefined'
    ? new URLSearchParams(window.location.search).get('surface')
    : null;

const OverlayThemeSync: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  useEffect(() => {
    const apply = async () => {
      try {
        const css = await invoke<string>('get_css_variables');
        let styleEl = document.getElementById('overlay-theme-vars');
        if (!styleEl) {
          styleEl = document.createElement('style');
          styleEl.id = 'overlay-theme-vars';
          document.head.appendChild(styleEl);
        }
        styleEl.textContent = css;
        document.documentElement.setAttribute('data-glass', 'on');
      } catch {
        // Ignore in isolated preview
      }
    };
    void apply();
    const unlisten = listen('config-changed', () => {
      void apply();
    });
    return () => {
      void unlisten.then(fn => fn());
    };
  }, []);

  return <>{children}</>;
};

const rootEl = document.getElementById('root') as HTMLElement;
if (surfaceParam) {
  document.documentElement.dataset.surface = surfaceParam;
}

const root = ReactDOM.createRoot(rootEl);

root.render(
  <React.StrictMode>
    <ErrorBoundary>
      {surfaceParam === 'popup' ? (
        <OverlayThemeSync>
          <PopupOverlaySurface />
        </OverlayThemeSync>
      ) : surfaceParam === 'sidebar' ? (
        <OverlayThemeSync>
          <SidebarOverlaySurface />
        </OverlayThemeSync>
      ) : surfaceParam === 'peek' ? (
        <OverlayThemeSync>
          <PeekChromeSurface />
        </OverlayThemeSync>
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>
);

if (typeof window !== 'undefined') {
  window.addEventListener('tauri://theme-changed', (event: any) => {
    document.documentElement.setAttribute('data-theme', event.detail);
  });
}

export { App };
