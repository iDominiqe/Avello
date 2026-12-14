// ============================================================================
// Page Load Indicator (loading-ui.com inspired theme-styled progress bar)
// Positioned as a 3px flex strip above the native WebView2 viewport so it
// never gets covered by child HWND z-order and animates smoothly on page load.
// ============================================================================

import React, { useEffect, useState } from 'react';
import clsx from 'clsx';

export type LoadingStyle = 'progress' | 'zoom' | 'shimmer' | 'orbit' | 'bars' | 'minimal';

interface PageLoadIndicatorProps {
  loading: boolean;
  style?: string;
}

export const PageLoadIndicator: React.FC<PageLoadIndicatorProps> = ({
  loading,
  style = 'progress',
}) => {
  const [progress, setProgress] = useState(0);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (loading) {
      setVisible(true);
      setProgress(18);
      const timer = setInterval(() => {
        setProgress(prev => {
          if (prev >= 90) return prev;
          const step = prev < 50 ? 11 : prev < 75 ? 5 : 2;
          return Math.min(90, prev + step);
        });
      }, 180);
      return () => clearInterval(timer);
    }

    if (visible) {
      setProgress(100);
      const hideTimer = setTimeout(() => {
        setVisible(false);
        setProgress(0);
      }, 320);
      return () => clearTimeout(hideTimer);
    }
  }, [loading, visible]);

  const effectiveStyle = (style || 'progress') as LoadingStyle;

  return (
    <div
      className={clsx(
        'page-load-rail',
        `page-load-style-${effectiveStyle}`,
        visible && 'is-active'
      )}
      aria-hidden={!visible}
    >
      <div
        className="page-load-fill"
        style={{ width: `${progress}%` }}
      >
        {(effectiveStyle === 'progress' || effectiveStyle === 'zoom' || effectiveStyle === 'shimmer') && (
          <span className="page-load-comet" />
        )}
      </div>
    </div>
  );
};

export default PageLoadIndicator;
