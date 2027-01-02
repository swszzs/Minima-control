import React, { useId } from 'react';

/**
 * Minima 品牌标识 —— 圆头圆角的渐变 "M" 字标 + 薄荷色圆点（Minima 控制台）。
 * 应用内直接展示裸字标；系统图标（favicon / ico / 窗口图标）为同一字标嵌于
 * 暗色玻璃质感圆角底板（紫→品红细描边 + 柔光）。几何与 scripts/gen_icon.py、src/main.rs 同源（64 网格）。
 */
export function LogoMark({ size = 30, className = '' }: { size?: number; className?: string }) {
  const rawId = useId().replace(/[^a-zA-Z0-9]/g, '');
  const gid = `minima-m-${rawId}`;
  return (
    <svg className={`logo-svg ${className}`} width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <linearGradient id={gid} gradientUnits="userSpaceOnUse" x1="15.4" y1="16" x2="48.6" y2="44">
          <stop offset="0" stopColor="#8b7bff" />
          <stop offset="0.55" stopColor="#b878ff" />
          <stop offset="1" stopColor="#ff5fd2" />
        </linearGradient>
      </defs>
      <path
        d="M15.4 44.6V17.6L32 34.6L48.6 17.6V44.6"
        fill="none"
        stroke={`url(#${gid})`}
        strokeWidth="8.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="32" cy="51.6" r="3" fill="#5eead4" />
    </svg>
  );
}
