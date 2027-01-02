import React from 'react';

/**
 * Minima Glyph —— 本项目自绘的线性双色（line + duotone）图标集。
 * 统一规格：24×24 网格、1.75 描边、圆角端点与连接、主形下方叠加 15% 同色衬底。
 * 替代第三方图标库，风格与 Minima 的深靛紫 / 品红视觉体系保持一致。
 */
export type IconProps = Omit<React.SVGProps<SVGSVGElement>, 'children'> & {
  size?: number | string;
};
export type IconComponent = React.ComponentType<IconProps>;

function glyph(displayName: string, body: React.ReactNode): IconComponent {
  const Icon: IconComponent = ({ size = 16, strokeWidth = 1.75, ...rest }) => (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...rest}
    >
      {body}
    </svg>
  );
  Icon.displayName = displayName;
  return Icon;
}

/* ---------------- 导航 / 布局 ---------------- */

export const LayoutDashboard = glyph('LayoutDashboard', (
  <>
    <path d="M9.8 11.2h10.4v6a3.2 3.2 0 0 1-3.2 3.2H9.8Z" fill="currentColor" fillOpacity=".14" stroke="none" />
    <rect x="3.4" y="3.4" width="17.2" height="17.2" rx="3.4" />
    <path d="M9.4 3.6v16.8M9.4 11.2h11" />
  </>
));

export const Activity = glyph('Activity', (
  <>
    <path d="M2.8 12.2h4l2.6-7 4.2 13.6 2.6-6.6h4.9" />
    <circle cx="2.8" cy="12.2" r=".9" fill="currentColor" stroke="none" />
  </>
));

export const Gamepad2 = glyph('Gamepad2', (
  <>
    <path
      d="M7.3 7.6h9.4a4.9 4.9 0 0 1 4.8 4l.55 3.3a2.95 2.95 0 0 1-5.3 2.2l-1-1.25H8.25l-1 1.25a2.95 2.95 0 0 1-5.3-2.2l.55-3.3a4.9 4.9 0 0 1 4.8-4Z"
      fill="currentColor"
      fillOpacity=".15"
    />
    <path d="M7.6 10.7v3.2M6 12.3h3.2" />
    <circle cx="15.3" cy="11.2" r=".95" fill="currentColor" stroke="none" />
    <circle cx="17.5" cy="13.4" r=".95" fill="currentColor" stroke="none" />
  </>
));

export const Rocket = glyph('Rocket', (
  <g transform="rotate(42 12 12)">
    <path
      d="M12 2.6c2.7 2 4.1 5.1 4.1 8.5 0 1.8-.45 3.5-1.2 5H9.1a10.8 10.8 0 0 1-1.2-5c0-3.4 1.4-6.5 4.1-8.5Z"
      fill="currentColor"
      fillOpacity=".16"
    />
    <circle cx="12" cy="9.4" r="1.75" />
    <path d="M9.2 15.8 6.9 19.4l3-.9M14.8 15.8l2.3 3.6-3-.9" />
    <path d="M12 17.6v2.7" />
  </g>
));

export const Trash2 = glyph('Trash2', (
  <>
    <path d="M6.1 6.6l.9 12.1a2.1 2.1 0 0 0 2.1 1.9h6a2.1 2.1 0 0 0 2.1-1.9l.9-12.1" fill="currentColor" fillOpacity=".12" />
    <path d="M4 6.6h16M9.4 6.6V4.8a1.4 1.4 0 0 1 1.4-1.4h2.4a1.4 1.4 0 0 1 1.4 1.4v1.8M10 10.6v5.8M14 10.6v5.8" />
  </>
));

export const PackageX = glyph('PackageX', (
  <>
    <path d="M12 3 20.5 7.4v9L12 20.8 3.5 16.4v-9Z" fill="currentColor" fillOpacity=".13" />
    <path d="M3.5 7.4 12 11.9l8.5-4.5M9.5 13.9l5 5M14.5 13.9l-5 5" />
  </>
));

export const Monitor = glyph('Monitor', (
  <>
    <rect x="2.9" y="3.9" width="18.2" height="12.2" rx="2.8" fill="currentColor" fillOpacity=".13" />
    <path d="M12 16.1v3.8M8.6 19.9h6.8" />
  </>
));

export const MemoryStick = glyph('MemoryStick', (
  <>
    <rect x="3" y="6.6" width="18" height="11" rx="2.4" fill="currentColor" fillOpacity=".13" />
    <rect x="6.8" y="9.6" width="3.4" height="4.8" rx=".9" />
    <path d="M13 10.4h4.6M13 13.8h4.6M6.6 17.6V20M10 17.6V20M14 17.6V20M17.4 17.6V20" />
  </>
));

export const Wifi = glyph('Wifi', (
  <>
    <path d="M2.8 9.1a13.4 13.4 0 0 1 18.4 0M6.2 12.7a8.6 8.6 0 0 1 11.6 0M9.5 16.1a4 4 0 0 1 5 0" />
    <circle cx="12" cy="19.1" r="1.15" fill="currentColor" stroke="none" />
  </>
));

export const RefreshCw = glyph('RefreshCw', (
  <>
    <path d="M19.8 4.4v4.7h-4.7" />
    <path d="M19.6 9.1A8.2 8.2 0 0 0 5.4 7" />
    <path d="M4.2 19.6v-4.7h4.7" />
    <path d="M4.4 14.9a8.2 8.2 0 0 0 14.2 2.1" />
  </>
));

export const Download = glyph('Download', (
  <>
    <path d="M12 4v11.6M7.5 11.2 12 15.7l4.5-4.5" />
    <path d="M4.4 19.6h15.2" />
  </>
));

export const Settings = glyph('Settings', (
  <>
    <circle cx="12" cy="12" r="6.1" />
    <circle cx="12" cy="12" r="2.6" fill="currentColor" fillOpacity=".25" />
    <path d="M19.9 12h1.5M4.1 12H2.6M12 4.1V2.6M12 19.9v1.5M17.59 17.59l1.06 1.06M6.41 6.41 5.35 5.35M17.59 6.41l1.06-1.06M6.41 17.59l-1.06 1.06" />
  </>
));

/* ---------------- 状态 / 提示 ---------------- */

export const AlertTriangle = glyph('AlertTriangle', (
  <>
    <path
      d="M10.7 4.6 3.1 17.9A1.5 1.5 0 0 0 4.4 20.2h15.2a1.5 1.5 0 0 0 1.3-2.3L13.3 4.6a1.5 1.5 0 0 0-2.6 0Z"
      fill="currentColor"
      fillOpacity=".14"
    />
    <path d="M12 9.4v4.4" />
    <circle cx="12" cy="16.9" r=".95" fill="currentColor" stroke="none" />
  </>
));

export const Info = glyph('Info', (
  <>
    <circle cx="12" cy="12" r="8.7" fill="currentColor" fillOpacity=".12" />
    <path d="M12 11v5.3" />
    <circle cx="12" cy="7.9" r="1" fill="currentColor" stroke="none" />
  </>
));

export const Check = glyph('Check', <path d="M4.6 12.6 9.4 17.4 19.4 6.6" />);

export const CheckCircle2 = glyph('CheckCircle2', (
  <>
    <circle cx="12" cy="12" r="8.7" fill="currentColor" fillOpacity=".12" />
    <path d="M8.1 12.3l2.8 2.8 5.2-5.6" />
  </>
));

export const Ban = glyph('Ban', (
  <>
    <circle cx="12" cy="12" r="8.6" fill="currentColor" fillOpacity=".1" />
    <path d="M5.9 5.9l12.2 12.2" />
  </>
));

export const Lock = glyph('Lock', (
  <>
    <rect x="4.8" y="10.4" width="14.4" height="10.2" rx="2.8" fill="currentColor" fillOpacity=".15" />
    <path d="M8 10.4V7.8a4 4 0 0 1 8 0v2.6" />
    <circle cx="12" cy="15.2" r="1.35" />
    <path d="M12 16.3v1.9" />
  </>
));

export const Shield = glyph('Shield', (
  <path d="M12 3.1 19.7 5.9v5.7c0 4.4-3 7.7-7.7 9.3-4.7-1.6-7.7-4.9-7.7-9.3V5.9Z" fill="currentColor" fillOpacity=".13" />
));

export const ShieldAlert = glyph('ShieldAlert', (
  <>
    <path d="M12 3.1 19.7 5.9v5.7c0 4.4-3 7.7-7.7 9.3-4.7-1.6-7.7-4.9-7.7-9.3V5.9Z" fill="currentColor" fillOpacity=".13" />
    <path d="M12 8.2v4.4" />
    <circle cx="12" cy="15.5" r=".95" fill="currentColor" stroke="none" />
  </>
));

export const ShieldCheck = glyph('ShieldCheck', (
  <>
    <path d="M12 3.1 19.7 5.9v5.7c0 4.4-3 7.7-7.7 9.3-4.7-1.6-7.7-4.9-7.7-9.3V5.9Z" fill="currentColor" fillOpacity=".13" />
    <path d="M8.7 12.1l2.3 2.3 4.3-4.6" />
  </>
));

export const EyeOff = glyph('EyeOff', (
  <>
    <path d="M10.2 5.4A9.6 9.6 0 0 1 12 5.2c5.5 0 9 6.8 9 6.8a16 16 0 0 1-2.4 3.3M6.5 6.8A16.3 16.3 0 0 0 3 12s3.5 6.8 9 6.8c1.5 0 2.9-.36 4.1-1" />
    <path d="M9.9 9.9a3 3 0 0 0 4.2 4.2" />
    <path d="M4 4l16 16" />
  </>
));

/* ---------------- 箭头 / 方向 ---------------- */

export const ChevronDown = glyph('ChevronDown', <path d="M6.2 9.2 12 15l5.8-5.8" />);
export const ChevronRight = glyph('ChevronRight', <path d="M9.2 6.2 15 12l-5.8 5.8" />);
export const ArrowRight = glyph('ArrowRight', <path d="M4 12h15.2M13.2 6 19.2 12l-6 6" />);
export const ArrowUpRight = glyph('ArrowUpRight', <path d="M7.2 16.8 16.8 7.2M8.8 7.2h8v8" />);
export const ExternalLink = glyph('ExternalLink', (
  <>
    <path d="M14 4.2h5.8V10" />
    <path d="M19.8 4.2 11.6 12.4" />
    <path d="M10.4 5.6H6.9A2.5 2.5 0 0 0 4.4 8.1v9a2.5 2.5 0 0 0 2.5 2.5h9a2.5 2.5 0 0 0 2.5-2.5v-3.5" />
  </>
));

/* ---------------- 操作 ---------------- */

export const Search = glyph('Search', (
  <>
    <circle cx="10.8" cy="10.8" r="6.6" fill="currentColor" fillOpacity=".12" />
    <path d="M15.7 15.7 20.3 20.3" />
  </>
));

export const Plus = glyph('Plus', <path d="M12 5v14M5 12h14" />);
export const X = glyph('X', <path d="M6.2 6.2 17.8 17.8M17.8 6.2 6.2 17.8" />);
export const Play = glyph('Play', (
  <path
    d="M8.3 5.2v13.6a.9.9 0 0 0 1.4.75l10.8-6.8a.9.9 0 0 0 0-1.5L9.7 4.45a.9.9 0 0 0-1.4.75Z"
    fill="currentColor"
    fillOpacity=".17"
  />
));
export const Square = glyph('Square', <rect x="4.6" y="4.6" width="14.8" height="14.8" rx="3.4" fill="currentColor" fillOpacity=".18" />);

export const RotateCcw = glyph('RotateCcw', (
  <>
    <path d="M4 4.6v4.8h4.8" />
    <path d="M4.5 9.4A8.2 8.2 0 1 1 6.4 17.6" />
  </>
));

export const Recycle = glyph('Recycle', (
  <>
    <path d="M4.6 10.4a7.6 7.6 0 0 1 14-2.2M19.4 13.6a7.6 7.6 0 0 1-14 2.2" />
    <path d="M18.8 4.3v4h-4M5.2 19.7v-4h4" />
  </>
));

export const Loader2 = glyph('Loader2', (
  <>
    <path d="M12 3.2a8.8 8.8 0 1 1-8.5 11" />
    <path d="M12 20.8a8.8 8.8 0 0 1-5-1.6" opacity=".35" />
  </>
));

export const Power = glyph('Power', (
  <>
    <path d="M12 3.2v8.4" />
    <path d="M7.3 6.3a7.6 7.6 0 1 0 9.4 0" />
  </>
));

export const Sparkles = glyph('Sparkles', (
  <>
    <path
      d="M11 4.4C11.55 6.7 12.5 7.65 14.8 8.2 12.5 8.75 11.55 9.7 11 12 10.45 9.7 9.5 8.75 7.2 8.2 9.5 7.65 10.45 6.7 11 4.4Z"
      fill="currentColor"
      fillOpacity=".22"
    />
    <path
      d="M17.4 12.6C17.8 14.3 18.5 15 20.2 15.4 18.5 15.8 17.8 16.5 17.4 18.2 17 16.5 16.3 15.8 14.6 15.4 16.3 15 17 14.3 17.4 12.6Z"
      fill="currentColor"
      fillOpacity=".22"
    />
    <path d="M6.2 13.9v4.2M4.1 16h4.2" />
  </>
));

/* ---------------- 设备 / 硬件 ---------------- */

export const Cpu = glyph('Cpu', (
  <>
    <rect x="6.4" y="6.4" width="11.2" height="11.2" rx="2.6" fill="currentColor" fillOpacity=".15" />
    <rect x="9.8" y="9.8" width="4.4" height="4.4" rx="1.1" />
    <path d="M9.6 3v3.4M14.4 3v3.4M9.6 17.6V21M14.4 17.6V21M3 9.6h3.4M3 14.4h3.4M17.6 9.6H21M17.6 14.4H21" />
  </>
));

export const Gauge = glyph('Gauge', (
  <>
    <path d="M4.1 18a9.2 9.2 0 1 1 15.8 0" />
    <path d="M12 13.8l4.4-3.9" />
    <circle cx="12" cy="14" r="1.7" fill="currentColor" fillOpacity=".28" />
    <circle cx="12" cy="14" r="1" fill="currentColor" stroke="none" />
  </>
));

export const HardDrive = glyph('HardDrive', (
  <>
    <rect x="3" y="6.2" width="18" height="11.6" rx="3" fill="currentColor" fillOpacity=".13" />
    <path d="M6.4 14.4h4.2" />
    <circle cx="16.8" cy="14.4" r="1" fill="currentColor" stroke="none" />
  </>
));

export const Database = glyph('Database', (
  <>
    <ellipse cx="12" cy="6.2" rx="7.6" ry="3" fill="currentColor" fillOpacity=".18" />
    <path d="M4.4 6.2v11.2c0 1.65 3.4 3 7.6 3s7.6-1.35 7.6-3V6.2" />
    <path d="M4.4 11.8c0 1.65 3.4 3 7.6 3s7.6-1.35 7.6-3" />
  </>
));

export const Server = glyph('Server', (
  <>
    <rect x="3.2" y="4" width="17.6" height="6.8" rx="2.2" fill="currentColor" fillOpacity=".14" />
    <rect x="3.2" y="13.2" width="17.6" height="6.8" rx="2.2" />
    <circle cx="7.2" cy="7.4" r=".95" fill="currentColor" stroke="none" />
    <circle cx="7.2" cy="16.6" r=".95" fill="currentColor" stroke="none" />
    <path d="M10.8 7.4h6M10.8 16.6h6" />
  </>
));

export const Network = glyph('Network', (
  <>
    <path d="M11 7 6.1 16.4M13 7l4.9 9.4M7.4 18.6h9.2" />
    <circle cx="12" cy="4.9" r="2.4" fill="currentColor" fillOpacity=".3" />
    <circle cx="5" cy="18.6" r="2.4" fill="currentColor" fillOpacity=".3" />
    <circle cx="19" cy="18.6" r="2.4" fill="currentColor" fillOpacity=".3" />
  </>
));

export const Globe = glyph('Globe', (
  <>
    <circle cx="12" cy="12" r="8.6" fill="currentColor" fillOpacity=".1" />
    <ellipse cx="12" cy="12" rx="3.7" ry="8.6" />
    <path d="M3.6 9.4h16.8M3.6 14.6h16.8" />
  </>
));

export const Thermometer = glyph('Thermometer', (
  <>
    <path
      d="M10.6 14.2V5.4a1.4 1.4 0 0 1 2.8 0v8.8a4.1 4.1 0 1 1-2.8 0Z"
      fill="currentColor"
      fillOpacity=".14"
    />
    <path d="M12 16.9V9.9M16.4 8.3h2.2M16.4 11.5h1.5" />
  </>
));

export const Timer = glyph('Timer', (
  <>
    <circle cx="12" cy="13.5" r="7.3" fill="currentColor" fillOpacity=".12" />
    <path d="M9.7 2.9h4.6M12 2.9v3.3M18.3 6.6l1.7-1.7M12 13.5V9.6M12 13.5l2.7 1.6" />
  </>
));

export const Calendar = glyph('Calendar', (
  <>
    <path d="M3.4 7.8a3.2 3.2 0 0 1 3.2-3.2h10.8a3.2 3.2 0 0 1 3.2 3.2v2H3.4Z" fill="currentColor" fillOpacity=".15" stroke="none" />
    <rect x="3.4" y="4.6" width="17.2" height="16" rx="3.2" />
    <path d="M3.4 9.8h17.2M8 2.8v3.2M16 2.8v3.2" />
  </>
));

export const Clock = glyph('Clock', (
  <>
    <circle cx="12" cy="12" r="8.7" fill="currentColor" fillOpacity=".12" />
    <path d="M12 7.2v5l3.4 2.1" />
  </>
));

/* ---------------- 内容 / 文件 ---------------- */

export const FileText = glyph('FileText', (
  <>
    <path d="M7 3.4h6.2l5.4 5.4V18a2.6 2.6 0 0 1-2.6 2.6H7A2.6 2.6 0 0 1 4.4 18V6A2.6 2.6 0 0 1 7 3.4Z" fill="currentColor" fillOpacity=".12" />
    <path d="M13.2 3.4v5.4h5.4M8.4 12.4h7.2M8.4 15.9h4.6" />
  </>
));

export const FileCheck2 = glyph('FileCheck2', (
  <>
    <path d="M7 3.4h6.2l5.4 5.4V18a2.6 2.6 0 0 1-2.6 2.6H7A2.6 2.6 0 0 1 4.4 18V6A2.6 2.6 0 0 1 7 3.4Z" fill="currentColor" fillOpacity=".12" />
    <path d="M13.2 3.4v5.4h5.4" />
    <path d="M8.4 14.1l2.4 2.4 4.4-4.8" />
  </>
));

export const FolderOpen = glyph('FolderOpen', (
  <>
    <path d="M3.4 16.8V6.9A2 2 0 0 1 5.4 4.9h3.8l2.1 2.2h5.9a2 2 0 0 1 2 2v1.6" />
    <path
      d="M3.6 19.4 5.9 12.4a1.8 1.8 0 0 1 1.7-1.2h12.7a1 1 0 0 1 .95 1.32l-2 6.9a1.8 1.8 0 0 1-1.73 1.28H4.75a1.25 1.25 0 0 1-1.15-1.3Z"
      fill="currentColor"
      fillOpacity=".15"
    />
  </>
));

export const Image = glyph('Image', (
  <>
    <rect x="3.4" y="4.4" width="17.2" height="15.2" rx="3.2" fill="currentColor" fillOpacity=".12" />
    <circle cx="8.6" cy="9.6" r="1.6" />
    <path d="M3.8 17.8l4.9-4.7 3.4 3.1 2.7-2.5 5 4.3" />
  </>
));

export const Layers = glyph('Layers', (
  <>
    <path d="M12 3.6 20.5 8 12 12.4 3.5 8Z" fill="currentColor" fillOpacity=".18" />
    <path d="M3.5 12.2 12 16.6l8.5-4.4M3.5 16.3 12 20.7l8.5-4.4" />
  </>
));

export const PictureInPicture2 = glyph('PictureInPicture2', (
  <>
    <rect x="2.9" y="4.4" width="18.2" height="15.2" rx="3" fill="currentColor" fillOpacity=".1" />
    <rect x="11.2" y="11" width="7.8" height="5.8" rx="1.5" fill="currentColor" fillOpacity=".32" />
  </>
));

/* ---------------- 功能图标 ---------------- */

export const Leaf = glyph('Leaf', (
  <>
    <path d="M5.2 18.9C4.9 10.6 9.6 5 19.3 4.5c.4 9.7-5.2 14.4-13.5 14.7Z" fill="currentColor" fillOpacity=".15" />
    <path d="M5.6 19C8.6 14.4 12.2 11 16.4 8.6" />
  </>
));

export const Zap = glyph('Zap', (
  <path
    d="M13.1 2.9 5.2 13.4a.65.65 0 0 0 .52 1.05h4.5l-.82 6.65 7.9-10.5a.65.65 0 0 0-.52-1.05h-4.5Z"
    fill="currentColor"
    fillOpacity=".17"
  />
));

export const Wrench = glyph('Wrench', (
  <g transform="rotate(42 12 12)">
    <path d="M12 11.2v8.9" strokeWidth="3" />
    <path d="M9.35 4.75a3.9 3.9 0 1 0 5.3 0" />
  </g>
));

export const Eraser = glyph('Eraser', (
  <>
    <g transform="rotate(-45 12 12)">
      <rect x="4.4" y="8.6" width="15.2" height="6.8" rx="1.8" fill="currentColor" fillOpacity=".15" />
      <path d="M10.2 8.6v6.8" />
    </g>
    <path d="M4.5 19.5h15" />
  </>
));

export const Trophy = glyph('Trophy', (
  <>
    <path d="M8 4.1h8v4.7a4 4 0 0 1-8 0Z" fill="currentColor" fillOpacity=".15" />
    <path d="M8 5.6H5.5a.9.9 0 0 0-.9.9c0 2 1.4 3.6 3.5 3.9M16 5.6h2.5a.9.9 0 0 1 .9.9c0 2-1.4 3.6-3.5 3.9" />
    <path d="M12 12.9v3.9" />
    <path d="M8.5 20.2h7M9.9 20.2c0-2 .9-3.4 2.1-3.4s2.1 1.4 2.1 3.4" />
  </>
));

export const Bug = glyph('Bug', (
  <>
    <path d="M8.6 10.2a3.4 3.4 0 0 1 6.8 0v4.4a3.4 3.4 0 0 1-6.8 0Z" fill="currentColor" fillOpacity=".16" />
    <path d="M9.4 6.4 8 4.2M14.6 6.4 16 4.2M8.6 10.8H4.6M8.6 14.6H5.2M15.4 10.8h4M15.4 14.6h3.4" />
  </>
));

export const Skull = glyph('Skull', (
  <>
    <path
      d="M12 3.4a7.6 7.6 0 0 0-7.6 7.6c0 2.3 1 4.1 2.7 5.3v2a1.9 1.9 0 0 0 1.9 1.9h6a1.9 1.9 0 0 0 1.9-1.9v-2c1.7-1.2 2.7-3 2.7-5.3A7.6 7.6 0 0 0 12 3.4Z"
      fill="currentColor"
      fillOpacity=".14"
    />
    <circle cx="9.3" cy="11.6" r="1.7" fill="currentColor" stroke="none" />
    <circle cx="14.7" cy="11.6" r="1.7" fill="currentColor" stroke="none" />
    <path d="M12 14.3l-1.05 2h2.1Z" fill="currentColor" stroke="none" />
    <path d="M10.2 20.2v-1.9M13.8 20.2v-1.9" />
  </>
));
