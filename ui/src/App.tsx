import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Check,
  ChevronRight,
  Clock,
  Download,
  Gamepad2,
  Gauge,
  LayoutDashboard,
  Leaf,
  MemoryStick,
  Monitor,
  PackageX,
  PictureInPicture2,
  RefreshCw,
  Rocket,
  Settings as SettingsIcon,
  Sparkles,
  Trash2,
  Wifi,
  X,
  Zap,
  type IconComponent,
} from './components/icons';
import { call, initBridge, onEvent } from './api';
import type { AppCtx, ConfirmOptions } from './ctx';
import { formatAgo, formatBytes, formatDuration } from './format';
import type {
  Bootstrap,
  GameSession,
  Health,
  Library,
  LogEntry,
  Metrics,
  Modules,
  OverlayConfig,
  PageId,
  ProcessDelta,
  ProcessInfo,
  ProcessSummary,
  Scene,
  Settings,
  ToastItem,
  UpdateCheckResult,
} from './types';
import { Modal, Spinner, Toasts } from './components/ui';
import { LogoMark } from './components/Logo';
import Dashboard from './pages/Dashboard';

// 页面按需加载：首屏只解析总览页，其余页面首次访问时再加载对应分包，降低启动解析与常驻内存
const Performance = lazy(() => import('./pages/Performance'));
const GameCenter = lazy(() => import('./pages/GameCenter'));
const Startup = lazy(() => import('./pages/Startup'));
const Cleanup = lazy(() => import('./pages/Cleanup'));
const Debloat = lazy(() => import('./pages/Debloat'));
const Gpu = lazy(() => import('./pages/Gpu'));
const Memory = lazy(() => import('./pages/Memory'));
const Network = lazy(() => import('./pages/Network'));
const WinUpdate = lazy(() => import('./pages/WinUpdate'));
const UpdatePage = lazy(() => import('./pages/Update'));
const SettingsPage = lazy(() => import('./pages/Settings'));

initBridge();

const NAV: { group: string; items: { id: PageId; label: string; icon: IconComponent; module?: keyof Modules; sub?: string }[] }[] = [
  {
    group: '指挥中心',
    items: [
      { id: 'dashboard', label: '系统总览', icon: LayoutDashboard },
      { id: 'performance', label: '性能监控', icon: Activity, module: 'monitor' },
      { id: 'game', label: '游戏模式', icon: Gamepad2, module: 'game' },
    ],
  },
  {
    group: '系统调校',
    items: [
      { id: 'startup', label: '启动管理', icon: Rocket, module: 'startup' },
      { id: 'cleanup', label: '系统清理', icon: Trash2, module: 'cleanup' },
      { id: 'debloat', label: '精简瘦身', icon: PackageX, module: 'debloat' },
      { id: 'gpu', label: '显卡管理', icon: Monitor, module: 'gpu' },
      { id: 'memory', label: '内存管理', icon: MemoryStick, module: 'memory' },
      { id: 'network', label: '网络优化', icon: Wifi, module: 'network' },
      { id: 'winupdate', label: '更新管理', icon: RefreshCw, module: 'winupdate' },
    ],
  },
  {
    group: '控制中心',
    items: [
      { id: 'update', label: '软件更新', icon: Download },
      { id: 'settings', label: '设置还原', icon: SettingsIcon },
    ],
  },
];

const PAGE_MODULE: Partial<Record<PageId, keyof Modules>> = {
  performance: 'monitor',
  game: 'game',
  startup: 'startup',
  cleanup: 'cleanup',
  debloat: 'debloat',
  gpu: 'gpu',
  memory: 'memory',
  network: 'network',
  winupdate: 'winupdate',
};

function pageEnabled(page: PageId, settings: Settings): boolean {
  const mod = PAGE_MODULE[page];
  return !mod || settings.modules[mod];
}

function errMsg(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

/** 页面级错误边界：单个页面渲染异常时不至于整窗白屏，并上报本地日志 */
class ErrorBoundary extends React.Component<{ children: React.ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false, message: '' };

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return { hasError: true, message: errMsg(error) };
  }

  componentDidCatch(error: unknown, info: React.ErrorInfo) {
    const detail = `${errMsg(error)}${info.componentStack ? ` | ${info.componentStack.slice(0, 300)}` : ''}`;
    void call('client.log', { message: detail }).catch(() => undefined);
    console.error(error, info);
  }

  render() {
    if (!this.state.hasError) return this.props.children;
    return (
      <div className="page">
        <div className="warn-banner">
          <AlertTriangle size={16} />
          <span>页面渲染出现异常：{this.state.message || '未知错误'}</span>
          <button className="btn btn--primary btn--sm" onClick={() => window.location.reload()}>重新加载</button>
        </div>
      </div>
    );
  }
}

interface ConfirmState extends ConfirmOptions {
  resolve: (ok: boolean) => void;
  ack: boolean;
}

export default function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [caps, setCaps] = useState<Bootstrap['capabilities'] | null>(null);
  const [metrics, setMetrics] = useState<Metrics | null>(null);
  const [history, setHistory] = useState<Metrics[]>([]);
  const [scene, setScene] = useState<Scene | null>(null);
  const [health, setHealth] = useState<Health | null>(null);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [library, setLibrary] = useState<Library | null>(null);
  const [sessions, setSessions] = useState<GameSession[]>([]);
  const [procs, setProcs] = useState<Map<number, ProcessInfo>>(new Map());
  const [procSummary, setProcSummary] = useState<ProcessSummary>({ total: 0, eco: 0, foregroundPid: 0, gamePid: 0 });
  const [unrestored, setUnrestored] = useState(0);
  const [page, setPage] = useState<PageId>('dashboard');
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [confirmState, setConfirmState] = useState<ConfirmState | null>(null);
  const [nowMs, setNowMs] = useState(Date.now());
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const toastId = useRef(0);
  const contentRef = useRef<HTMLDivElement>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const updateCheckingRef = useRef(false);
  const updateNotifiedRef = useRef(false);
  const autoUpdateCheckedRef = useRef(false);
  const autoUpdateStartedRef = useRef(false);

  const toast = useCallback((type: ToastItem['type'], title: string, message?: string) => {
    const id = ++toastId.current;
    setToasts((prev) => [...prev.slice(-4), { id, type, title, message }]);
    window.setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 4600);
  }, []);

  const dismissToast = useCallback((id: number) => setToasts((prev) => prev.filter((t) => t.id !== id)), []);

  const checkUpdate = useCallback(
    async (silent = false): Promise<UpdateCheckResult | null> => {
      if (updateCheckingRef.current) return null;
      updateCheckingRef.current = true;
      setUpdateChecking(true);
      if (!silent) setUpdateError(null);
      try {
        const res = await call<UpdateCheckResult>('update.check');
        setUpdateInfo(res);
        setUpdateError(null);
        if (res.hasUpdate) {
          // 仅当用户明确开启自动更新（autoUpdate === true）才会自动下载安装
          const autoEnabled = settings?.autoUpdate === true;
          if (autoEnabled && !autoUpdateStartedRef.current && res.latest?.pkgUrl) {
            autoUpdateStartedRef.current = true;
            updateNotifiedRef.current = true;
            setUpdateInstalling(true);
            toast('info', `发现新版本 v${res.latest.version}`, '已开启自动更新，正在后台下载并校验更新包…');
            try {
              await call('update.install');
              toast('success', '更新包已下载并校验', '即将重启并应用新版本，若启动失败会自动回滚…');
              window.setTimeout(() => {
                void call('app.quit').catch(() => undefined);
              }, 1200);
            } catch (e) {
              autoUpdateStartedRef.current = false;
              setUpdateInstalling(false);
              toast('error', '自动更新失败', errMsg(e));
            }
          } else if (!updateNotifiedRef.current) {
            updateNotifiedRef.current = true;
            toast('info', `发现新版本 v${res.latest.version}`, '点击右上角提示或左侧「软件更新」查看更新内容');
          } else if (!silent) {
            toast('success', `发现新版本 v${res.latest.version}`, `当前 v${res.currentVersion}，可前往「软件更新」安装`);
          }
        } else if (!silent) {
          toast('info', '已是最新版本', `当前 v${res.currentVersion}（${res.currentVersionCode}）`);
        }
        return res;
      } catch (e) {
        const msg = errMsg(e);
        if (!silent) {
          setUpdateError(msg);
          toast('error', '检查更新失败', msg);
        }
        return null;
      } finally {
        updateCheckingRef.current = false;
        setUpdateChecking(false);
      }
    },
    [toast, settings?.autoUpdate],
  );

  useEffect(() => {
    if (caps && !autoUpdateCheckedRef.current) {
      autoUpdateCheckedRef.current = true;
      void checkUpdate(true);
    }
  }, [caps, checkUpdate]);

  const load = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const data = await call<Bootstrap>('bootstrap');
      setCaps(data.capabilities);
      setSettings(data.settings);
      setMetrics(data.metrics);
      setHistory(data.metricsHistory && data.metricsHistory.length > 0 ? data.metricsHistory.slice(-90) : [data.metrics]);
      setScene(data.scene);
      setHealth(data.health);
      setLogs(data.logs);
      setLibrary(data.library);
      setSessions(data.sessions);
      setProcs(new Map(data.processes.map((p) => [p.pid, p])));
      setProcSummary(data.processSummary);
      setUnrestored(data.unrestored);
      const launch = data.settings.launchPage as PageId;
      setPage(launch && pageEnabled(launch, data.settings) ? launch : 'dashboard');
    } catch (e) {
      setLoadError(errMsg(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const offs = [
      onEvent('metrics', (m: Metrics) => {
        setMetrics(m);
        setHistory((h) => [...h.slice(-89), m]);
      }),
      onEvent('scene', (s: Scene) => setScene(s)),
      onEvent('processes', (d: ProcessDelta) => {
        setProcs((prev) => {
          const next = new Map(prev);
          (d.updated || []).forEach((p) => next.set(p.pid, p));
          (d.removed || []).forEach((pid) => next.delete(pid));
          return next;
        });
        if (d.summary) setProcSummary(d.summary);
      }),
      onEvent('health', (h: Health) => setHealth(h)),
      onEvent('log', (entry: LogEntry) => setLogs((l) => [entry, ...l].slice(0, 80))),
      onEvent('game.session', (payload: { id: number; session: GameSession }) => {
        if (payload?.session) {
          setSessions((s) => [payload.session, ...s].slice(0, 30));
          toast(
            'success',
            '游戏会话已记录',
            `${payload.session.game} · 时长 ${formatDuration(payload.session.durationSec)} · 卡顿 ${payload.session.stutters} 次`,
          );
        }
      }),
      onEvent('library', (lib: Library) => setLibrary(lib)),
      onEvent('maintenance', (p: { freedBytes: number; deletedFiles: number }) => {
        toast('success', '自动维护完成', `释放 ${formatBytes(p.freedBytes)}，删除 ${p.deletedFiles} 个文件`);
      }),
      onEvent('overlay', (ov: OverlayConfig) => {
        setSettings((s) => (s ? { ...s, overlay: ov } : s));
      }),
    ];
    return () => offs.forEach((off) => off());
  }, [toast]);

  useEffect(() => {
    const t = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);

  useEffect(() => {
    contentRef.current?.scrollTo({ top: 0 });
  }, [page]);

  const confirm = useCallback(
    (opts: ConfirmOptions) => {
      // 关闭二次确认后直接执行普通操作；卸载应用、结束进程、清理文件、还原全部更改等高危操作仍强制确认
      if (settings?.confirmDangerous === false && !opts.force) {
        return Promise.resolve(true);
      }
      return new Promise<boolean>((resolve) => {
        setConfirmState({ ...opts, resolve, ack: false });
      });
    },
    [settings?.confirmDangerous],
  );

  const closeConfirm = (ok: boolean) => {
    setConfirmState((cs) => {
      cs?.resolve(ok);
      return null;
    });
  };

  const updateSettings = useCallback(
    async (patch: Record<string, any>): Promise<boolean> => {
      try {
        const res = await call<{ settings: Settings }>('settings.update', patch);
        setSettings(res.settings);
        return true;
      } catch (e) {
        toast('error', '设置保存失败', errMsg(e));
        return false;
      }
    },
    [toast],
  );

  const setOverlay = useCallback(
    async (patch: Partial<OverlayConfig>) => {
      try {
        const res = await call<{ overlay: OverlayConfig }>('overlay.set', patch);
        setSettings((s) => (s ? { ...s, overlay: res.overlay } : s));
      } catch (e) {
        toast('error', '悬浮窗设置失败', errMsg(e));
      }
    },
    [toast],
  );

  const refreshHealth = useCallback(async () => {
    try {
      setHealth(await call<Health>('health.get'));
    } catch {
      /* ignore */
    }
  }, []);

  const refreshChanges = useCallback(async () => {
    try {
      const res = await call<{ unrestored: number }>('changes.list', { limit: 100 });
      setUnrestored(res.unrestored);
    } catch {
      /* ignore */
    }
  }, []);

  const reloadBootstrap = useCallback(async () => {
    try {
      const data = await call<Bootstrap>('bootstrap');
      setSettings(data.settings);
      setScene(data.scene);
      setHealth(data.health);
      setLogs(data.logs);
      setLibrary(data.library);
      setSessions(data.sessions);
      setProcs(new Map(data.processes.map((p) => [p.pid, p])));
      setProcSummary(data.processSummary);
      setUnrestored(data.unrestored);
    } catch (e) {
      toast('error', '刷新失败', errMsg(e));
    }
  }, [toast]);

  const toggleGameMode = useCallback(async () => {
    if (!scene) return;
    try {
      const res = scene.gameMode ? await call<Scene>('game.exit') : await call<Scene>('game.enter');
      setScene(res);
      toast(res.gameMode ? 'success' : 'info', res.gameMode ? '游戏模式已开启' : '已退出游戏模式', res.gameMode ? '后台进程已切换为 EcoQoS 效率模式，电源方案已切换为高性能' : '已恢复桌面场景策略');
      void refreshHealth();
    } catch (e) {
      toast('error', '场景切换失败', errMsg(e));
    }
  }, [scene, toast, refreshHealth]);

  const applyRecommended = useCallback(async () => {
    const ok = await confirm({
      title: '应用推荐配置？',
      eyebrow: 'RECOMMENDED PROFILE',
      tone: 'lime',
      message: '将按推荐配置开启推荐开关；未推荐的开关保持关闭，需要时再手动开启。所有注册表修改都会记录备份，可随时还原。',
      details: [
        '开启：所有功能模块、开机自启动、危险操作二次确认、自动识别游戏、后台 EcoQoS、桌面性能悬浮窗',
        '开启：自动维护（每 60 分钟）、自动内存清理（90% / 30 分钟）、推荐清理项与推荐游戏策略（含 GPU 高性能偏好）',
        '开启 6 项推荐隐私保护：遥测、广告 ID、活动历史、开始菜单推荐、锁屏广告、传递优化 P2P',
        '保持关闭：自动更新、游戏静音通知、关闭全屏优化、高级内存清理项，需要时可在对应页面手动开启',
        '所有系统更改可在「设置与还原」中逐项或一键恢复',
      ],
      confirmLabel: '应用推荐配置',
      ackText: '我了解将写入可还原的系统策略与注册表设置',
    });
    if (!ok) return;
    try {
      const res = await call<{ settings: Settings; skipped: string[]; privacyApplied: string[] }>('settings.applyRecommended');
      setSettings(res.settings);
      await refreshHealth();
      await refreshChanges();
      toast('success', '推荐配置已生效', `${res.privacyApplied.length} 项隐私保护已开启${res.skipped.length ? `，${res.skipped.length} 项待处理` : ''}`);
      (res.skipped || []).slice(0, 3).forEach((m) => toast('warn', '部分项目未生效', m));
    } catch (e) {
      toast('error', '应用推荐配置失败', errMsg(e));
    }
  }, [confirm, refreshHealth, refreshChanges, toast]);

  const navigate = useCallback((next: PageId) => setPage(next), []);

  const processList = useMemo(() => Array.from(procs.values()), [procs]);

  const ctx: AppCtx | null = useMemo(() => {
    if (!caps || !settings || !metrics || !scene || !health || !library) return null;
    return {
      caps,
      settings,
      metrics,
      history,
      scene,
      health,
      logs,
      library,
      sessions,
      processes: processList,
      processSummary: procSummary,
      unrestored,
      nowMs,
      updateSettings,
      setOverlay,
      applyRecommended: () => void applyRecommended(),
      confirm,
      toast,
      refreshHealth,
      refreshChanges,
      toggleGameMode,
      navigate,
      reloadBootstrap,
      updateInfo,
      updateChecking,
      updateInstalling,
      updateError,
      checkUpdate,
    };
  }, [
    caps, settings, metrics, history, scene, health, logs, library, sessions, processList, procSummary, unrestored, nowMs,
    updateSettings, setOverlay, applyRecommended, confirm, toast, refreshHealth, refreshChanges, toggleGameMode, navigate, reloadBootstrap,
    updateInfo, updateChecking, updateInstalling, updateError, checkUpdate,
  ]);

  useEffect(() => {
    if (settings && !pageEnabled(page, settings)) {
      setPage('dashboard');
    }
  }, [settings, page]);

  if (loading || !ctx || !settings || !scene || !health || !caps || !metrics) {
    return (
      <div className="boot-screen">
        <div className="boot-logo">
          <LogoMark size={46} />
          <div>
            <div className="boot-brand">Minima</div>
            <div className="boot-sub">Windows 11 优化控制台</div>
          </div>
        </div>
        {loadError ? (
          <div className="boot-error">
            <AlertTriangle size={18} />
            <span>核心初始化失败：{loadError}</span>
            <button className="btn btn--primary btn--sm" onClick={() => void load()}>重试</button>
          </div>
        ) : (
          <div className="boot-loading"><Spinner size={18} /> 正在初始化性能引擎与场景规则…</div>
        )}
      </div>
    );
  }

  const nav = NAV.map((g) => ({
    ...g,
    items: g.items.filter((it) => pageEnabled(it.id, settings)),
  })).filter((g) => g.items.length > 0);

  const renderPage = () => {
    switch (page) {
      case 'performance':
        return <Performance ctx={ctx} />;
      case 'game':
        return <GameCenter ctx={ctx} />;
      case 'startup':
        return <Startup ctx={ctx} />;
      case 'cleanup':
        return <Cleanup ctx={ctx} />;
      case 'debloat':
        return <Debloat ctx={ctx} />;
      case 'gpu':
        return <Gpu ctx={ctx} />;
      case 'memory':
        return <Memory ctx={ctx} />;
      case 'network':
        return <Network ctx={ctx} />;
      case 'winupdate':
        return <WinUpdate ctx={ctx} />;
      case 'update':
        return <UpdatePage ctx={ctx} />;
      case 'settings':
        return <SettingsPage ctx={ctx} />;
      default:
        return <Dashboard ctx={ctx} />;
    }
  };

  const clock = new Date(nowMs);
  const clockStr = `${String(clock.getHours()).padStart(2, '0')}:${String(clock.getMinutes()).padStart(2, '0')}:${String(clock.getSeconds()).padStart(2, '0')}`;
  const dateStr = `${clock.getMonth() + 1}/${clock.getDate()}`;
  const fg = scene.foreground;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <LogoMark size={32} />
          <div>
            <div className="brand-name">Minima</div>
            <div className="brand-sub">Windows 11 优化控制台</div>
          </div>
        </div>

        <nav className="nav">
          {nav.map((group) => (
            <div className="nav-group" key={group.group}>
              <div className="nav-label">{group.group}</div>
              {group.items.map((item) => {
                const Icon = item.icon;
                const active = page === item.id;
                return (
                  <button key={item.id} className={`nav-item ${active ? 'is-active' : ''}`} onClick={() => setPage(item.id)}>
                    <Icon size={17} strokeWidth={1.8} />
                    <span>{item.label}</span>
                    {item.id === 'game' && scene.gameMode && <span className="nav-live" />}
                    {item.id === 'update' && updateInfo?.hasUpdate && <span className="nav-badge">新版本</span>}
                    {active && <ChevronRight size={14} className="nav-arrow" />}
                  </button>
                );
              })}
            </div>
          ))}
        </nav>

        <div className="sidebar-foot">
          <div className="side-card">
            <div className="side-card-top">
              <span className="side-label">系统健康</span>
              <span className="side-score">{health.score}</span>
            </div>
            <div className="side-card-desc">
              {unrestored > 0 ? `${unrestored} 项系统更改可还原` : '当前没有待还原的系统更改'}
            </div>
          </div>
          <div className="side-meta">
            <span>v{caps.appVersion}</span>
            <span>{caps.osName} · {caps.osDisplayVersion || caps.osBuild}</span>
          </div>
        </div>
      </aside>

      <div className="main-col">
        <header className="topbar">
          <div className="topbar-left">
            <div className={`scene-pill ${scene.gameMode ? 'is-game' : ''}`}>
              <span className="pulse-dot" />
              <span className="scene-pill-text">
                {scene.gameMode ? '游戏模式' : '桌面模式'}
                <em>{scene.gameMode ? (scene.game?.short || scene.game?.name) : '常规使用'}</em>
              </span>
            </div>
            <div className="top-chip top-chip--fg" title={fg.title || fg.exe}>
              <Monitor size={14} />
              <span className="top-chip-label">前台</span>
              <span className="top-chip-strong">{fg.name || '—'}</span>
            </div>
          </div>
          <div className="topbar-right">
            {updateInfo?.hasUpdate && (
              <button className="update-chip" onClick={() => setPage('update')} title={`发现新版本 v${updateInfo.latest.version}，点击查看更新内容`}>
                <Download size={14} />
                <span>新版本 v{updateInfo.latest.version}</span>
              </button>
            )}
            <div className="top-chip" title="当前电源方案">
              <Zap size={14} className="ic-yellow" />
              <span className="top-chip-label">电源</span>
              <span className="top-chip-strong">{scene.powerPlan.name}</span>
            </div>
            <div className="top-chip" title="由本工具接管的 EcoQoS 后台进程">
              <Leaf size={14} className="ic-lime" />
              <span className="top-chip-label">EcoQoS</span>
              <span className="top-chip-strong">{metrics.ecoCount}</span>
            </div>
            <div className="clock" title={`${dateStr} ${clockStr}`}>
              <Clock size={14} />
              <span>{clockStr}</span>
            </div>
          </div>
        </header>

        <main className="content" ref={contentRef}>
          <div className="content-inner">
            <ErrorBoundary key={page}>
              <Suspense fallback={<div className="page-loading"><Spinner size={18} /> 正在加载页面…</div>}>
                {renderPage()}
              </Suspense>
            </ErrorBoundary>
          </div>
        </main>
      </div>

      <Toasts toasts={toasts} onDismiss={dismissToast} />

      <Modal
        open={!!confirmState}
        title={confirmState?.title || ''}
        eyebrow={confirmState?.eyebrow}
        tone={confirmState?.tone === 'danger' ? 'danger' : confirmState?.tone === 'lime' ? 'lime' : 'default'}
        onClose={() => closeConfirm(false)}
        footer={
          confirmState && (
            <>
              <button
                className={`btn ${confirmState.tone === 'danger' ? 'btn--danger' : 'btn--primary'}`}
                disabled={!!confirmState.ackText && !confirmState.ack}
                onClick={() => closeConfirm(true)}
              >
                {confirmState.confirmLabel || '确认'}
              </button>
              <button className="btn btn--ghost" onClick={() => closeConfirm(false)}>{confirmState.cancelLabel || '取消'}</button>
            </>
          )
        }
      >
        {confirmState && (
          <div className="confirm-body">
            {confirmState.message && <div className="confirm-msg">{confirmState.message}</div>}
            {confirmState.details && confirmState.details.length > 0 && (
              <ul className="confirm-list">
                {confirmState.details.map((d, i) => (
                  <li key={i}><Check size={14} /> {d}</li>
                ))}
              </ul>
            )}
            {confirmState.ackText && (
              <label className="ack-row">
                <input
                  type="checkbox"
                  checked={confirmState.ack}
                  onChange={(e) => setConfirmState((cs) => (cs ? { ...cs, ack: e.target.checked } : cs))}
                />
                <span>{confirmState.ackText}</span>
              </label>
            )}
          </div>
        )}
      </Modal>
    </div>
  );
}
