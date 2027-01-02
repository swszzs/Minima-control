export type PageId =
  | 'dashboard'
  | 'performance'
  | 'game'
  | 'startup'
  | 'cleanup'
  | 'debloat'
  | 'gpu'
  | 'memory'
  | 'network'
  | 'winupdate'
  | 'update'
  | 'settings';

export interface Capabilities {
  appVersion: string;
  osName: string;
  osBuild: number;
  osUbr: number;
  osDisplayVersion: string;
  osEdition: string;
  isWin11: boolean;
  isAdmin: boolean;
  cpuName: string;
  cpuVendor: string;
  cpuCores: number;
  cpuThreads: number;
  totalRamGb: number;
  gpuNames: string[];
  isLaptop: boolean;
  supportsEcoqos: boolean;
  supportsHags: boolean;
  supportsThermal: boolean;
  supportsNvidiaSmi: boolean;
  powerPlanGuid: string;
  powerPlanName: string;
  hostname: string;
  rulesDir: string;
}

export interface Modules {
  monitor: boolean;
  game: boolean;
  startup: boolean;
  cleanup: boolean;
  debloat: boolean;
  gpu: boolean;
  memory: boolean;
  network: boolean;
  winupdate: boolean;
}

export interface OverlayConfig {
  enabled: boolean;
  position: 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right' | string;
  metrics: string[];
  opacity: number;
}

export interface GameStrategy {
  ecoqosBackground: boolean;
  memoryTrim: boolean;
  highPerfPower: boolean;
  pauseMaintenance: boolean;
  muteNotifications: boolean;
  gpuPreference: boolean;
  disableFso: boolean;
  boostForeground: boolean;
}

export interface Settings {
  modules: Modules;
  autoStart: boolean;
  launchPage: PageId | string;
  confirmDangerous: boolean;
  overlay: OverlayConfig;
  autoGameMode: boolean;
  backgroundEcoqos: boolean;
  autoMaintenance: boolean;
  maintenanceIntervalMin: number;
  autoMemoryClean: boolean;
  memoryCleanThreshold: number;
  memoryCleanIntervalMin: number;
  memoryCleanMethods: string[];
  lastMemoryClean: number;
  game: GameStrategy;
  cleanupCategories: string[];
  createdPowerPlan: string;
  lastMaintenance: number;
  recommendedAppliedAt: number;
  updateFeedUrl: string;
  autoUpdate: boolean;
  windowsUpdatePaused: boolean;
}

export interface Metrics {
  ts: number;
  cpuUsage: number;
  cpuTemp: number | null;
  cpuFreqGhz: number;
  gpuUsage: number;
  gpuTemp: number | null;
  gpuPowerW: number | null;
  cpuPowerW: number | null;
  gpuName: string;
  memUsedGb: number;
  memTotalGb: number;
  memPercent: number;
  diskReadMbps: number;
  diskWriteMbps: number;
  netDownKbps: number;
  netUpKbps: number;
  netLossPct: number | null;
  netPingMs: number | null;
  acOnline: boolean;
  batteryPercent: number | null;
  processCount: number;
  ecoCount: number;
  fps: number | null;
  tempC: number | null;
}

export interface ForegroundInfo {
  pid: number;
  name: string;
  title: string;
  exe: string;
  hwnd: number;
}

export interface GameInfo {
  name: string;
  short: string;
  exe: string;
  pid: number;
  genre: string;
  publisher: string;
  startedAt: number;
}

export interface Scene {
  gameMode: boolean;
  manual: boolean;
  autoDetected: boolean;
  game: GameInfo | null;
  startedAt: number;
  foreground: ForegroundInfo;
  maintenancePaused: boolean;
  powerPlan: { guid: string; name: string; switched: boolean };
  notificationsMuted: boolean;
  ecoManaged: number;
  memoryTrimmed: number;
  autoDetect: boolean;
  strategy: GameStrategy;
  fps: number | null;
}

export interface ProcessInfo {
  pid: number;
  name: string;
  exe: string;
  cpu: number;
  memoryMb: number;
  isForeground: boolean;
  isGame: boolean;
  eco: boolean;
  protected: boolean;
  status: string;
  priority: string;
}

export interface ProcessSummary {
  total: number;
  eco: number;
  foregroundPid: number;
  gamePid: number;
}

export interface ProcessDelta {
  updated: ProcessInfo[];
  removed: number[];
  ts: number;
  summary: ProcessSummary;
}

export interface Health {
  score: number;
  parts: {
    startup: { score: number; enabled: number };
    services: { score: number; auto: number };
    privacy: { score: number; active: number; total: number };
    performance: { score: number };
  };
}

export interface GameRule {
  exe: string;
  name: string;
  short: string;
  genre: string;
  publisher: string;
  custom?: boolean;
}

export interface RuleFileState {
  file: string;
  label: string;
  exists: boolean;
  version: number;
  updated: string;
  count: number;
  customCount?: number;
  knownCount?: number;
}

export interface RulesSyncFileResult {
  file: string;
  label: string;
  status: 'updated' | 'upToDate' | 'error' | string;
  version: number;
  previousVersion: number;
  updated: string;
  count: number;
  message: string;
}

export interface RulesSyncResult {
  updated: boolean;
  version: number;
  library: Library;
  results: RulesSyncFileResult[];
  updatedFiles: string[];
  failedFiles: string[];
  errors: string[];
}

export interface Library {
  games: GameRule[];
  version: number;
  updated: string;
  note: string;
  rulesDir: string;
  appsCount: number;
  servicesWhitelist: number;
  gamesVersion: number;
  gamesUpdated: string;
  gamesCount: number;
  customGames: number;
  appsVersion: number;
  appsUpdated: string;
  appsNote: string;
  servicesVersion: number;
  servicesUpdated: string;
  servicesNote: string;
  servicesKnown: number;
  allDownloaded: boolean;
  lastSyncAt: number;
  files: {
    game: RuleFileState;
    apps: RuleFileState;
    services: RuleFileState;
  };
}

export interface GameSession {
  id: number;
  game: string;
  exe: string;
  startedAt: number;
  endedAt: number;
  durationSec: number;
  avgCpu: number;
  avgGpu: number;
  maxCpu: number;
  maxGpu: number;
  maxTemp: number;
  powerW: number;
  stutters: number;
  samples: number;
  autoDetected: boolean;
}

export interface ChangeRecord {
  id: number;
  ts: number;
  kind: string;
  target: string;
  label: string;
  before: unknown;
  after: unknown;
  restored: boolean;
}

export interface LogEntry {
  id: number;
  ts: number;
  level: 'info' | 'success' | 'warn' | 'error' | string;
  module: string;
  message: string;
}

export interface Bootstrap {
  capabilities: Capabilities;
  settings: Settings;
  metrics: Metrics;
  metricsHistory: Metrics[];
  scene: Scene;
  processes: ProcessInfo[];
  processSummary: ProcessSummary;
  logs: LogEntry[];
  health: Health;
  library: Library;
  sessions: GameSession[];
  changes: ChangeRecord[];
  unrestored: number;
  startedAt: number;
}

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  location: string;
  kind: string;
  enabled: boolean;
  canToggle: boolean;
  risk: string;
  desc: string;
  needsAdmin: boolean;
}

export interface StartupCounts {
  startupEnabled: number;
  autoServices: number;
  drivers: number;
  others: number;
  total: number;
}

export interface CleanupCategory {
  id: string;
  name: string;
  desc: string;
  risk: string;
  needsAdmin: boolean;
  recommended: boolean;
  bytes: number;
  files: number;
  exists: boolean;
}

export interface CleanupResult {
  freedBytes: number;
  deletedFiles: number;
  skippedFiles: number;
  durationMs: number;
  perCategory: CleanupCategory[];
}

export interface DebloatApp {
  name: string;
  fullName: string;
  family: string;
  version: string;
  displayName: string;
  category: string;
  risk: string;
  recommend: string;
  desc: string;
  critical: boolean;
  backgroundDisabled: boolean;
  icon?: string | null;
}

export interface DebloatData {
  apps: DebloatApp[];
  summary: { installed: number; removable: number; recommended: number; disabled: number; critical: number };
}

export interface PrivacyItem {
  id: string;
  name: string;
  desc: string;
  risk: string;
  needsAdmin: boolean;
  recommended: boolean;
  active: boolean;
  supported: boolean;
  note: string;
}

export interface GpuAdapter {
  name: string;
  vendor: string;
  vendorLabel: string;
  driverVersion: string;
  vramGb: number;
  deviceId: string;
}

export interface GpuInfo {
  adapters: GpuAdapter[];
  hags: { supported: boolean; enabled: boolean; value: number | null; requiresReboot: boolean; desc: string };
  vendorPanels: { id: string; label: string; available: boolean }[];
  preferences: { exe: string; value: string; mode: string }[];
  fsoEntries: { exe: string; value: string; fsoDisabled: boolean }[];
  graphicsKey: string;
}

export interface MemoryInfo {
  totalGb: number;
  usedGb: number;
  percent: number;
  cachedGb: number;
  commitUsedGb: number;
  commitLimitGb: number;
  topProcesses: { pid: number; name: string; memoryMb: number; cpu: number; protected: boolean; status: string }[];
  disks: { mount: string; name: string; totalGb: number; freeGb: number }[];
  isAdmin: boolean;
}

export interface MemoryBoostResult {
  beforeUsedGb: number;
  afterUsedGb: number;
  freedMb: number;
  trimmed: number;
  standbyPurged: boolean;
  standbyMessage?: string | null;
  methods: { key: string; label: string; ok: boolean; message: string }[];
  note: string;
}

export interface DnsPreset {
  id: string;
  name: string;
  servers: string[];
  serversV6?: string[];
  region: string;
  desc: string;
}

export interface NetworkTweak {
  id: string;
  name: string;
  desc: string;
  risk: string;
  needsAdmin: boolean;
  active: boolean;
  note: string;
}

export interface NetworkInfo {
  ok: boolean;
  alias: string;
  index: number;
  guid: string;
  status: string;
  linkSpeed: string;
  ip: string;
  ip6?: string;
  dns: string[];
  dns6?: string[];
  dhcp: boolean;
  dhcp6?: boolean;
  presets: DnsPreset[];
  tweaks: NetworkTweak[];
  isAdmin: boolean;
  error?: string;
}

export interface WinUpdateRegistry {
  pauseUpdatesStartTime: string | null;
  pauseUpdatesExpiryTime: string | null;
  pauseFeatureUpdatesStartTime: string | null;
  pauseFeatureUpdatesEndTime: string | null;
  pauseQualityUpdatesStartTime: string | null;
  pauseQualityUpdatesEndTime: string | null;
  flightSettingsMaxPauseDays: number | null;
  policyNoAutoUpdate: boolean;
}

export interface WinUpdateInfo {
  supported: boolean;
  isAdmin: boolean;
  osName: string;
  osBuild: number;
  osDisplayVersion: string;
  osEdition: string;
  isHome: boolean;
  legacy: boolean;
  strategy: string;
  strategyLabel: string;
  autoRenew: boolean;
  paused: boolean;
  farFuture: boolean;
  needsRenew: boolean;
  pauseExpiry: string | null;
  targetDate: string;
  policyNoAutoUpdate: boolean;
  policyApplicable: boolean;
  uxKey: string;
  policyKey: string;
  registry: WinUpdateRegistry;
}

export interface UpdateLatest {
  version: string;
  versionCode: number;
  pkgUrl: string;
  sha256: string;
  size: number;
  releaseTime: string;
  notes?: string[];
}

export interface UpdateCheckResult {
  currentVersion: string;
  currentVersionCode: number;
  latest: UpdateLatest;
  hasUpdate: boolean;
}

export interface ToastItem {
  id: number;
  type: 'success' | 'error' | 'info' | 'warn';
  title: string;
  message?: string;
}
