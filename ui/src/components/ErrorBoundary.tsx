// ============================================================================
// React ErrorBoundary Recovery Shell
// Prevents render crashes from turning Avello into a blank single-color screen
// ============================================================================

import { Component, ErrorInfo, ReactNode } from 'react';
import { AvelloLogo } from './AvelloLogo';

interface Props {
  children: ReactNode;
}

interface State {
  hasError: boolean;
  errorMessage: string;
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = {
    hasError: false,
    errorMessage: '',
  };

  static getDerivedStateFromError(error: Error): State {
    return {
      hasError: true,
      errorMessage: error?.message || 'Непредвиденная ошибка интерфейса',
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error('Avello UI ErrorBoundary caught:', error, info);
  }

  handleRecover = () => {
    this.setState({ hasError: false, errorMessage: '' });
  };

  handleReloadApp = () => {
    window.location.reload();
  };

  render() {
    if (this.state.hasError) {
      return (
        <div
          style={{
            width: '100vw',
            height: '100vh',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 16,
            padding: 24,
            background: '#090d16',
            color: '#f8fafc',
            fontFamily: 'system-ui, -apple-system, Segoe UI, Roboto, sans-serif',
            textAlign: 'center',
          }}
        >
          <AvelloLogo size={56} />
          <h2 style={{ margin: 0, fontSize: '1.25rem', fontWeight: 700 }}>
            Avello восстановил сессию после визуального сбоя
          </h2>
          <p style={{ margin: 0, maxWidth: 420, fontSize: '0.85rem', color: '#94a3b8' }}>
            {this.state.errorMessage}
          </p>
          <div style={{ display: 'flex', gap: 10 }}>
            <button
              type="button"
              onClick={this.handleRecover}
              style={{
                padding: '9px 18px',
                borderRadius: 999,
                border: '1px solid rgba(168, 85, 247, 0.5)',
                background: 'rgba(168, 85, 247, 0.25)',
                color: '#ffffff',
                cursor: 'pointer',
                fontWeight: 600,
              }}
            >
              Вернуть интерфейс
            </button>
            <button
              type="button"
              onClick={this.handleReloadApp}
              style={{
                padding: '9px 18px',
                borderRadius: 999,
                border: '1px solid rgba(255, 255, 255, 0.16)',
                background: 'rgba(255, 255, 255, 0.08)',
                color: '#e2e8f0',
                cursor: 'pointer',
              }}
            >
              Перезагрузить оболочку
            </button>
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}

export default ErrorBoundary;
