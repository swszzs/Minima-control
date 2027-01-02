// 浏览器预览 / UI 自动化测试用的模拟后端。打包进真实 WebView 时不会启用（window.ipc 存在）。
type Emitter = (name: string, payload: any) => void;

let emit: Emitter = () => {};
const nowSec = () => Math.floor(Date.now() / 1000);
const nowMs = () => Date.now();
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

const caps = {
  appVersion: '0.1.18',
  osName: 'Windows 11',
  osBuild: 26200,
  osUbr: 7623,
  osDisplayVersion: '25H2',
  osEdition: 'Professional',
  isWin11: true,
  isAdmin: true,
  cpuName: 'AMD Ryzen 9 8945HX with Radeon Graphics',
  cpuVendor: 'AuthenticAMD',
  cpuCores: 16,
  cpuThreads: 32,
  totalRamGb: 31.2,
  gpuNames: ['NVIDIA GeForce RTX 5060 Laptop GPU', 'AMD Radeon(TM) 610M'],
  isLaptop: true,
  supportsEcoqos: true,
  supportsHags: true,
  supportsThermal: true,
  supportsNvidiaSmi: true,
  powerPlanGuid: '381b4222-f694-41f0-9685-ff5bb260df2e',
  powerPlanName: '平衡',
  hostname: 'MINIMA-LAPTOP',
  rulesDir: 'C:\\Users\\User\\AppData\\Local\\Minima\\rules',
};

const defaultSettings = {
  modules: { monitor: true, game: true, startup: true, cleanup: true, debloat: true, gpu: true, memory: true, network: true, winupdate: true },
  autoStart: true,
  launchPage: 'dashboard',
  confirmDangerous: true,
  overlay: { enabled: false, position: 'top-right', metrics: ['cpu', 'gpu', 'ram', 'fps', 'temp', 'cpupower', 'gpupower'], opacity: 0.92 },
  autoGameMode: false,
  backgroundEcoqos: false,
  autoMaintenance: false,
  maintenanceIntervalMin: 60,
  autoMemoryClean: false,
  memoryCleanThreshold: 90,
  memoryCleanIntervalMin: 30,
  memoryCleanMethods: [],
  lastMemoryClean: 0,
  game: {
    ecoqosBackground: false,
    memoryTrim: false,
    highPerfPower: false,
    pauseMaintenance: false,
    muteNotifications: false,
    gpuPreference: false,
    disableFso: false,
    boostForeground: false,
  },
  cleanupCategories: ['userTemp', 'winTemp', 'updateCache', 'deliveryOpt', 'crashDumps', 'thumbCache', 'recycleBin'],
  createdPowerPlan: '',
  lastMaintenance: 0,
  recommendedAppliedAt: 0,
  updateFeedUrl: '',
  autoUpdate: false,
  windowsUpdatePaused: false,
};

const recommendedGame = {
  ecoqosBackground: true,
  memoryTrim: true,
  highPerfPower: true,
  pauseMaintenance: true,
  muteNotifications: false,
  gpuPreference: true,
  disableFso: false,
  boostForeground: true,
};

let settings: any = clone(defaultSettings);

let metrics: any = {
  ts: nowMs(),
  cpuUsage: 18.4,
  cpuTemp: 52,
  cpuFreqGhz: 4.26,
  gpuUsage: 7.0,
  gpuTemp: 44,
  gpuPowerW: 18.5,
  cpuPowerW: 22.4,
  gpuName: 'NVIDIA GeForce RTX 5060 Laptop GPU',
  memUsedGb: 13.2,
  memTotalGb: 31.2,
  memPercent: 42.3,
  diskReadMbps: 12.4,
  diskWriteMbps: 3.1,
  netDownKbps: 128.4,
  netUpKbps: 24.6,
  netLossPct: 0,
  netPingMs: 12.5,
  acOnline: true,
  batteryPercent: 100,
  processCount: 248,
  ecoCount: 1,
  fps: null,
  tempC: 52,
};

function makeHistory() {
  const arr: any[] = [];
  for (let i = 59; i >= 0; i--) {
    const t = i / 59;
    const wave = Math.sin(t * Math.PI * 3.2);
    const spike = i === 34 ? 26 : i === 35 ? 18 : i === 12 ? 14 : 0;
    const cpu = Math.max(4, 16 + wave * 7 + (Math.random() - 0.5) * 9 + spike);
    const gpu = Math.max(2, 6 + Math.sin(t * Math.PI * 2.1 + 1) * 4 + (Math.random() - 0.5) * 5 + (i === 34 ? 22 : 0));
    const mem = 41.2 + t * 1.1 + (Math.random() - 0.5) * 0.5;
    const down = Math.max(4, 120 + Math.sin(t * 12) * 60 + Math.random() * 90 + (i === 20 ? 680 : 0));
    const up = Math.max(2, 22 + Math.random() * 30 + (i === 20 ? 160 : 0));
    arr.push({
      ts: nowMs() - i * 1000,
      cpuUsage: +cpu.toFixed(1),
      cpuTemp: Math.round(48 + cpu * 0.28),
      cpuFreqGhz: 4.1 + Math.random() * 0.3,
      gpuUsage: +gpu.toFixed(1),
      gpuTemp: Math.round(40 + gpu * 0.35),
      gpuPowerW: +(15 + gpu * 0.8).toFixed(1),
      cpuPowerW: +(12 + cpu * 0.35).toFixed(1),
      gpuName: metrics.gpuName,
      memUsedGb: +(31.2 * mem / 100).toFixed(1),
      memTotalGb: 31.2,
      memPercent: +mem.toFixed(1),
      diskReadMbps: +(8 + Math.random() * 26).toFixed(1),
      diskWriteMbps: +(1 + Math.random() * 9).toFixed(1),
      netDownKbps: +down.toFixed(1),
      netUpKbps: +up.toFixed(1),
      netLossPct: 0,
      netPingMs: 12.5,
      acOnline: true,
      batteryPercent: 100,
      processCount: 248,
      ecoCount: 1,
      fps: null,
      tempC: Math.round(48 + cpu * 0.28),
    });
  }
  return arr;
}

let metricsHistory: any[] = makeHistory();

let foreground = { pid: 4820, name: 'msedge.exe', title: 'NVIDIA GeForce RTX 5060 Laptop GPU — 规格参数', exe: 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe', hwnd: 0 };

let scene: any = {
  gameMode: false,
  manual: false,
  autoDetected: false,
  game: null,
  startedAt: 0,
  foreground,
  maintenancePaused: false,
  powerPlan: { guid: caps.powerPlanGuid, name: '平衡', switched: false },
  notificationsMuted: false,
  ecoManaged: 1,
  memoryTrimmed: 0,
  autoDetect: true,
  strategy: clone(settings.game),
  fps: null,
};

const baseProcs: any[] = [
  { pid: 4820, name: 'msedge.exe', exe: 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe', cpu: 6.4, memoryMb: 842.6, isForeground: true, isGame: false, eco: false, protected: false, status: 'foreground', priority: 'normal' },
  { pid: 9312, name: 'Code.exe', exe: 'C:\\Users\\User\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe', cpu: 3.1, memoryMb: 512.4, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 7128, name: 'WeChat.exe', exe: 'C:\\Program Files\\Tencent\\WeChat\\WeChat.exe', cpu: 1.8, memoryMb: 428.2, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 6410, name: 'QQ.exe', exe: 'C:\\Program Files\\Tencent\\QQNT\\QQ.exe', cpu: 1.2, memoryMb: 386.8, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 11044, name: 'OneDrive.exe', exe: 'C:\\Users\\User\\AppData\\Local\\Microsoft\\OneDrive\\OneDrive.exe', cpu: 0.2, memoryMb: 86.4, isForeground: false, isGame: false, eco: true, protected: false, status: 'eco', priority: 'below' },
  { pid: 3388, name: 'Steam.exe', exe: 'C:\\Program Files (x86)\\Steam\\Steam.exe', cpu: 0.7, memoryMb: 312.5, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 1204, name: 'explorer.exe', exe: 'C:\\Windows\\explorer.exe', cpu: 0.9, memoryMb: 168.3, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 2360, name: 'dwm.exe', exe: 'C:\\Windows\\System32\\dwm.exe', cpu: 1.6, memoryMb: 142.7, isForeground: false, isGame: false, eco: false, protected: true, status: 'system', priority: 'high' },
  { pid: 2216, name: 'svchost.exe', exe: 'C:\\Windows\\System32\\svchost.exe', cpu: 0.6, memoryMb: 96.1, isForeground: false, isGame: false, eco: false, protected: true, status: 'system', priority: 'normal' },
  { pid: 5188, name: 'SearchHost.exe', exe: 'C:\\Windows\\SystemApps\\MicrosoftWindows.SearchHost_cw5n1h2txyewy\\SearchHost.exe', cpu: 0.3, memoryMb: 124.9, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 9064, name: 'Wallpaper Engine.exe', exe: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\wallpaper_engine\\wallpaper64.exe', cpu: 2.4, memoryMb: 218.6, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 4180, name: 'MsMpEng.exe', exe: 'C:\\ProgramData\\Microsoft\\Windows Defender\\Platform\\4.18.25010.7-0\\MsMpEng.exe', cpu: 0.4, memoryMb: 206.3, isForeground: false, isGame: false, eco: false, protected: true, status: 'system', priority: 'normal' },
  { pid: 7740, name: 'Discord.exe', exe: 'C:\\Users\\User\\AppData\\Local\\Discord\\app-1.0.9188\\Discord.exe', cpu: 1.1, memoryMb: 276.2, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 3084, name: 'NVIDIA Overlay.exe', exe: 'C:\\Program Files\\NVIDIA Corporation\\NVIDIA Overlay\\NVIDIA Overlay.exe', cpu: 0.2, memoryMb: 48.2, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
  { pid: 8840, name: 'Minima.exe', exe: 'C:\\Users\\User\\AppData\\Local\\Programs\\Minima\\Minima.exe', cpu: 0.3, memoryMb: 64.8, isForeground: false, isGame: false, eco: false, protected: true, status: 'system', priority: 'normal' },
  { pid: 5660, name: 'WindowsTerminal.exe', exe: 'C:\\Program Files\\WindowsApps\\Microsoft.WindowsTerminal_1.22\\WindowsTerminal.exe', cpu: 0.1, memoryMb: 72.4, isForeground: false, isGame: false, eco: false, protected: false, status: 'normal', priority: 'normal' },
];
let processes: any[] = clone(baseProcs);

let health: any = {
  score: 74,
  parts: { startup: { score: 72, enabled: 4 }, services: { score: 69, auto: 76 }, privacy: { score: 77, active: 4, total: 6 }, performance: { score: 85 } },
};

const games = [
  { exe: 'cs2.exe', name: 'Counter-Strike 2', short: 'CS2', genre: 'FPS', publisher: 'Valve' },
  { exe: 'valorant.exe', name: 'VALORANT', short: 'VALORANT', genre: 'FPS', publisher: 'Riot Games' },
  { exe: 'league of legends.exe', name: 'League of Legends', short: '英雄联盟', genre: 'MOBA', publisher: 'Riot Games' },
  { exe: 'dota2.exe', name: 'Dota 2', short: 'DOTA 2', genre: 'MOBA', publisher: 'Valve' },
  { exe: 'r5apex.exe', name: 'Apex Legends', short: 'APEX', genre: 'FPS', publisher: 'Respawn' },
  { exe: 'tslgame.exe', name: 'PUBG: BATTLEGROUNDS', short: 'PUBG', genre: 'FPS', publisher: 'Krafton' },
  { exe: 'overwatch.exe', name: 'Overwatch 2', short: '守望先锋', genre: 'FPS', publisher: 'Blizzard' },
  { exe: 'genshinimpact.exe', name: 'Genshin Impact', short: '原神', genre: 'ARPG', publisher: 'HoYoverse' },
  { exe: 'starrail.exe', name: 'Honkai: Star Rail', short: '崩坏：星穹铁道', genre: 'RPG', publisher: 'HoYoverse' },
  { exe: 'zenlesszonezero.exe', name: 'Zenless Zone Zero', short: '绝区零', genre: 'ARPG', publisher: 'HoYoverse' },
  { exe: 'narakabladepoint.exe', name: 'Naraka: Bladepoint', short: '永劫无间', genre: 'BR', publisher: '24 Entertainment' },
  { exe: 'cyberpunk2077.exe', name: 'Cyberpunk 2077', short: '赛博朋克 2077', genre: 'RPG', publisher: 'CD PROJEKT RED' },
  { exe: 'eldenring.exe', name: 'ELDEN RING', short: '艾尔登法环', genre: 'ARPG', publisher: 'FromSoftware' },
  { exe: 'gta5.exe', name: 'Grand Theft Auto V', short: 'GTA V', genre: 'Open World', publisher: 'Rockstar' },
  { exe: 'forzahorizon5.exe', name: 'Forza Horizon 5', short: '极限竞速：地平线 5', genre: 'Racing', publisher: 'Playground Games' },
  { exe: 'b1-win64-shipping.exe', name: 'Black Myth: Wukong', short: '黑神话：悟空', genre: 'ARPG', publisher: 'Game Science' },
];
let library: any = {
  games: clone(games),
  version: 5,
  updated: '2026-12-27',
  note: '游戏识别规则：exe 为进程名（不区分大小写）。规则从云端自动下载更新，自定义游戏会保留。',
  rulesDir: caps.rulesDir,
  appsCount: 41,
  servicesWhitelist: 49,
  gamesVersion: 5,
  gamesUpdated: '2026-12-27',
  gamesCount: games.length,
  customGames: 0,
  appsVersion: 3,
  appsUpdated: '2026-12-26',
  appsNote: '应用目录规则：用于精简瘦身页的预装应用识别与风险提示。',
  servicesVersion: 4,
  servicesUpdated: '2026-12-27',
  servicesNote: '服务白名单规则：用于启动项与服务页的已知服务说明。',
  servicesKnown: 27,
  allDownloaded: true,
  lastSyncAt: nowSec() - 3600,
  files: {
    game: { file: 'game.json', label: '游戏识别规则', exists: true, version: 5, updated: '2026-12-27', count: games.length, customCount: 0 },
    apps: { file: 'apps.json', label: '应用目录规则', exists: true, version: 3, updated: '2026-12-26', count: 41 },
    services: { file: 'services.json', label: '服务白名单规则', exists: true, version: 4, updated: '2026-12-27', count: 49, knownCount: 27 },
  },
};

let sessions: any[] = [
  { id: 3, game: 'Counter-Strike 2', exe: 'D:\\Games\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe', startedAt: nowSec() - 86400 * 2, endedAt: nowSec() - 86400 * 2 + 2520, durationSec: 2520, avgCpu: 38.2, avgGpu: 76.5, maxCpu: 71.4, maxGpu: 98.2, maxTemp: 74, powerW: 96.4, stutters: 2, samples: 2498, autoDetected: true },
  { id: 2, game: 'Genshin Impact', exe: 'D:\\Games\\Genshin Impact\\GenshinImpact.exe', startedAt: nowSec() - 86400 * 4, endedAt: nowSec() - 86400 * 4 + 3900, durationSec: 3900, avgCpu: 22.8, avgGpu: 64.1, maxCpu: 48.2, maxGpu: 91.5, maxTemp: 68, powerW: 78.2, stutters: 0, samples: 3860, autoDetected: true },
  { id: 1, game: 'League of Legends', exe: 'D:\\Games\\WeGame\\英雄联盟\\Game\\League of Legends.exe', startedAt: nowSec() - 86400 * 6, endedAt: nowSec() - 86400 * 6 + 1860, durationSec: 1860, avgCpu: 31.5, avgGpu: 52.8, maxCpu: 62.3, maxGpu: 84.0, maxTemp: 66, powerW: 64.8, stutters: 1, samples: 1842, autoDetected: true },
];

let changes: any[] = [
  { id: 5, ts: nowSec() - 3600 * 5, kind: 'reg', target: 'HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\AllowTelemetry', label: '隐私保护：关闭遥测与诊断数据上传', before: null, after: { type: 'Dword', data: 0 }, restored: false },
  { id: 4, ts: nowSec() - 3600 * 8, kind: 'run_rename', target: 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\NexusDisabled__OneDrive', label: '禁用启动项：OneDrive', before: null, after: null, restored: false },
  { id: 3, ts: nowSec() - 3600 * 26, kind: 'dns', target: '14', label: '切换 DNS：阿里公共 DNS', before: { servers: [], dhcp: true }, after: { servers: ['223.5.5.5', '223.6.6.6'], dhcp: false }, restored: false },
  { id: 2, ts: nowSec() - 3600 * 30, kind: 'reg', target: 'HKLM\\SYSTEM\\CurrentControlSet\\Services\\DiagTrack\\Start', label: '禁用服务：DiagTrack', before: { type: 'Dword', data: 2 }, after: { type: 'Dword', data: 4 }, restored: false },
  { id: 1, ts: nowSec() - 3600 * 50, kind: 'reg', target: 'HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences\\D:\\Games\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe', label: 'GPU 高性能偏好：Counter-Strike 2', before: null, after: { type: 'Sz', data: 'GpuPreference=2;' }, restored: false },
];

let logs: any[] = [
  { id: 8, ts: nowSec() - 20, level: 'info', module: 'app', message: 'Minima 控制台 v0.1.0 已启动（管理员）' },
  { id: 7, ts: nowSec() - 180, level: 'info', module: 'rules', message: '检测到规则文件更新，已重新加载并评估场景' },
  { id: 6, ts: nowSec() - 900, level: 'success', module: 'cleanup', message: '清理完成：释放 2.4 GB，删除 8,126 个文件（跳过 14 个占用文件）' },
  { id: 5, ts: nowSec() - 1700, level: 'info', module: 'privacy', message: '启用：关闭遥测与诊断数据上传' },
  { id: 4, ts: nowSec() - 2600, level: 'warn', module: 'process', message: '受保护的系统进程不支持效率模式' },
  { id: 3, ts: nowSec() - 3600, level: 'success', module: 'game', message: '退出游戏模式（手动退出），本次采样 2498 次，记录 2 次卡顿事件' },
  { id: 2, ts: nowSec() - 6200, level: 'info', module: 'game', message: '进入游戏模式：Counter-Strike 2' },
  { id: 1, ts: nowSec() - 6300, level: 'info', module: 'network', message: 'DNS 设置已应用：ali' },
];

const startupItems: any[] = [
  { id: 'run|HKCU|Software\\Microsoft\\Windows\\CurrentVersion\\Run|WeChat', name: 'WeChat', command: '"C:\\Program Files\\Tencent\\WeChat\\WeChat.exe" --autorun', location: '当前用户 Run', kind: 'run', enabled: true, canToggle: true, risk: 'safe', desc: '登录时自动启动的程序；禁用后仍可手动运行', needsAdmin: false },
  { id: 'run|HKCU|Software\\Microsoft\\Windows\\CurrentVersion\\Run|Steam', name: 'Steam', command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', location: '当前用户 Run', kind: 'run', enabled: true, canToggle: true, risk: 'safe', desc: '登录时自动启动的程序；禁用后仍可手动运行', needsAdmin: false },
  { id: 'run|HKLM|Software\\Microsoft\\Windows\\CurrentVersion\\Run|SecurityHealth', name: 'SecurityHealth', command: '%windir%\\system32\\SecurityHealthSystray.exe', location: '所有用户 Run', kind: 'run', enabled: true, canToggle: false, risk: 'critical', desc: '安全中心组件，禁止禁用', needsAdmin: true },
  { id: 'run|HKLM|Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run|NVIDIA App', name: 'NVIDIA App', command: 'C:\\Program Files\\NVIDIA Corporation\\NVIDIA App\\CEF\\NVIDIA App.exe --startup', location: '32 位 Run (WOW6432Node)', kind: 'run', enabled: true, canToggle: true, risk: 'caution', desc: '可能与输入法、音频或显卡驱动相关，禁用前请确认', needsAdmin: true },
  { id: 'run|HKCU|Software\\Microsoft\\Windows\\CurrentVersion\\Run|WallpaperEngine', name: 'WallpaperEngine', command: '"C:\\Program Files (x86)\\Steam\\steamapps\\common\\wallpaper_engine\\wallpaper32.exe" -silent', location: '当前用户 Run', kind: 'run', enabled: false, canToggle: true, risk: 'safe', desc: '登录时自动启动的程序；禁用后仍可手动运行', needsAdmin: false },
  { id: 'file|C:\\Users\\User\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Docker Desktop.lnk', name: 'Docker Desktop.lnk', command: 'C:\\Users\\User\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Docker Desktop.lnk', location: '当前用户启动文件夹', kind: 'startupFolder', enabled: true, canToggle: true, risk: 'safe', desc: '启动文件夹快捷方式；禁用时会移动到本工具备份目录，可随时还原', needsAdmin: false },
  { id: 'uwp|Microsoft.GamingApp_8wekyb3d8bbwe|Startup', name: 'Microsoft.GamingApp · Startup', command: 'Microsoft.GamingApp_8wekyb3d8bbwe', location: 'UWP 启动任务', kind: 'uwp', enabled: false, canToggle: true, risk: 'caution', desc: '应用商店应用的登录启动任务（State 2=启用，0=禁用）', needsAdmin: false },
  { id: 'winlogon|HKLM|SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon|Shell', name: 'Winlogon · Shell', command: 'explorer.exe', location: 'Winlogon 登录入口', kind: 'winlogon', enabled: true, canToggle: false, risk: 'critical', desc: '系统登录外壳，修改会导致无法登录，仅展示', needsAdmin: true },
  { id: 'winlogon|HKLM|SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon|Userinit', name: 'Winlogon · Userinit', command: 'C:\\Windows\\system32\\userinit.exe,', location: 'Winlogon 登录入口', kind: 'winlogon', enabled: true, canToggle: false, risk: 'critical', desc: '系统登录外壳，修改会导致无法登录，仅展示', needsAdmin: true },
  { id: 'printmonitor|Local Port', name: '打印监视器 · Local Port', command: 'localspl.dll', location: '打印监视器', kind: 'printMonitor', enabled: true, canToggle: false, risk: 'caution', desc: '打印子系统监视器，仅展示；如不使用打印机可在服务中关闭 Print Spooler', needsAdmin: true },
  { id: 'explorer|{00000000-0000-0000-0000-000000000000}', name: '资源管理器扩展 · NVIDIA Shell Extension', command: '{3D1975AF-48C6-4f8e-A182-BE0E08FA86A9}', location: 'Explorer Shell Extensions', kind: 'explorer', enabled: true, canToggle: true, risk: 'caution', desc: 'Shell 扩展（右键菜单/图标叠加等）。禁用会写入 Blocked 列表，重启资源管理器后生效', needsAdmin: true },
  { id: 'explorer|{E357FCCD-A995-4576-B01F-234630154E96}', name: '资源管理器扩展 · OneDrive 图标叠加', command: '{E357FCCD-A995-4576-B01F-234630154E96}', location: 'Explorer Shell Extensions', kind: 'explorer', enabled: true, canToggle: true, risk: 'caution', desc: 'Shell 扩展（右键菜单/图标叠加等）。禁用会写入 Blocked 列表，重启资源管理器后生效', needsAdmin: true },
  { id: 'svc|DiagTrack', name: 'DiagTrack', command: '%SystemRoot%\\System32\\svchost.exe -k utcsvc -p', location: '服务 · 自动', kind: 'service', enabled: true, canToggle: true, risk: 'safe', desc: '连接用户体验和遥测（遥测上传）', needsAdmin: true },
  { id: 'svc|dmwappushservice', name: 'dmwappushservice', command: '%SystemRoot%\\System32\\svchost.exe -k netsvcs -p', location: '服务 · 手动', kind: 'service', enabled: true, canToggle: true, risk: 'safe', desc: 'WAP 推送消息路由（遥测相关）', needsAdmin: true },
  { id: 'svc|SysMain', name: 'SysMain', command: '%SystemRoot%\\system32\\svchost.exe -k LocalSystemNetworkRestricted -p', location: '服务 · 自动', kind: 'service', enabled: true, canToggle: true, risk: 'caution', desc: 'SysMain（Superfetch）内存预读', needsAdmin: true },
  { id: 'svc|WSearch', name: 'WSearch', command: '%SystemRoot%\\system32\\SearchIndexer.exe /Embedding', location: '服务 · 自动', kind: 'service', enabled: true, canToggle: true, risk: 'caution', desc: 'Windows Search 索引', needsAdmin: true },
  { id: 'svc|Fax', name: 'Fax', command: '%SystemRoot%\\System32\\fxssvc.exe', location: '服务 · 已禁用', kind: 'service', enabled: false, canToggle: true, risk: 'safe', desc: '传真服务', needsAdmin: true },
  { id: 'svc|MapsBroker', name: 'MapsBroker', command: '%SystemRoot%\\System32\\svchost.exe -k NetworkService', location: '服务 · 自动', kind: 'service', enabled: true, canToggle: true, risk: 'safe', desc: '下载的地图管理器', needsAdmin: true },
  { id: 'svc|XboxGipSvc', name: 'XboxGipSvc', command: '%SystemRoot%\\System32\\svchost.exe -k netsvcs -p', location: '服务 · 手动', kind: 'service', enabled: true, canToggle: true, risk: 'caution', desc: 'Xbox 配件管理', needsAdmin: true },
  { id: 'svc|Spooler', name: 'Spooler', command: '%SystemRoot%\\System32\\spoolsv.exe', location: '服务 · 自动', kind: 'service', enabled: true, canToggle: false, risk: 'critical', desc: '系统安全/网络/音频/更新等核心服务，已加入保护白名单', needsAdmin: true },
  { id: 'svc|wuauserv', name: 'wuauserv', command: '%SystemRoot%\\system32\\svchost.exe -k netsvcs -p', location: '服务 · 手动', kind: 'service', enabled: true, canToggle: false, risk: 'critical', desc: '系统安全/网络/音频/更新等核心服务，已加入保护白名单', needsAdmin: true },
  { id: 'svc|RemoteRegistry', name: 'RemoteRegistry', command: '%SystemRoot%\\system32\\svchost.exe -k regsvc', location: '服务 · 已禁用', kind: 'service', enabled: false, canToggle: true, risk: 'safe', desc: '远程注册表访问', needsAdmin: true },
  { id: 'drv|nvlddmkm', name: 'nvlddmkm', command: '\\SystemRoot\\System32\\DriverStore\\FileRepository\\nv_disp.inf_amd64\\nvlddmkm.sys', location: '驱动 · 手动', kind: 'driver', enabled: true, canToggle: false, risk: 'critical', desc: '关键硬件/存储/网络/输入驱动，已加入保护白名单', needsAdmin: true },
  { id: 'drv|disk', name: 'disk', command: '\\SystemRoot\\System32\\drivers\\disk.sys', location: '驱动 · 引导', kind: 'driver', enabled: true, canToggle: false, risk: 'critical', desc: '引导启动驱动，禁用可能导致系统无法启动，已锁定', needsAdmin: true },
  { id: 'drv|vgk', name: 'vgk', command: '\\SystemRoot\\System32\\drivers\\vgk.sys', location: '驱动 · 手动', kind: 'driver', enabled: true, canToggle: true, risk: 'caution', desc: '第三方驱动；禁用后重启生效，请确认不影响硬件功能', needsAdmin: true },
  { id: 'drv|VBoxNetLwf', name: 'VBoxNetLwf', command: '\\SystemRoot\\System32\\drivers\\VBoxNetLwf.sys', location: '驱动 · 手动', kind: 'driver', enabled: true, canToggle: true, risk: 'caution', desc: '第三方驱动；禁用后重启生效，请确认不影响硬件功能', needsAdmin: true },
];

let cleanupCats: any[] = [
  { id: 'userTemp', name: '用户临时文件', desc: '当前用户的 TEMP 目录，安装包残留、程序临时缓存；正在使用的文件会自动跳过。', risk: 'safe', needsAdmin: false, recommended: true, bytes: 1331691520, files: 3120, exists: true },
  { id: 'winTemp', name: '系统临时文件', desc: 'Windows\\Temp 目录，系统服务与安装程序留下的临时文件。', risk: 'safe', needsAdmin: true, recommended: true, bytes: 717225984, files: 684, exists: true },
  { id: 'updateCache', name: 'Windows 更新缓存', desc: '已下载的系统更新安装包（SoftwareDistribution\\Download），清理后不影响已安装更新。', risk: 'safe', needsAdmin: true, recommended: true, bytes: 2586378240, files: 214, exists: true },
  { id: 'deliveryOpt', name: '传递优化缓存', desc: 'Windows 更新 P2P 分发缓存文件，可安全删除。', risk: 'safe', needsAdmin: true, recommended: true, bytes: 432013312, files: 96, exists: true },
  { id: 'crashDumps', name: '崩溃转储与错误报告', desc: '应用崩溃转储（CrashDumps）与系统小内存转储（Minidump）；排查蓝屏问题时建议保留。', risk: 'safe', needsAdmin: true, recommended: true, bytes: 163577856, files: 12, exists: true },
  { id: 'thumbCache', name: '缩略图与图标缓存', desc: '资源管理器的缩略图缓存数据库，清理后会自动重建；被占用的缓存会跳过。', risk: 'safe', needsAdmin: false, recommended: true, bytes: 81788928, files: 8, exists: true },
  { id: 'inetCache', name: '系统网页缓存', desc: 'WinINet 缓存（部分应用与旧版 IE 内核使用）；可能导致部分应用登录状态失效，默认不勾选。', risk: 'caution', needsAdmin: false, recommended: false, bytes: 234881024, files: 1482, exists: true },
  { id: 'recycleBin', name: '回收站', desc: '清空所有分区的回收站，删除后无法恢复。', risk: 'safe', needsAdmin: false, recommended: true, bytes: 1201512448, files: 46, exists: true },
];

const catalog: any[] = [
  ['Microsoft.BingNews', 'MSN 新闻', '资讯', 'safe', 'uninstall', 'MSN 资讯流，后台常驻且占用网络与内存。'],
  ['Microsoft.BingWeather', 'MSN 天气', '资讯', 'safe', 'uninstall', '天气应用，多数用户使用手机或网页查询。'],
  ['Microsoft.GetHelp', '获取帮助', '工具', 'safe', 'uninstall', '微软支持入口，不影响系统功能。'],
  ['Microsoft.Getstarted', '使用技巧', '工具', 'safe', 'uninstall', '新手提示应用，可安全卸载。'],
  ['Microsoft.MicrosoftSolitaireCollection', '纸牌合集', '游戏', 'safe', 'uninstall', '微软纸牌游戏，含广告与内购。'],
  ['Microsoft.MixedReality.Portal', '混合现实门户', '工具', 'safe', 'uninstall', 'MR 头显入口，无相关设备时可卸载。'],
  ['Microsoft.People', '联系人', '工具', 'safe', 'uninstall', '人脉应用，可安全卸载。'],
  ['Microsoft.SkypeApp', 'Skype', '通讯', 'safe', 'uninstall', 'Skype 客户端，如不使用可卸载。'],
  ['Microsoft.WindowsFeedbackHub', '反馈中心', '工具', 'safe', 'uninstall', '向微软发送反馈，可安全卸载。'],
  ['Microsoft.WindowsMaps', '地图', '工具', 'safe', 'uninstall', '离线地图应用，可安全卸载。'],
  ['Microsoft.ZuneVideo', '电影和电视', '影音', 'safe', 'uninstall', '微软电影与电视播放器，可安全卸载。'],
  ['Microsoft.YourPhone', '手机连接', '工具', 'safe', 'uninstall', 'Phone Link，如不使用手机联动可卸载。'],
  ['Clipchamp.Clipchamp', 'Clipchamp', '创作', 'safe', 'uninstall', '视频剪辑应用，可安全卸载。'],
  ['Microsoft.Teams', 'Microsoft Teams', '通讯', 'safe', 'uninstall', 'Teams 个人版，如不使用可卸载。'],
  ['Microsoft.XboxApp', 'Xbox 主机助手', '游戏', 'safe', 'uninstall', '旧版 Xbox 应用，保留新版 Xbox 与 Gaming Services 即可。'],
  ['Microsoft.Cortana', 'Cortana', '工具', 'safe', 'uninstall', '旧版语音助手，可安全卸载。'],
  ['Microsoft.ZuneMusic', '媒体播放器', '影音', 'caution', 'keep', '新版媒体播放器；如无其他播放器请保留。'],
  ['Microsoft.Copilot', 'Copilot', '工具', 'caution', 'keep', 'Windows Copilot 入口，按需保留。'],
  ['Microsoft.WindowsTerminal', 'Windows 终端', '工具', 'safe', 'keep', '现代终端，建议保留。'],
  ['Microsoft.Paint', '画图', '工具', 'safe', 'keep', '系统画图工具，建议保留。'],
  ['Microsoft.WindowsStore', 'Microsoft Store', '系统', 'critical', 'keep', '应用商店，用于安装/更新应用与运行库。'],
];
let debloatApps: any[] = catalog.map((c, i) => ({
  name: c[0],
  fullName: `${c[0]}_${i < 10 ? '2024.1204.1.0' : '2025.1001.2.0'}_x64__8wekyb3d8bbwe`,
  family: `${c[0]}_8wekyb3d8bbwe`,
  version: i < 10 ? '2024.1204.1.0' : '2025.1001.2.0',
  displayName: c[1],
  category: c[2],
  risk: c[3],
  recommend: c[4],
  desc: c[5],
  critical: c[3] === 'critical',
  backgroundDisabled: c[0] === 'Microsoft.XboxApp' || c[0] === 'Clipchamp.Clipchamp',
}));

let privacyItems: any[] = [
  { id: 'telemetry', name: '关闭遥测与诊断数据上传', desc: '通过策略限制 Windows 向微软上传诊断数据，并禁止在诊断中包含设备名称。', risk: 'safe', needsAdmin: true, recommended: true, active: true, supported: true, note: 'Windows 专业版/企业版生效更完整；家庭版可能仅部分生效。' },
  { id: 'advertising_id', name: '关闭广告 ID', desc: '阻止应用使用广告标识符向你推送个性化广告。', risk: 'safe', needsAdmin: false, recommended: true, active: true, supported: true, note: '' },
  { id: 'activity_history', name: '关闭活动历史记录', desc: '停止记录、发布与上传活动历史（时间线）。', risk: 'safe', needsAdmin: true, recommended: true, active: true, supported: true, note: '' },
  { id: 'location', name: '关闭位置服务', desc: '拒绝应用访问位置信息。', risk: 'caution', needsAdmin: true, recommended: false, active: false, supported: true, note: '可能影响地图、天气、查找我的设备等功能。' },
  { id: 'camera', name: '关闭相机访问', desc: '拒绝应用访问摄像头。', risk: 'caution', needsAdmin: true, recommended: false, active: false, supported: true, note: '会影响视频会议、扫码、人脸识别等；建议按需开启。' },
  { id: 'microphone', name: '关闭麦克风访问', desc: '拒绝应用访问麦克风。', risk: 'caution', needsAdmin: true, recommended: false, active: false, supported: true, note: '会影响语音通话、语音输入与游戏语音；建议按需开启。' },
  { id: 'start_recommendations', name: '关闭开始菜单推荐与账户通知', desc: '隐藏 Windows 11 开始菜单中的推荐内容与账户通知。', risk: 'safe', needsAdmin: false, recommended: true, active: true, supported: true, note: '仅 Windows 11 支持。' },
  { id: 'lockscreen_ads', name: '关闭锁屏广告与推广', desc: '关闭 Windows 聚焦的锁屏提示、推广与订阅内容。', risk: 'safe', needsAdmin: false, recommended: true, active: false, supported: true, note: '' },
  { id: 'delivery_opt_p2p', name: '关闭传递优化 P2P 上传', desc: '更新分发仅使用 HTTP，不从其他电脑下载也不向其他电脑上传更新碎片。', risk: 'safe', needsAdmin: true, recommended: true, active: false, supported: true, note: '' },
];

let gpuInfo: any = {
  adapters: [
    { name: 'NVIDIA GeForce RTX 5060 Laptop GPU', vendor: 'nvidia', vendorLabel: 'NVIDIA', driverVersion: '32.0.15.7688', vramGb: 8.0, deviceId: 'PCI\\VEN_10DE&DEV_2D59' },
    { name: 'AMD Radeon(TM) 610M', vendor: 'amd', vendorLabel: 'AMD', driverVersion: '31.0.24027.1012', vramGb: 0.5, deviceId: 'PCI\\VEN_1002&DEV_164E' },
  ],
  hags: { supported: true, enabled: false, value: null, requiresReboot: true, desc: '硬件加速 GPU 计划（HAGS）让 GPU 直接管理显存调度，可降低部分游戏延迟；修改后需要重启系统生效。' },
  vendorPanels: [
    { id: 'nvidia', label: 'NVIDIA', available: false },
    { id: 'amd', label: 'AMD', available: false },
    { id: 'intel', label: 'Intel', available: false },
  ],
  preferences: [
    { exe: 'D:\\Games\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe', value: 'GpuPreference=2;', mode: 'high' },
    { exe: 'C:\\Users\\User\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe', value: 'GpuPreference=2;', mode: 'high' },
  ],
  fsoEntries: [{ exe: 'D:\\Games\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe', value: '~ DISABLEDXMAXIMIZEDWINDOWEDMODE', fsoDisabled: true }],
  graphicsKey: 'SYSTEM\\CurrentControlSet\\Control\\GraphicsDevices',
};

let netInfo: any = {
  ok: true,
  alias: 'WLAN',
  index: 14,
  guid: '{7C4A1F2B-3E5D-4A6B-9C8D-1E2F3A4B5C6D}',
  status: 'Up',
  linkSpeed: '2.4 Gbps',
  ip: '192.168.1.108',
  ip6: '2408:8207:1234:5678::108',
  dns: ['192.168.1.1'],
  dns6: ['fe80::1'],
  dhcp: true,
  dhcp6: true,
  presets: [
    { id: 'dhcp', name: '自动获取 (DHCP)', servers: [], serversV6: [], region: 'auto', desc: '由路由器或运营商自动分配 DNS，最省心。' },
    { id: 'ali', name: '阿里公共 DNS', servers: ['223.5.5.5', '223.6.6.6'], serversV6: ['2400:3200::1', '2400:3200:baba::1'], region: 'cn', desc: '国内节点丰富，解析延迟低、稳定性好。' },
    { id: 'dnspod', name: '腾讯 DNSPod', servers: ['119.29.29.29', '182.254.116.116'], serversV6: ['2402:4e00::', '2402:4e00:1::2'], region: 'cn', desc: '国内解析速度快，具备恶意域名拦截能力。' },
    { id: 'baidu', name: '百度公共 DNS', servers: ['180.76.76.76'], serversV6: ['2400:da00::6666'], region: 'cn', desc: '百度智能云提供，支持 IPv4 / IPv6 双栈解析。' },
    { id: 'dns114', name: '114 DNS', servers: ['114.114.114.114', '114.114.115.115'], serversV6: [], region: 'cn', desc: '老牌国内公共 DNS，覆盖广，适合作为备用。' },
    { id: 'cloudflare', name: 'Cloudflare 1.1.1.1', servers: ['1.1.1.1', '1.0.0.1'], serversV6: ['2606:4700:4700::1111', '2606:4700:4700::1001'], region: 'global', desc: '全球任播，注重隐私；国内访问延迟可能波动。' },
    { id: 'google', name: 'Google Public DNS', servers: ['8.8.8.8', '8.8.4.4'], serversV6: ['2001:4860:4860::8888', '2001:4860:4860::8844'], region: 'global', desc: '老牌公共 DNS；国内直连可能较慢。' },
    { id: 'quad9', name: 'Quad9', servers: ['9.9.9.9', '149.112.112.112'], serversV6: ['2620:fe::fe', '2620:fe::9'], region: 'global', desc: '内置威胁情报拦截，海外访问更合适。' },
  ],
  tweaks: [
    { id: 'nagle', name: '禁用 Nagle 算法', desc: '对当前活动网卡关闭 Nagle 聚合与延迟确认，降低竞技游戏的小包延迟；可能略微增加带宽占用。', risk: 'caution', needsAdmin: true, active: false, note: '仅作用于当前活动网卡；更换网卡后需重新设置。' },
    { id: 'network_throttling', name: '关闭网络节流 · 优化多媒体调度', desc: '将 NetworkThrottlingIndex 设为 0xFFFFFFFF，并把 SystemResponsiveness 调整为 10，优先保障游戏与影音数据包。', risk: 'caution', needsAdmin: true, active: false, note: '重启或重新登录后完全生效。' },
  ],
  isAdmin: true,
};

const winUpdateState: { autoRenew: boolean; start: string | null; expiry: string | null; policyNoAutoUpdate: boolean } = {
  autoRenew: false,
  start: null,
  expiry: null,
  policyNoAutoUpdate: false,
};

function winUpdateInfo() {
  const farFuture = !!winUpdateState.expiry && winUpdateState.expiry.startsWith('9999-12-31');
  const paused = !!winUpdateState.expiry && winUpdateState.expiry > new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  return {
    supported: true,
    isAdmin: true,
    osName: caps.osName,
    osBuild: caps.osBuild,
    osDisplayVersion: caps.osDisplayVersion,
    osEdition: caps.osEdition,
    isHome: false,
    legacy: caps.osBuild < 22621,
    strategy: 'pause',
    strategyLabel: '系统原生暂停更新日期（Windows 11 新版机制）',
    autoRenew: winUpdateState.autoRenew,
    paused,
    farFuture,
    needsRenew: winUpdateState.autoRenew && !farFuture,
    pauseExpiry: winUpdateState.expiry,
    targetDate: '9999-12-31T23:59:59Z',
    policyNoAutoUpdate: winUpdateState.policyNoAutoUpdate,
    policyApplicable: true,
    uxKey: 'SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings',
    policyKey: 'SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU',
    registry: {
      pauseUpdatesStartTime: winUpdateState.start,
      pauseUpdatesExpiryTime: winUpdateState.expiry,
      pauseFeatureUpdatesStartTime: winUpdateState.start,
      pauseFeatureUpdatesEndTime: winUpdateState.expiry,
      pauseQualityUpdatesStartTime: winUpdateState.start,
      pauseQualityUpdatesEndTime: winUpdateState.expiry,
      flightSettingsMaxPauseDays: winUpdateState.autoRenew ? 36500 : null,
      policyNoAutoUpdate: winUpdateState.policyNoAutoUpdate,
    },
  };
}

function recalcHealth() {
  const enabledStartup = startupItems.filter((i) => i.enabled && ['run', 'startupFolder', 'uwp'].includes(i.kind)).length;
  const autoSvc = startupItems.filter((i) => i.kind === 'service' && i.enabled && i.location.includes('自动')).length;
  const startupScore = Math.max(20, 100 - enabledStartup * 7);
  const serviceScore = Math.max(25, 100 - Math.max(0, autoSvc + 60 - 45));
  const rec = privacyItems.filter((p) => p.recommended && p.supported);
  const active = rec.filter((p) => p.active).length;
  const privacyScore = rec.length ? 30 + Math.floor((active * 70) / rec.length) : 100;
  let perf = 50;
  if (settings.backgroundEcoqos) perf += 15;
  if (settings.autoGameMode && settings.modules.game) perf += 10;
  if (settings.game.ecoqosBackground) perf += 10;
  if (settings.game.memoryTrim) perf += 10;
  if (settings.game.highPerfPower) perf += 10;
  if (!settings.overlay.enabled) perf += 5;
  perf = Math.min(100, perf);
  const score = Math.round((startupScore * 25 + serviceScore * 15 + privacyScore * 25 + perf * 35) / 100);
  health = {
    score,
    parts: {
      startup: { score: startupScore, enabled: enabledStartup },
      services: { score: serviceScore, auto: autoSvc + 60 },
      privacy: { score: privacyScore, active, total: rec.length },
      performance: { score: perf },
    },
  };
}

function addLog(level: string, module: string, message: string) {
  const entry = { id: (logs[0]?.id || 0) + 1, ts: nowSec(), level, module, message };
  logs = [entry, ...logs].slice(0, 100);
  emit('log', entry);
}

function summary() {
  return {
    total: processes.length + 232,
    eco: processes.filter((p) => p.eco).length,
    foregroundPid: processes.find((p) => p.isForeground)?.pid || 0,
    gamePid: scene.game?.pid || 0,
  };
}

function deepMerge(base: any, patch: any) {
  for (const k of Object.keys(patch || {})) {
    const v = patch[k];
    if (v && typeof v === 'object' && !Array.isArray(v) && base[k] && typeof base[k] === 'object' && !Array.isArray(base[k])) {
      deepMerge(base[k], v);
    } else {
      base[k] = clone(v);
    }
  }
}

function bootstrap() {
  return {
    capabilities: clone(caps),
    settings: clone(settings),
    metrics: clone(metrics),
    metricsHistory: clone(metricsHistory),
    scene: clone(scene),
    processes: clone(processes),
    processSummary: summary(),
    logs: clone(logs),
    health: clone(health),
    library: clone(library),
    sessions: clone(sessions),
    changes: clone(changes),
    unrestored: changes.filter((c) => !c.restored).length,
    startedAt: nowMs() - 1000 * 60 * 14,
  };
}

function enterGame(game?: any) {
  const g = game || { name: '手动游戏模式', short: 'GAME MODE', exe: foreground.exe, pid: foreground.pid, genre: '手动', publisher: '', startedAt: nowSec() };
  scene = {
    ...scene,
    gameMode: true,
    manual: !game,
    autoDetected: !!game,
    game: g,
    startedAt: nowMs(),
    maintenancePaused: true,
    powerPlan: { guid: '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c', name: '高性能', switched: true },
    notificationsMuted: false,
    ecoManaged: 14,
    memoryTrimmed: settings.game.memoryTrim ? 6 : 0,
  };
  processes = processes.map((p) => {
    if (p.pid === g.pid) return { ...p, isForeground: true, isGame: true, eco: false, status: 'game', priority: 'high' };
    if (!p.protected && p.pid !== 8840 && p.pid !== 1204 && p.pid !== 9064 && ['Code.exe', 'WeChat.exe', 'QQ.exe', 'OneDrive.exe', 'Discord.exe', 'Steam.exe', 'NVIDIA Overlay.exe'].includes(p.name)) {
      return { ...p, eco: true, status: 'eco', priority: 'below' };
    }
    return p;
  });
  metrics = { ...metrics, ecoCount: processes.filter((p) => p.eco).length };
  addLog('info', 'game', `进入游戏模式：${g.name}`);
  emit('scene', clone(scene));
  emit('processes', { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() });
  emit('health', clone(health));
  return clone(scene);
}

function exitGame() {
  if (!scene.gameMode) return clone(scene);
  const g = scene.game;
  const dur = Math.max(60, Math.round((nowMs() - scene.startedAt) / 1000));
  const sess = {
    id: (sessions[0]?.id || 0) + 1,
    game: g.name,
    exe: g.exe,
    startedAt: Math.floor(scene.startedAt / 1000),
    endedAt: nowSec(),
    durationSec: dur,
    avgCpu: +(22 + Math.random() * 14).toFixed(1),
    avgGpu: +(58 + Math.random() * 18).toFixed(1),
    maxCpu: +(48 + Math.random() * 18).toFixed(1),
    maxGpu: +(86 + Math.random() * 12).toFixed(1),
    maxTemp: Math.round(66 + Math.random() * 8),
    powerW: +(74 + Math.random() * 20).toFixed(1),
    stutters: Math.floor(Math.random() * 3),
    samples: dur,
    autoDetected: scene.autoDetected,
  };
  sessions = [sess, ...sessions];
  scene = {
    ...scene,
    gameMode: false,
    manual: false,
    autoDetected: false,
    game: null,
    startedAt: 0,
    maintenancePaused: false,
    powerPlan: { guid: caps.powerPlanGuid, name: '平衡', switched: false },
    ecoManaged: 1,
    memoryTrimmed: 0,
  };
  processes = processes.map((p) => {
    if (p.isGame) return { ...p, isGame: false, status: 'normal', priority: 'normal' };
    if (p.eco && p.name !== 'OneDrive.exe') return { ...p, eco: false, status: 'normal', priority: 'normal' };
    return p;
  });
  metrics = { ...metrics, ecoCount: processes.filter((p) => p.eco).length };
  addLog('info', 'game', `退出游戏模式（手动退出），本次采样 ${sess.samples} 次，记录 ${sess.stutters} 次卡顿事件`);
  emit('scene', clone(scene));
  emit('game.session', { id: sess.id, session: clone(sess) });
  emit('processes', { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() });
  return clone(scene);
}

function memoryInfo() {
  const top = [...processes].sort((a, b) => b.memoryMb - a.memoryMb).slice(0, 10).map((p) => ({ pid: p.pid, name: p.name, memoryMb: p.memoryMb, cpu: p.cpu, protected: p.protected, status: p.status }));
  return {
    totalGb: 31.2,
    usedGb: metrics.memUsedGb,
    percent: metrics.memPercent,
    cachedGb: 9.8,
    commitUsedGb: 18.4,
    commitLimitGb: 36.0,
    topProcesses: top,
    disks: [
      { mount: 'C:\\', name: 'NVMe SSD', totalGb: 952.8, freeGb: 476.9 },
      { mount: 'D:\\', name: 'Data Volume', totalGb: 1863.0, freeGb: 812.4 },
    ],
    isAdmin: true,
  };
}

export function registerMockEmitter(fn: Emitter) {
  emit = fn;
}

let timer: any = null;
export function startMockEvents() {
  if (timer) return;
  timer = setInterval(() => {
    const t = nowMs();
    const game = scene.gameMode;
    const cpu = Math.max(3, Math.min(96, (game ? 34 : 17) + (Math.random() - 0.5) * 10 + (metrics.cpuUsage - (game ? 34 : 17)) * 0.55));
    const gpu = Math.max(2, Math.min(99, (game ? 78 : 7) + (Math.random() - 0.5) * 8 + (metrics.gpuUsage - (game ? 78 : 7)) * 0.5));
    const mem = Math.max(35, Math.min(92, metrics.memPercent + (Math.random() - 0.5) * 0.25));
    metrics = {
      ...metrics,
      ts: t,
      cpuUsage: +cpu.toFixed(1),
      cpuTemp: Math.round(47 + cpu * 0.3),
      cpuFreqGhz: +(4.1 + Math.random() * 0.25).toFixed(2),
      gpuUsage: +gpu.toFixed(1),
      gpuTemp: Math.round(40 + gpu * 0.36),
      gpuPowerW: +(15 + gpu * (game ? 1.05 : 0.5)).toFixed(1),
      cpuPowerW: +(12 + cpu * 0.35).toFixed(1),
      memUsedGb: +(31.2 * mem / 100).toFixed(1),
      memPercent: +mem.toFixed(1),
      diskReadMbps: +(game ? 18 + Math.random() * 42 : 6 + Math.random() * 24).toFixed(1),
      diskWriteMbps: +(2 + Math.random() * 10).toFixed(1),
      netDownKbps: +(90 + Math.random() * 380 + (game ? 120 : 0)).toFixed(1),
      netUpKbps: +(18 + Math.random() * 70).toFixed(1),
      netLossPct: Math.random() > 0.9 ? +(Math.random() * 2).toFixed(1) : 0,
      netPingMs: +(10 + Math.random() * 8).toFixed(1),
      processCount: processes.length + 232,
      ecoCount: processes.filter((p) => p.eco).length,
      tempC: Math.round(47 + cpu * 0.3),
    };
    metricsHistory = [...metricsHistory.slice(-89), clone(metrics)];
    emit('metrics', clone(metrics));
    // 缓慢扰动进程 CPU，让性能页在预览时也有实时感
    if (Math.random() > 0.45) {
      const idx = Math.floor(Math.random() * processes.length);
      const p = processes[idx];
      if (p && !p.protected && p.pid !== 8840) {
        p.cpu = +Math.max(0, p.cpu + (Math.random() - 0.5) * 1.2).toFixed(1);
        emit('processes', { updated: [clone(p)], removed: [], ts: t, summary: summary() });
      }
    }
  }, 1000);
}

function fmtNow() {
  return nowSec();
}

export async function mockCall(cmd: string, args: any = {}): Promise<any> {
  // 模拟少量网络延迟，让加载态可见
  await new Promise((r) => setTimeout(r, cmd === 'debloat.list' || cmd === 'network.info' ? 180 : 45));
  switch (cmd) {
    case 'bootstrap':
      return bootstrap();
    case 'health.get':
      return clone(health);
    case 'metrics.snapshot':
      return clone(metrics);
    case 'processes.list':
      return { items: clone(processes), summary: summary() };
    case 'processes.reconcile':
    case 'process.watch':
      return { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() };
    case 'process.setEco': {
      const p = processes.find((x) => x.pid === args.pid);
      if (!p) throw new Error('进程不存在或缓存未刷新');
      if (p.protected) throw new Error('受保护的系统进程不支持效率模式');
      p.eco = !!args.enabled;
      p.status = p.isGame ? 'game' : p.isForeground ? 'foreground' : p.eco ? 'eco' : 'normal';
      emit('processes', { updated: [clone(p)], removed: [], ts: nowMs(), summary: summary() });
      addLog('info', 'process', `${args.enabled ? '开启' : '关闭'}进程 ${p.name} (PID ${p.pid}) 的效率模式`);
      return clone(p);
    }
    case 'process.setPriority': {
      const p = processes.find((x) => x.pid === args.pid);
      if (!p) throw new Error('进程不存在');
      if (p.protected) throw new Error('受保护的系统进程不支持调整优先级');
      p.priority = args.priority;
      emit('processes', { updated: [clone(p)], removed: [], ts: nowMs(), summary: summary() });
      return { updated: clone(p) };
    }
    case 'process.kill': {
      const p = processes.find((x) => x.pid === args.pid);
      if (!p) throw new Error('进程不存在或已退出');
      if (p.protected) throw new Error('受保护的系统进程或本程序自身不可结束');
      processes = processes.filter((x) => x.pid !== args.pid);
      emit('processes', { updated: [], removed: [args.pid], ts: nowMs(), summary: summary() });
      addLog('warn', 'process', `已结束进程 ${p.name} (PID ${p.pid})`);
      return { ok: true, pid: args.pid };
    }
    case 'game.enter': {
      const g = args.exe ? { name: args.name || args.exe, short: args.name || args.exe, exe: args.exe, pid: args.pid || 0, genre: '手动', publisher: '', startedAt: nowSec() } : undefined;
      return enterGame(g);
    }
    case 'game.exit':
      return exitGame();
    case 'game.history':
      return { sessions: clone(sessions) };
    case 'game.addCustom': {
      const exe = String(args.exe || '').split(/[\\/]/).pop()!.toLowerCase();
      const name = String(args.name || '').trim();
      if (!name) throw new Error('游戏名称长度需为 1-40 个字符');
      if (!exe.endsWith('.exe')) throw new Error('进程名需以 .exe 结尾，例如 mygame.exe');
      const existing = library.games.find((g: any) => g.exe.toLowerCase() === exe);
      if (existing && !existing.custom) throw new Error(`${exe} 已在规则库中（${existing.name}）`);
      if (existing) {
        existing.name = name;
        existing.short = name;
      } else {
        library.games.push({ exe, name, short: name, genre: '自定义', publisher: '用户添加', custom: true });
      }
      addLog('info', 'game', `已添加自定义游戏规则：${name}`);
      return clone(library);
    }
    case 'game.removeCustom': {
      const exe = String(args.exe || '').toLowerCase();
      const before = library.games.length;
      library.games = library.games.filter((g: any) => !(g.custom && g.exe.toLowerCase() === exe));
      if (library.games.length === before) throw new Error('未找到该自定义游戏');
      return clone(library);
    }
    case 'rules.get':
      return clone(library);
    case 'rules.reload':
      addLog('info', 'rules', '已重新加载规则并重新评估场景');
      return { library: clone(library), delta: { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() } };
    case 'rules.checkUpdate':
    case 'rules.sync': {
      const only = args.file ? String(args.file).replace(/\.json$/, '') : '';
      const keys = only ? [only] : ['game', 'apps', 'services'];
      const results = keys.map((k: string) => {
        const f = library.files[k];
        if (f) f.exists = true;
        const labels: Record<string, string> = { game: '游戏识别规则', apps: '应用目录规则', services: '服务白名单规则' };
        return {
          file: `${k}.json`,
          label: labels[k] || k,
          status: 'upToDate',
          version: f?.version || 0,
          previousVersion: f?.version || 0,
          updated: f?.updated || '',
          count: f?.count || 0,
          message: '已是最新',
        };
      });
      library.allDownloaded = true;
      library.lastSyncAt = nowSec();
      addLog('info', 'rules', `规则已是最新：game.json v${library.gamesVersion} / apps.json v${library.appsVersion} / services.json v${library.servicesVersion}`);
      return { updated: false, version: library.version, library: clone(library), results, updatedFiles: [], failedFiles: [], errors: [] };
    }
    case 'startup.list': {
      const startupEnabled = startupItems.filter((i) => i.enabled && ['run', 'startupFolder', 'uwp'].includes(i.kind)).length;
      const autoServices = startupItems.filter((i) => i.kind === 'service' && i.enabled && i.location.includes('自动')).length;
      return {
        items: clone(startupItems),
        counts: {
          startupEnabled,
          autoServices,
          drivers: startupItems.filter((i) => i.kind === 'driver').length,
          others: startupItems.filter((i) => ['winlogon', 'printMonitor', 'explorer'].includes(i.kind)).length,
          total: startupItems.length,
        },
      };
    }
    case 'startup.toggle': {
      const item = startupItems.find((i) => i.id === args.id);
      if (!item) throw new Error('未找到该项目，请刷新列表');
      if (!item.canToggle) throw new Error(item.desc);
      item.enabled = !!args.enabled;
      if (item.kind === 'service' || item.kind === 'driver') {
        const isDriver = item.kind === 'driver';
        item.location = isDriver ? (item.enabled ? '驱动 · 手动' : '驱动 · 已禁用') : item.enabled ? '服务 · 手动' : '服务 · 已禁用';
      }
      addLog('info', 'startup', `${item.enabled ? '启用' : '禁用'}：${item.name}`);
      recalcHealth();
      emit('health', clone(health));
      return clone(item);
    }
    case 'cleanup.scan':
      return { categories: clone(cleanupCats) };
    case 'cleanup.run': {
      const ids: string[] = args.ids || [];
      if (!ids.length) throw new Error('请至少选择一个清理项目');
      if (scene.gameMode) throw new Error('游戏模式中已暂停清理任务，请先退出游戏模式');
      const per = cleanupCats.filter((c) => ids.includes(c.id));
      const freed = per.reduce((s, c) => s + c.bytes, 0);
      const files = per.reduce((s, c) => s + c.files, 0);
      cleanupCats = cleanupCats.map((c) => (ids.includes(c.id) ? { ...c, bytes: 0, files: 0, exists: false } : c));
      addLog('success', 'cleanup', `清理完成：释放 ${(freed / 1048576).toFixed(1)} MB，删除 ${files} 个文件（跳过 ${Math.floor(8 + Math.random() * 12)} 个占用文件）`);
      return { freedBytes: freed, deletedFiles: files, skippedFiles: 11, durationMs: 1840, perCategory: per.map((c) => ({ ...c, bytes: 0, files: 0 })) };
    }
    case 'debloat.list': {
      const apps = debloatApps;
      return {
        apps: clone(apps),
        summary: {
          installed: apps.length,
          removable: apps.filter((a) => !a.critical).length,
          recommended: apps.filter((a) => a.recommend === 'uninstall' && !a.critical).length,
          disabled: apps.filter((a) => a.backgroundDisabled).length,
          critical: apps.filter((a) => a.critical).length,
        },
      };
    }
    case 'debloat.apply': {
      const results: any[] = [];
      for (const a of args.actions || []) {
        const app = debloatApps.find((x) => x.fullName === a.fullName);
        if (!app) {
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: false, message: '应用不存在' });
          continue;
        }
        if (app.critical) {
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: false, message: `${app.name} 命中系统关键组件黑名单，已拒绝` });
          continue;
        }
        if (a.action === 'uninstall') {
          debloatApps = debloatApps.filter((x) => x.fullName !== a.fullName);
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: true, message: '已卸载' });
        } else if (a.action === 'disable') {
          app.backgroundDisabled = true;
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: true, message: '已禁用后台与启动任务' });
        } else if (a.action === 'enable') {
          app.backgroundDisabled = false;
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: true, message: '已恢复后台权限' });
        } else {
          results.push({ fullName: a.fullName, name: a.name, action: a.action, ok: true, message: '保留' });
        }
      }
      const okCount = results.filter((r) => r.ok).length;
      addLog('info', 'debloat', `批量应用完成：成功 ${okCount} 项`);
      emit('health', clone(health));
      return { results };
    }
    case 'privacy.list':
      return { items: clone(privacyItems) };
    case 'privacy.set': {
      const item = privacyItems.find((p) => p.id === args.id);
      if (!item) throw new Error('未知的隐私项目');
      item.active = !!args.active;
      addLog('info', 'privacy', `${item.active ? '启用' : '关闭'}：${item.name}`);
      recalcHealth();
      emit('health', clone(health));
      return clone(item);
    }
    case 'gpu.info':
      return clone(gpuInfo);
    case 'gpu.setHags': {
      gpuInfo.hags.enabled = !!args.enabled;
      gpuInfo.hags.value = args.enabled ? 2 : 1;
      addLog('info', 'gpu', `${args.enabled ? '开启' : '关闭'} HAGS（重启后生效）`);
      return clone(gpuInfo.hags);
    }
    case 'gpu.openPanel':
      return { opened: args.vendor === 'nvidia' ? 'NVIDIA 控制面板' : args.vendor === 'amd' ? 'AMD Software' : 'Windows 设置 · 图形', fallback: false };
    case 'gpu.setPreference': {
      if (args.mode === 'remove') gpuInfo.preferences = gpuInfo.preferences.filter((p: any) => p.exe !== args.exe);
      else if (args.mode === 'system') gpuInfo.preferences = gpuInfo.preferences.filter((p: any) => p.exe !== args.exe);
      else {
        const existing = gpuInfo.preferences.find((p: any) => p.exe === args.exe);
        if (existing) existing.mode = args.mode;
        else gpuInfo.preferences.push({ exe: args.exe, value: `GpuPreference=${args.mode === 'high' ? 2 : 1};`, mode: args.mode });
      }
      return clone(gpuInfo);
    }
    case 'gpu.setFso': {
      gpuInfo.fsoEntries = gpuInfo.fsoEntries.filter((p: any) => p.exe !== args.exe);
      if (args.disabled) gpuInfo.fsoEntries.push({ exe: args.exe, value: '~ DISABLEDXMAXIMIZEDWINDOWEDMODE', fsoDisabled: true });
      return clone(gpuInfo);
    }
    case 'memory.info':
      return memoryInfo();
    case 'memory.boost': {
      if (scene.gameMode) throw new Error('游戏模式中已暂停内存加速，避免引起游戏卡顿；请先退出游戏模式');
      const labels: Record<string, string> = {
        trimWorkingSets: '回收后台进程工作集',
        emptyWorkingSets: '清空全部进程工作集',
        emptyFileCache: '清空系统文件缓存',
        flushModified: '刷新已修改页面列表',
        purgeLowPriority: '清空低优先级待机列表',
        purgeStandby: '清空待机列表',
      };
      const keys = Object.keys(labels).filter((k) => Boolean((args as any)[k]));
      if (!keys.length) throw new Error('请至少选择一种内存优化方式');
      const before = metrics.memUsedGb;
      const freed = +(0.6 + keys.length * 0.45 + Math.random() * 0.8).toFixed(2);
      const after = +Math.max(6, before - freed).toFixed(2);
      metrics = { ...metrics, memUsedGb: after, memPercent: +((after / 31.2) * 100).toFixed(1) };
      const methods = keys.map((k) => ({
        key: k,
        label: labels[k],
        ok: true,
        message: k === 'trimWorkingSets' ? '回收 9 个后台进程' : `已完成${labels[k]}`,
      }));
      const standby = methods.find((m) => m.key === 'purgeStandby');
      addLog('success', 'memory', `内存加速完成：释放约 ${(freed * 1024).toFixed(0)} MB，完成 ${methods.length} 项清理`);
      return {
        beforeUsedGb: before,
        afterUsedGb: after,
        freedMb: Math.round(freed * 1024),
        trimmed: keys.includes('trimWorkingSets') ? 9 : 0,
        standbyPurged: Boolean(standby),
        standbyMessage: null,
        methods,
        note: '内存加速会按所选项目回收工作集、系统文件缓存与待机/页面列表；Windows 会按需重新载入页面，属正常现象。',
      };
    }
    case 'network.info':
      return clone(netInfo);
    case 'winupdate.info':
      return winUpdateInfo();
    case 'winupdate.pause': {
      winUpdateState.start = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
      winUpdateState.expiry = '9999-12-31T23:59:59Z';
      winUpdateState.autoRenew = true;
      winUpdateState.policyNoAutoUpdate = false;
      settings.windowsUpdatePaused = true;
      addLog('success', 'winupdate', '已暂停 Windows 更新至 9999-12-31，并启用启动时与每小时自动续期');
      const info = winUpdateInfo();
      emit('winupdate', info);
      return info;
    }
    case 'winupdate.resume': {
      winUpdateState.start = null;
      winUpdateState.expiry = null;
      winUpdateState.autoRenew = false;
      winUpdateState.policyNoAutoUpdate = false;
      settings.windowsUpdatePaused = false;
      addLog('info', 'winupdate', '已恢复 Windows 更新（清除暂停日期、最大暂停天数与兼容策略）');
      const info = winUpdateInfo();
      emit('winupdate', info);
      return info;
    }
    case 'network.setDns': {
      if (args.preset === 'custom') {
        const list = (args.custom || []).filter(Boolean);
        const list6 = (args.custom6 || []).filter(Boolean);
        if (!list.length && !list6.length) throw new Error('请至少填写一个 IPv4 或 IPv6 DNS 地址');
        netInfo.dns = list;
        netInfo.dns6 = list6;
        netInfo.dhcp = !list.length;
        netInfo.dhcp6 = !list6.length;
        addLog('info', 'network', `DNS 设置已应用：custom`);
      } else {
        const p = netInfo.presets.find((x: any) => x.id === args.preset);
        if (!p) throw new Error('未知的 DNS 预设');
        netInfo.dns = p.id === 'dhcp' ? ['192.168.1.1'] : p.servers;
        netInfo.dns6 = p.id === 'dhcp' ? ['fe80::1'] : (p.serversV6 || []);
        netInfo.dhcp = p.id === 'dhcp';
        netInfo.dhcp6 = p.id === 'dhcp' || !(p.serversV6 || []).length;
        addLog('info', 'network', `DNS 设置已应用：${p.id}`);
      }
      return clone(netInfo);
    }
    case 'network.testDns': {
      const base: Record<string, number> = { ali: 18, dnspod: 21, baidu: 34, dns114: 42, bytedance: 26, cloudflare: 158, google: 176, quad9: 210, opendns: 198, adguard: 226 };
      const items = netInfo.presets
        .filter((p: any) => p.id !== 'dhcp')
        .map((p: any) => {
          const avg = (base[p.id] ?? 90) + (Math.random() * 4 - 2);
          const jitter = +(1 + Math.random() * (p.region === 'cn' ? 4 : 12)).toFixed(1);
          return {
            id: p.id,
            avg,
            jitter,
            successRate: p.region === 'cn' ? 1 : 0.75,
            v4: avg,
            v6: p.serversV6?.length ? +(avg + 4).toFixed(1) : null,
            samples: 4,
            rounds: 4,
          };
        })
        .sort((a: any, b: any) => a.avg + a.jitter * 1.5 - (b.avg + b.jitter * 1.5));
      const rec = items[0];
      const results = items.map((m: any) => {
        const score = +(m.avg + m.jitter * 1.5 + (1 - m.successRate) * 160).toFixed(1);
        const isRec = m.id === rec.id;
        const unstable = m.successRate < 0.75 || m.jitter > Math.max(30, m.avg * 0.8);
        const verdict = isRec ? 'recommended' : unstable ? 'unstable' : score <= (rec.avg + rec.jitter * 1.5) * 1.25 + 10 ? 'good' : score <= (rec.avg + rec.jitter * 1.5) * 1.8 + 30 ? 'fair' : 'slow';
        const labels: Record<string, string> = { recommended: '推荐', good: '可用', unstable: '不稳定', fair: '一般', slow: '较慢' };
        const verdictLabel = labels[verdict] || '一般';
        return {
          id: m.id,
          latencyMs: +m.avg.toFixed(1),
          avgMs: +m.avg.toFixed(1),
          jitterMs: m.jitter,
          successRate: m.successRate,
          samples: m.samples,
          rounds: m.rounds,
          v4Ms: +m.v4.toFixed(1),
          v6Ms: m.v6,
          score,
          ok: true,
          verdict,
          verdictLabel,
        };
      });
      const recName = netInfo.presets.find((p: any) => p.id === rec.id)?.name || rec.id;
      return {
        results,
        recommendedId: rec.id,
        recommendedName: recName,
        reason: `综合延迟与稳定性最优：平均 ${rec.avg.toFixed(1)} ms，抖动 ${rec.jitter.toFixed(1)} ms，成功率 ${Math.round(rec.successRate * 100)}%`,
        keptCurrent: false,
        rounds: 4,
        ts: nowMs(),
      };
    }
    case 'startup.applyRecommended': {
      let disabled = 0;
      let skipped = 0;
      for (const item of startupItems) {
        if (!item.enabled || !item.canToggle || item.risk !== 'safe') continue;
        if (item.kind !== 'run' && item.kind !== 'startupFolder') {
          skipped++;
          continue;
        }
        item.enabled = false;
        disabled++;
      }
      addLog('success', 'startup', `启动项推荐方案已应用：禁用 ${disabled} 项安全启动项`);
      recalcHealth();
      emit('health', clone(health));
      return { disabled, skipped, errors: [] };
    }
    case 'update.check':
      return {
        currentVersion: caps.appVersion,
        currentVersionCode: 20322,
        latest: {
          version: '0.2.0',
          versionCode: 20305,
          pkgUrl: 'https://example.invalid/Minima-0.2.0.exe',
          sha256: 'c117c05c37e710f379c79642ababd47a9c0919401cb4bbb0f2dd1ea8cbbe48bd',
          size: 6725203,
          releaseTime: '2026-12-26T12:00:00+08:00',
          notes: [
            '新增独立软件更新页，启动时自动检查并在发现新版本时提醒',
            '性能悬浮窗移除标题文字，新增 CPU / GPU 独立功耗、丢包率与延迟',
            '修复悬浮窗数值与单位重叠的问题',
            '优化紫粉渐变配色与按钮样式，美化下拉选择框',
          ],
        },
        hasUpdate: true,
      };
    case 'update.install': {
      const ver = '0.2.0';
      addLog('info', 'app', `已下载并校验更新包 v${ver}，准备重启应用`);
      return { ok: true, path: 'C:\\Users\\User\\AppData\\Local\\Minima\\updates\\Minima-update.exe', version: ver, restart: true };
    }
    case 'network.setTweak': {
      const t = netInfo.tweaks.find((x: any) => x.id === args.id);
      if (!t) throw new Error('未知的网络调优项');
      t.active = !!args.enabled;
      addLog('info', 'network', `${t.active ? '启用' : '关闭'}：${t.id}`);
      return clone(netInfo);
    }
    case 'settings.get':
      return clone(settings);
    case 'settings.update': {
      deepMerge(settings, args);
      if (settings.overlay) emit('overlay', clone(settings.overlay));
      if (args.backgroundEcoqos !== undefined) {
        if (settings.backgroundEcoqos) {
          processes = processes.map((p) => (!p.protected && !p.isForeground && !p.isGame && ['Code.exe', 'WeChat.exe', 'QQ.exe', 'Discord.exe', 'Steam.exe', 'NVIDIA Overlay.exe'].includes(p.name) ? { ...p, eco: true, status: 'eco', priority: 'below' } : p));
          addLog('info', 'process', '开启后台能效（EcoQoS）：影响 8 个进程');
        } else {
          processes = processes.map((p) => (p.eco ? { ...p, eco: false, status: 'normal', priority: 'normal' } : p));
          addLog('info', 'process', '关闭后台能效（EcoQoS）：影响 8 个进程');
        }
        metrics = { ...metrics, ecoCount: processes.filter((p) => p.eco).length };
        emit('processes', { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() });
      }
      recalcHealth();
      emit('health', clone(health));
      return { settings: clone(settings) };
    }
    case 'overlay.set': {
      Object.assign(settings.overlay, args);
      emit('overlay', clone(settings.overlay));
      return { overlay: clone(settings.overlay) };
    }
    case 'settings.applyRecommended': {
      settings.modules = { monitor: true, game: true, startup: true, cleanup: true, debloat: true, gpu: true, memory: true, network: true, winupdate: true };
      settings.autoStart = true;
      settings.autoGameMode = true;
      settings.backgroundEcoqos = true;
      settings.confirmDangerous = true;
      settings.overlay = { enabled: true, position: 'top-right', metrics: ['cpu', 'gpu', 'ram', 'fps', 'temp', 'cpupower', 'gpupower'], opacity: 0.92 };
      emit('overlay', clone(settings.overlay));
      settings.autoMaintenance = true;
      settings.maintenanceIntervalMin = 60;
      settings.autoMemoryClean = true;
      settings.memoryCleanThreshold = 90;
      settings.memoryCleanIntervalMin = 30;
      settings.memoryCleanMethods = ['trimWorkingSets', 'emptyFileCache', 'purgeLowPriority'];
      settings.game = clone(recommendedGame);
      settings.cleanupCategories = ['userTemp', 'winTemp', 'updateCache', 'deliveryOpt', 'crashDumps', 'thumbCache', 'recycleBin'];
      settings.recommendedAppliedAt = nowSec();
      privacyItems = privacyItems.map((p) => (p.recommended && p.supported ? { ...p, active: true } : p));
      processes = processes.map((p) => (!p.protected && !p.isForeground && !p.isGame && ['Code.exe', 'WeChat.exe', 'QQ.exe', 'Discord.exe', 'Steam.exe', 'NVIDIA Overlay.exe'].includes(p.name) ? { ...p, eco: true, status: 'eco', priority: 'below' } : p));
      metrics = { ...metrics, ecoCount: processes.filter((p) => p.eco).length };
      recalcHealth();
      addLog('success', 'settings', '已应用推荐配置：6 项隐私保护生效，0 项待提权后处理');
      emit('health', clone(health));
      emit('processes', { updated: clone(processes), removed: [], ts: nowMs(), summary: summary() });
      return { settings: clone(settings), privacyApplied: privacyItems.filter((p) => p.recommended).map((p) => p.id), skipped: [] };
    }
    case 'system.elevate':
      return { ok: true };
    case 'system.open':
      return { ok: true };
    case 'changes.list':
      return { changes: clone(changes), unrestored: changes.filter((c) => !c.restored).length };
    case 'changes.restore': {
      const c = changes.find((x) => x.id === args.id);
      if (!c) throw new Error('未找到该备份记录');
      if (c.restored) throw new Error('该更改已经还原');
      c.restored = true;
      addLog('success', 'changes', `已还原：${c.label}`);
      recalcHealth();
      emit('health', clone(health));
      return { changes: clone(changes), unrestored: changes.filter((x) => !x.restored).length, health: clone(health) };
    }
    case 'changes.restoreAll': {
      let restored = 0;
      changes.forEach((c) => {
        if (!c.restored) {
          c.restored = true;
          restored++;
        }
      });
      addLog('success', 'changes', `批量还原完成：成功 ${restored} 项，失败 0 项`);
      recalcHealth();
      emit('health', clone(health));
      return { restored, errors: [], changes: clone(changes), unrestored: 0, health: clone(health) };
    }
    case 'app.quit':
      return { ok: true };
    default:
      throw new Error(`模拟后端未实现命令: ${cmd}`);
  }
}
