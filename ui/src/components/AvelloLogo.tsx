// ============================================================================
// Avello Adaptive SVG Logo Component
// Adapts stroke/background colors dynamically to active browser theme & accent
// ============================================================================

import React, { useId } from 'react';

interface AvelloLogoProps {
  size?: number;
  className?: string;
}

export const AvelloLogo: React.FC<AvelloLogoProps> = ({ size = 28, className }) => {
  const uid = useId().replace(/:/g, '');
  const gradId = `avello-ring-${uid}`;

  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 256 256"
      width={size}
      height={size}
      fill="none"
      className={className}
      aria-label="Avello Logo"
    >
      <defs>
        <linearGradient id={gradId} x1="40" y1="40" x2="216" y2="216" gradientUnits="userSpaceOnUse">
          <stop offset="0%" style={{ stopColor: 'var(--accent, #A855F7)' }} />
          <stop
            offset="100%"
            style={{ stopColor: 'color-mix(in srgb, var(--accent, #A855F7) 40%, #06B6D4)' }}
          />
        </linearGradient>
      </defs>

      <rect
        width="256"
        height="256"
        rx="64"
        style={{ fill: 'color-mix(in srgb, var(--bg-primary, #090D16) 88%, #05070e)' }}
      />
      <rect
        x="2"
        y="2"
        width="252"
        height="252"
        rx="62"
        strokeWidth="3"
        style={{ stroke: 'rgba(var(--accent-rgb, 168, 85, 247), 0.35)' }}
      />

      <path
        d="M128 42A86 86 0 1 1 56 176"
        stroke={`url(#${gradId})`}
        strokeWidth="24"
        strokeLinecap="round"
      />

      <path
        d="M74 188L128 78L172 168"
        strokeWidth="20"
        strokeLinecap="round"
        strokeLinejoin="round"
        style={{ stroke: 'var(--text-primary, #F8FAFC)' }}
      />
      <path
        d="M104 148H152"
        strokeWidth="16"
        strokeLinecap="round"
        style={{ stroke: 'color-mix(in srgb, var(--accent, #A855F7) 48%, #22D3EE)' }}
      />
    </svg>
  );
};

export default AvelloLogo;
