// ============================================================================
// Browser UI Entry Point
// ============================================================================

import React from 'react';
import ReactDOM from 'react-dom/client';
import '@fortawesome/fontawesome-free/css/all.min.css';
import App from './App';
import { ErrorBoundary } from './components/ErrorBoundary';
import './styles/browser.scss';
import './components/PerformanceMonitor.scss';

// Initialize React app
const root = ReactDOM.createRoot(
  document.getElementById('root') as HTMLElement
);

root.render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>
);

// Handle Tauri events
if (typeof window !== 'undefined') {
  // Listen for theme changes from Rust
  window.addEventListener('tauri://theme-changed', (event: any) => {
    document.documentElement.setAttribute('data-theme', event.detail);
  });

  // Handle keyboard shortcuts globally
  document.addEventListener('keydown', (e) => {
    // Prevent default browser shortcuts that conflict
    if ((e.metaKey || e.ctrlKey) && ['n', 't', 'w', 'l', 'r'].includes(e.key.toLowerCase())) {
      // Let React handle these
    }
  });
}

// Export for testing
export { App };
