import React, { useId } from 'react';

export function LogoMark({ size = 30, className = '' }: { size?: number; className?: string }) {
  const rawId = useId().replace(/[^a-zA-Z0-9]/g, '');
  const gid = `minima-grad-${rawId}`;
  return (
    <svg className={`logo-svg ${className}`} width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <linearGradient id={gid} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#7c3aed" />
          <stop offset="0.55" stopColor="#c084fc" />
          <stop offset="1" stopColor="#ff4fd8" />
        </linearGradient>
      </defs>
      <rect x="2.5" y="2.5" width="59" height="59" rx="14" fill={`url(#${gid})`} />
      <path
        d="M17.3 45.4V19.8L32 36.5L46.7 19.8V45.4"
        fill="none"
        stroke="#ffffff"
        strokeWidth="6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="32" cy="51.5" r="2.7" fill="#ffffff" />
    </svg>
  );
}
