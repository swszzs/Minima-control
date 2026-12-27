import type React from 'react';
import type {
  Capabilities,
  GameSession,
  Health,
  Library,
  LogEntry,
  Metrics,
  OverlayConfig,
  PageId,
  ProcessInfo,
  ProcessSummary,
  Scene,
  Settings,
  UpdateCheckResult,
} from './types';

export interface ConfirmOptions {
  title: string;
  eyebrow?: string;
  message?: React.ReactNode;
  details?: string[];
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: 'default' | 'danger' | 'lime';
  ackText?: string;
  /** 高危操作：即使关闭「危险操作二次确认」也必须弹窗确认 */
  force?: boolean;
}

export interface AppCtx {
  caps: Capabilities;
  settings: Settings;
  metrics: Metrics;
  history: Metrics[];
  scene: Scene;
  health: Health;
  logs: LogEntry[];
  library: Library;
  sessions: GameSession[];
  processes: ProcessInfo[];
  processSummary: ProcessSummary;
  unrestored: number;
  nowMs: number;
  updateSettings: (patch: Record<string, any>) => Promise<boolean>;
  setOverlay: (patch: Partial<OverlayConfig>) => Promise<void>;
  applyRecommended: () => void;
  confirm: (opts: ConfirmOptions) => Promise<boolean>;
  toast: (type: 'success' | 'error' | 'info' | 'warn', title: string, message?: string) => void;
  refreshHealth: () => Promise<void>;
  refreshChanges: () => Promise<void>;
  toggleGameMode: () => Promise<void>;
  navigate: (page: PageId) => void;
  reloadBootstrap: () => Promise<void>;
  updateInfo: UpdateCheckResult | null;
  updateChecking: boolean;
  updateInstalling: boolean;
  updateError: string | null;
  checkUpdate: (silent?: boolean) => Promise<UpdateCheckResult | null>;
}
