import React, { memo, useId } from 'react';

function buildPath(data: number[], w: number, h: number, pad = 3, minV?: number, maxV?: number) {
  const min = minV ?? Math.min(...data);
  const max = maxV ?? Math.max(...data);
  const span = max - min || 1;
  const stepX = data.length > 1 ? (w - pad * 2) / (data.length - 1) : 0;
  return data.map((v, i) => {
    const x = pad + i * stepX;
    const y = pad + (1 - (v - min) / span) * (h - pad * 2);
    return [x, y] as const;
  });
}

function toLine(pts: readonly (readonly [number, number])[]) {
  return pts.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
}

export const Sparkline = memo(function Sparkline({
  data,
  color = '#8b7bff',
  height = 38,
  fill = true,
}: {
  data: number[];
  color?: string;
  height?: number;
  fill?: boolean;
}) {
  const id = useId().replace(/:/g, '');
  const w = 140;
  const h = 40;
  const safe = data.length >= 2 ? data : [0, 0];
  const pts = buildPath(safe, w, h, 2);
  const line = toLine(pts);
  const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${h} L${pts[0][0].toFixed(1)},${h} Z`;
  return (
    <svg className="sparkline" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" style={{ height, width: '100%', color }} aria-hidden="true">
      <defs>
        <linearGradient id={`sp-${id}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.32" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0" />
        </linearGradient>
      </defs>
      {fill && <path d={area} fill={`url(#sp-${id})`} />}
      <path d={line} fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
    </svg>
  );
});

const GRID_Y = [0.25, 0.5, 0.75];
const GRID_X = [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];

export const AreaChart = memo(function AreaChart({
  data,
  color = '#8b7bff',
  height = 168,
  unit = '',
  maxFloor = 10,
  fixedMax,
  decimals = 0,
}: {
  data: number[];
  color?: string;
  height?: number;
  unit?: string;
  maxFloor?: number;
  fixedMax?: number;
  decimals?: number;
}) {
  const id = useId().replace(/:/g, '');
  const w = 640;
  const h = 180;
  const safe = data.length >= 2 ? data : [0, 0];
  const dataMax = Math.max(...safe, 0);
  const max = fixedMax ?? Math.max(maxFloor, dataMax * 1.18);
  const pts = buildPath(safe, w, h, 4, 0, max);
  const line = toLine(pts);
  const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${h} L${pts[0][0].toFixed(1)},${h} Z`;
  const last = safe[safe.length - 1];
  const lastPt = pts[pts.length - 1];
  return (
    <div className="area-chart" style={{ height }}>
      <div className="chart-y">
        <span>{max.toFixed(decimals)}{unit}</span>
        <span>{(max / 2).toFixed(decimals)}{unit}</span>
        <span>0</span>
      </div>
      <div className="chart-canvas">
        <div className="chart-plot">
          <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" style={{ color }} aria-hidden="true">
            <defs>
              <linearGradient id={`ac-${id}`} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="currentColor" stopOpacity="0.30" />
                <stop offset="100%" stopColor="currentColor" stopOpacity="0" />
              </linearGradient>
            </defs>
            {GRID_Y.map((p) => (
              <line key={p} x1="0" x2={w} y1={h * p} y2={h * p} stroke="rgba(255,255,255,0.06)" strokeWidth="1" vectorEffect="non-scaling-stroke" />
            ))}
            {GRID_X.map((p) => (
              <line key={p} x1={w * p} x2={w * p} y1="0" y2={h} stroke="rgba(255,255,255,0.035)" strokeWidth="1" vectorEffect="non-scaling-stroke" />
            ))}
            <path d={area} fill={`url(#ac-${id})`} />
            <path d={line} fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
            <circle cx={lastPt[0]} cy={lastPt[1]} r="3.2" fill="currentColor" />
          </svg>
        </div>
        <div className="chart-x">
          <span>-60s</span>
          <span>-30s</span>
          <span>现在</span>
        </div>
      </div>
      <div className="chart-current" style={{ color }}>
        {last.toFixed(decimals)}
        <small>{unit}</small>
      </div>
    </div>
  );
});

export const RadialGauge = memo(function RadialGauge({
  value,
  size = 188,
  label = '综合评分',
  color = '#8b7bff',
  sub,
}: {
  value: number;
  size?: number;
  label?: string;
  color?: string;
  sub?: string;
}) {
  const r = 78;
  const c = 2 * Math.PI * r;
  const clamped = Math.max(0, Math.min(100, value));
  const dash = (clamped / 100) * c * 0.78;
  const gap = c * 0.22;
  return (
    <div className="gauge" style={{ width: size, height: size }}>
      <svg viewBox="0 0 200 200" width={size} height={size} aria-hidden="true">
        <circle cx="100" cy="100" r="92" fill="none" stroke="rgba(255,255,255,0.05)" strokeWidth="1" strokeDasharray="1 6" />
        {Array.from({ length: 44 }, (_, i) => {
          const a = (i / 44) * Math.PI * 2 - Math.PI / 2;
          const r1 = 86;
          const r2 = i % 4 === 0 ? 91 : 88.5;
          const active = i / 44 <= clamped / 100;
          return (
            <line
              key={i}
              x1={(100 + Math.cos(a) * r1).toFixed(1)}
              y1={(100 + Math.sin(a) * r1).toFixed(1)}
              x2={(100 + Math.cos(a) * r2).toFixed(1)}
              y2={(100 + Math.sin(a) * r2).toFixed(1)}
              stroke={active ? color : 'rgba(255,255,255,0.14)'}
              strokeWidth={i % 4 === 0 ? 1.6 : 1}
              opacity={active ? 0.9 : 1}
            />
          );
        })}
        <circle cx="100" cy="100" r={r} fill="none" stroke="rgba(255,255,255,0.07)" strokeWidth="9" strokeDasharray={`${c * 0.78} ${c * 0.22}`} strokeLinecap="round" transform="rotate(129.6 100 100)" />
        <circle
          cx="100"
          cy="100"
          r={r}
          fill="none"
          stroke={color}
          strokeWidth="9"
          strokeDasharray={`${dash} ${c - dash + gap}`}
          strokeLinecap="round"
          transform="rotate(129.6 100 100)"
          style={{ transition: 'stroke-dasharray 600ms ease' }}
        />
        <circle cx="100" cy="100" r="60" fill="none" stroke="rgba(255,255,255,0.05)" strokeWidth="1" />
      </svg>
      <div className="gauge-center">
        <div className="gauge-value" style={{ color }}>{Math.round(clamped)}</div>
        <div className="gauge-label">{label}</div>
        {sub && <div className="gauge-sub">{sub}</div>}
      </div>
    </div>
  );
});
