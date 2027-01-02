import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  Cpu,
  Gauge,
  HardDrive,
  Leaf,
  Lock,
  MemoryStick,
  Monitor,
  Network,
  RefreshCw,
  Search,
  Skull,
  Thermometer,
  X,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { AreaChart, Sparkline } from '../components/charts';
import { Panel, PageHead, RecommendButton, Segmented, Select, Spinner, Tag, Toggle } from '../components/ui';
import { formatKbps } from '../format';
import type { ProcessInfo } from '../types';

type FilterKey = 'all' | 'active' | 'background' | 'eco' | 'system';
type SortKey = 'cpu' | 'mem' | 'name';

const OVERLAY_METRICS: { id: string; label: string }[] = [
  { id: 'cpu', label: 'CPU' },
  { id: 'gpu', label: 'GPU' },
  { id: 'ram', label: '内存' },
  { id: 'fps', label: 'FPS' },
  { id: 'temp', label: '温度' },
  { id: 'cpupower', label: 'CPU功耗≈' },
  { id: 'gpupower', label: 'GPU功耗' },
  { id: 'net', label: '网络' },
  { id: 'loss', label: '丢包' },
  { id: 'ping', label: '延迟' },
  { id: 'disk', label: '磁盘' },
  { id: 'clock', label: '时间' },
];

const RECOMMENDED_METRICS = ['cpu', 'gpu', 'ram', 'fps', 'temp', 'cpupower', 'gpupower'];

const POSITIONS: { id: string; label: string }[] = [
  { id: 'top-left', label: '左上角' },
  { id: 'top-right', label: '右上角' },
  { id: 'bottom-left', label: '左下角' },
  { id: 'bottom-right', label: '右下角' },
];

const PRIORITIES = [
  { value: 'below', label: '低于标准' },
  { value: 'normal', label: '标准' },
  { value: 'above', label: '高于标准' },
  { value: 'high', label: '高' },
];

const PRIORITY_LABEL = new Map(PRIORITIES.map((x) => [x.value, x.label]));

/** 进程行：仅在自身数据或忙碌状态变化时重渲染，避免每秒指标刷新导致整张表重算 */
const ProcRow = React.memo(function ProcRow({
  p,
  pending,
  onEco,
  onPriority,
  onKill,
}: {
  p: ProcessInfo;
  pending: 'eco' | 'kill' | null;
  onEco: (p: ProcessInfo) => void;
  onPriority: (p: ProcessInfo, priority: string) => void;
  onKill: (p: ProcessInfo) => void;
}) {
  const busy = pending !== null;
  return (
    <tr className={`${p.isForeground ? 'row-fg' : ''} ${p.isGame ? 'row-game' : ''}`}>
      <td>
        <div className="proc-cell">
          <span className={`proc-dot ${p.isGame ? 'is-game' : p.isForeground ? 'is-fg' : p.eco ? 'is-eco' : p.protected ? 'is-sys' : ''}`} />
          <div className="proc-name-wrap">
            <div className="proc-name">{p.name}</div>
            <div className="proc-path" title={p.exe}>{p.exe || '系统进程'}</div>
          </div>
        </div>
      </td>
      <td className="num mono">{p.pid}</td>
      <td className="num">
        <div className="cpu-cell">
          <b>{p.cpu.toFixed(1)}%</b>
          <div className="cpu-bar"><i style={{ width: `${Math.min(100, p.cpu)}%` }} /></div>
        </div>
      </td>
      <td className="num mono">{p.memoryMb >= 1024 ? `${(p.memoryMb / 1024).toFixed(2)} GB` : `${p.memoryMb.toFixed(1)} MB`}</td>
      <td>
        <div className="tag-row">
          {p.isGame && <Tag tone="cyan">游戏</Tag>}
          {p.isForeground && <Tag tone="lime">前台</Tag>}
          {p.eco && <Tag tone="green">EcoQoS</Tag>}
          {p.protected && <Tag tone="muted"><Lock size={10} /> 受保护</Tag>}
          {!p.isGame && !p.isForeground && !p.eco && !p.protected && <span className="muted-note">普通</span>}
        </div>
      </td>
      <td>
        <Select
          value={PRIORITY_LABEL.has(p.priority) ? p.priority : 'normal'}
          options={PRIORITIES}
          disabled={p.protected || busy}
          onChange={(v) => onPriority(p, v)}
          title={p.protected ? '受保护进程不可调整' : '调整进程优先级'}
        />
      </td>
      <td className="act-col">
        <div className="row-actions">
          <button
            className={`row-act ${p.eco ? 'is-on' : ''}`}
            title={p.protected ? '受保护进程不支持效率模式' : p.eco ? '关闭效率模式' : '开启效率模式（EcoQoS）'}
            disabled={p.protected || busy}
            onClick={() => onEco(p)}
          >
            {pending === 'eco' ? <Spinner size={14} /> : <Leaf size={14} />}
          </button>
          <button
            className="row-act row-act--danger"
            title={p.protected ? '受保护进程不可结束' : '结束进程'}
            disabled={p.protected || busy}
            onClick={() => onKill(p)}
          >
            {pending === 'kill' ? <Spinner size={14} /> : <Skull size={14} />}
          </button>
        </div>
      </td>
    </tr>
  );
});

export default function Performance({ ctx }: { ctx: AppCtx }) {
  const { metrics, history, processes, settings, caps, scene, toast, confirm } = ctx;
  const [search, setSearch] = useState('');
  const [filter, setFilter] = useState<FilterKey>('all');
  const [sortKey, setSortKey] = useState<SortKey>('cpu');
  const [pending, setPending] = useState<{ pid: number; action: 'eco' | 'kill' | 'priority' } | null>(null);
  const [overlayBusy, setOverlayBusy] = useState(false);
  const [opacityDraft, setOpacityDraft] = useState<number | null>(null);
  const opacityTimer = useRef<number | null>(null);

  useEffect(() => () => {
    if (opacityTimer.current !== null) window.clearTimeout(opacityTimer.current);
  }, []);

  const commitOpacity = useCallback((v: number) => {
    if (opacityTimer.current !== null) {
      window.clearTimeout(opacityTimer.current);
      opacityTimer.current = null;
    }
    setOpacityDraft(null);
    void ctx.setOverlay({ opacity: v / 100 });
  }, [ctx]);

  const onOpacityInput = (v: number) => {
    setOpacityDraft(v);
    if (opacityTimer.current !== null) window.clearTimeout(opacityTimer.current);
    // 拖动过程中仅更新本地预览，停止拖动 180ms 后再写入后端，避免每个滑块事件都写数据库并重建窗口
    opacityTimer.current = window.setTimeout(() => {
      opacityTimer.current = null;
      setOpacityDraft(null);
      void ctx.setOverlay({ opacity: v / 100 });
    }, 180);
  };

  useEffect(() => {
    call('process.watch', { watching: true }).catch(() => undefined);
    return () => {
      call('process.watch', { watching: false }).catch(() => undefined);
    };
  }, []);

  const series = useMemo(
    () => ({
      cpu: history.map((h) => h.cpuUsage),
      gpu: history.map((h) => h.gpuUsage),
      mem: history.map((h) => h.memPercent),
      net: history.map((h) => h.netDownKbps + h.netUpKbps),
    }),
    [history],
  );

  const counts = useMemo(() => {
    const active = processes.filter((p) => p.cpu >= 1 || p.isForeground || p.isGame).length;
    return {
      total: processes.length,
      active,
      eco: processes.filter((p) => p.eco).length,
      protected: processes.filter((p) => p.protected).length,
      background: processes.filter((p) => !p.isForeground && !p.isGame && !p.protected).length,
    };
  }, [processes]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const arr = processes.filter((p) => {
      if (q && !p.name.toLowerCase().includes(q) && !String(p.pid).includes(q) && !p.exe.toLowerCase().includes(q)) return false;
      switch (filter) {
        case 'active':
          return p.cpu >= 1 || p.isForeground || p.isGame;
        case 'background':
          return !p.isForeground && !p.isGame && !p.protected;
        case 'eco':
          return p.eco;
        case 'system':
          return p.protected;
        default:
          return true;
      }
    });
    arr.sort((a, b) => {
      if (sortKey === 'name') return a.name.localeCompare(b.name);
      if (sortKey === 'mem') return b.memoryMb - a.memoryMb;
      return b.cpu - a.cpu || b.memoryMb - a.memoryMb;
    });
    return arr;
  }, [processes, search, filter, sortKey]);

  const toggleEco = useCallback(async (p: ProcessInfo) => {
    setPending({ pid: p.pid, action: 'eco' });
    try {
      await call('process.setEco', { pid: p.pid, enabled: !p.eco });
      toast('success', p.eco ? '已关闭效率模式' : '已开启效率模式', `${p.name} (PID ${p.pid})`);
    } catch (e) {
      toast('error', '操作失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPending(null);
    }
  }, [toast]);

  const changePriority = useCallback(async (p: ProcessInfo, priority: string) => {
    if (priority === p.priority) return;
    setPending({ pid: p.pid, action: 'priority' });
    try {
      await call('process.setPriority', { pid: p.pid, priority });
      toast('success', '优先级已调整', `${p.name} → ${PRIORITY_LABEL.get(priority) || priority}`);
    } catch (e) {
      toast('error', '调整失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPending(null);
    }
  }, [toast]);

  const killProc = useCallback(async (p: ProcessInfo) => {
    const ok = await confirm({
      title: '结束进程？',
      eyebrow: 'TERMINATE PROCESS',
      tone: 'danger',
      message: `将强制结束 ${p.name} (PID ${p.pid})。该进程未保存的数据可能丢失。`,
      confirmLabel: '结束进程',
      force: true,
    });
    if (!ok) return;
    setPending({ pid: p.pid, action: 'kill' });
    try {
      await call('process.kill', { pid: p.pid });
      toast('success', '进程已结束', `${p.name} (PID ${p.pid})`);
    } catch (e) {
      toast('error', '结束进程失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPending(null);
    }
  }, [confirm, toast]);

  const overlay = settings.overlay;
  const toggleOverlayMetric = async (id: string) => {
    const has = overlay.metrics.includes(id);
    if (has && overlay.metrics.length <= 1) {
      ctx.toast('warn', '至少保留一项指标', '悬浮窗需要显示至少一项监控数据');
      return;
    }
    if (!has && overlay.metrics.length >= 8) {
      ctx.toast('warn', '最多显示 8 项指标', '请先取消一项再添加，保持悬浮窗小巧');
      return;
    }
    const next = has ? overlay.metrics.filter((m) => m !== id) : [...overlay.metrics, id];
    setOverlayBusy(true);
    await ctx.setOverlay({ metrics: next });
    setOverlayBusy(false);
  };

  const applyRecommended = async () => {
    const ok = await ctx.confirm({
      title: '应用性能监控推荐设置？',
      tone: 'lime',
      message: '将开启性能悬浮窗并套用推荐的监控指标组合，同时启用后台 EcoQoS 能效策略。',
      details: [
        '悬浮窗：显示 CPU / GPU / 内存 / FPS / 温度 / CPU 功耗 / GPU 功耗，位置右上角，不透明度 92%',
        '开启后台进程 EcoQoS 效率模式，降低后台程序对游戏与前台应用的抢占',
        '所有设置随时可在本页或「设置与还原」中调整',
      ],
      confirmLabel: '应用推荐设置',
    });
    if (!ok) return;
    await ctx.setOverlay({ enabled: true, metrics: RECOMMENDED_METRICS, position: 'top-right', opacity: 0.92 });
    const saved = await ctx.updateSettings({ backgroundEcoqos: true });
    if (saved) ctx.toast('success', '性能监控推荐设置已应用', '悬浮窗已开启，后台 EcoQoS 已启用');
  };

  const net = formatKbps(metrics.netDownKbps);
  const clockNow = new Date(ctx.nowMs);
  const clockText = `${String(clockNow.getHours()).padStart(2, '0')}:${String(clockNow.getMinutes()).padStart(2, '0')}`;

  return (
    <div className="page">
      <PageHead
        eyebrow="TELEMETRY // 02"
        title="性能监控"
        desc="1 秒采样系统指标；进程列表仅在事件触发或本页可见时增量刷新，只向界面发送变化量。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} label="一键推荐设置" />
            <button className="btn btn--ghost" onClick={() => void call('process.watch', { watching: true }).then(() => ctx.toast('info', '已触发增量核对', '仅发送发生变化的进程')).catch((e) => ctx.toast('error', '刷新失败', String(e)))}>
              <RefreshCw size={15} /> 立即核对进程
            </button>
          </>
        }
      />

      <div className="perf-charts">
        <Panel
          eyebrow="PROCESSOR"
          title="CPU 占用率"
          tone="lime"
          right={<span className="panel-stat"><Cpu size={13} /> {metrics.cpuUsage.toFixed(1)}% · {metrics.cpuFreqGhz.toFixed(2)} GHz</span>}
        >
          <AreaChart data={series.cpu} color="#8b7bff" fixedMax={100} unit="%" />
          <div className="chart-meta">
            <span>温度 <b>{metrics.cpuTemp != null ? `${Math.round(metrics.cpuTemp)}°C` : '--'}</b></span>
            <span>逻辑核心 <b>{caps.cpuThreads}</b></span>
            <span>采样点 <b>{history.length}</b></span>
          </div>
        </Panel>
        <Panel
          eyebrow="GRAPHICS"
          title="GPU 占用率"
          tone="cyan"
          right={<span className="panel-stat"><Monitor size={13} /> {metrics.gpuUsage.toFixed(1)}% · {metrics.gpuTemp != null ? `${Math.round(metrics.gpuTemp)}°C` : '--'}</span>}
        >
          <AreaChart data={series.gpu} color="#ff5fd2" fixedMax={100} unit="%" />
          <div className="chart-meta">
            <span>显卡 <b>{metrics.gpuName.replace('NVIDIA ', '').slice(0, 26)}</b></span>
            <span>GPU 功耗 <b>{metrics.gpuPowerW != null ? `${metrics.gpuPowerW.toFixed(0)} W` : '--'}</b></span>
            <span>CPU 功耗 <b>{metrics.cpuPowerW != null ? `${metrics.cpuPowerW.toFixed(0)} W（估算）` : '--'}</b></span>
            <span>来源 <b>PDH / NVML</b></span>
          </div>
        </Panel>
        <Panel
          eyebrow="MEMORY"
          title="内存占用"
          tone="orange"
          right={<span className="panel-stat"><MemoryStick size={13} /> {metrics.memUsedGb.toFixed(1)} / {metrics.memTotalGb.toFixed(1)} GB</span>}
        >
          <AreaChart data={series.mem} color="#ff9a6b" fixedMax={100} unit="%" />
          <div className="chart-meta">
            <span>占用 <b>{metrics.memPercent.toFixed(1)}%</b></span>
            <span>可用 <b>{(metrics.memTotalGb - metrics.memUsedGb).toFixed(1)} GB</b></span>
            <span>进程缓存 <b>{counts.total} 项</b></span>
          </div>
        </Panel>
        <Panel
          eyebrow="NETWORK"
          title="网络吞吐"
          tone="green"
          right={<span className="panel-stat"><Network size={13} /> ↓ {net.value} {net.unit} · ↑ {formatKbps(metrics.netUpKbps).value} {formatKbps(metrics.netUpKbps).unit}</span>}
        >
          <AreaChart data={series.net} color="#5eead4" maxFloor={200} unit=" KB/s" />
          <div className="chart-meta">
            <span>下载 <b>{metrics.netDownKbps.toFixed(0)} KB/s</b></span>
            <span>上传 <b>{metrics.netUpKbps.toFixed(0)} KB/s</b></span>
            <span>磁盘 <b>读 {metrics.diskReadMbps.toFixed(1)} / 写 {metrics.diskWriteMbps.toFixed(1)} MB/s</b></span>
            <span>丢包 <b>{metrics.netLossPct != null ? `${metrics.netLossPct.toFixed(0)}%` : '--'}</b></span>
            <span>延迟 <b>{metrics.netPingMs != null ? `${metrics.netPingMs.toFixed(0)} ms` : '--'}</b></span>
          </div>
        </Panel>
      </div>

      <div className="perf-strip">
        <div className="perf-stat"><span className="perf-stat-label"><HardDrive size={13} /> 磁盘读取</span><b>{metrics.diskReadMbps.toFixed(1)}<small> MB/s</small></b></div>
        <div className="perf-stat"><span className="perf-stat-label"><HardDrive size={13} /> 磁盘写入</span><b>{metrics.diskWriteMbps.toFixed(1)}<small> MB/s</small></b></div>
        <div className="perf-stat"><span className="perf-stat-label"><Thermometer size={13} /> 最高温度</span><b>{metrics.tempC != null ? Math.round(metrics.tempC) : '--'}<small> °C</small></b></div>
        <div className="perf-stat"><span className="perf-stat-label"><Gauge size={13} /> 帧率 FPS</span>{metrics.fps != null ? <b>{Math.round(metrics.fps)}<small> FPS</small></b> : <b className="dim">--</b>}</div>
        <div className="perf-stat"><span className="perf-stat-label"><Leaf size={13} /> EcoQoS 进程</span><b>{counts.eco}<small> 个</small></b></div>
        <div className="perf-stat"><span className="perf-stat-label"><Activity size={13} /> 进程总数</span><b>{ctx.processSummary.total || counts.total}<small> 个</small></b></div>
      </div>

      <Panel
        eyebrow="OVERLAY HUD // 点击穿透"
        title="性能悬浮窗"
        right={
          <div className="inline-toggle">
            <span>{overlay.enabled ? '已显示在桌面' : '未启用'}</span>
            <Toggle checked={overlay.enabled} onChange={(v) => void ctx.setOverlay({ enabled: v })} />
          </div>
        }
      >
        <div className="overlay-config">
          <div className="overlay-preview-wrap">
            <div className="overlay-preview">
              <div className="op-accent" />
              <div className="op-metrics">
                {overlay.metrics.map((id) => {
                  const m = OVERLAY_METRICS.find((x) => x.id === id);
                  let val = '';
                  let pctVal: number | null = null;
                  if (id === 'cpu') { val = `${metrics.cpuUsage.toFixed(0)}%`; pctVal = metrics.cpuUsage; }
                  else if (id === 'gpu') { val = `${metrics.gpuUsage.toFixed(0)}%`; pctVal = metrics.gpuUsage; }
                  else if (id === 'ram') { val = `${metrics.memPercent.toFixed(0)}%`; pctVal = metrics.memPercent; }
                  else if (id === 'fps') { val = metrics.fps != null ? `${Math.round(metrics.fps)}` : '--'; pctVal = metrics.fps != null ? (metrics.fps / 144) * 100 : null; }
                  else if (id === 'temp') { val = metrics.tempC != null ? `${Math.round(metrics.tempC)}°C` : '--'; pctVal = metrics.tempC != null ? metrics.tempC / 100 * 100 : null; }
                  else if (id === 'power' || id === 'gpupower') { val = metrics.gpuPowerW != null ? `${metrics.gpuPowerW.toFixed(0)}W` : '--'; pctVal = metrics.gpuPowerW != null ? (metrics.gpuPowerW / 175) * 100 : null; }
                  else if (id === 'cpupower') { val = metrics.cpuPowerW != null ? `≈${metrics.cpuPowerW.toFixed(0)}W` : '--'; pctVal = metrics.cpuPowerW != null ? (metrics.cpuPowerW / 100) * 100 : null; }
                  else if (id === 'net') { val = `${formatKbps(metrics.netDownKbps).value}${formatKbps(metrics.netDownKbps).unit}`; }
                  else if (id === 'loss') { val = metrics.netLossPct != null ? `${metrics.netLossPct.toFixed(0)}%` : '--'; pctVal = metrics.netLossPct != null ? metrics.netLossPct : null; }
                  else if (id === 'ping') { val = metrics.netPingMs != null ? `${metrics.netPingMs.toFixed(0)}ms` : '--'; pctVal = metrics.netPingMs != null ? (metrics.netPingMs / 200) * 100 : null; }
                  else if (id === 'disk') { val = `${(metrics.diskReadMbps + metrics.diskWriteMbps).toFixed(0)} MB/s`; }
                  else if (id === 'clock') { val = clockText; }
                  return (
                    <div className="op-cell" key={id}>
                      <span className="op-label">{m?.label}</span>
                      <b>{val}</b>
                      {pctVal != null && <i><em style={{ width: `${Math.max(0, Math.min(100, pctVal))}%` }} /></i>}
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="overlay-preview-note">实时预览 · 实际悬浮窗为无文字标题的紧凑 Win32 分层窗口；带「≈」的 CPU 功耗为按使用率与 TDP 估算值（非实测），FPS 由内置 PresentMon 自动采集当前游戏/前台程序的呈现帧率</div>
          </div>

          <div className="overlay-controls">
            <div className="field">
              <div className="field-label">屏幕位置</div>
              <div className="pos-grid">
                {POSITIONS.map((p) => (
                  <button
                    key={p.id}
                    className={`pos-btn ${overlay.position === p.id ? 'is-active' : ''}`}
                    onClick={() => void ctx.setOverlay({ position: p.id })}
                  >
                    <span className={`pos-dot pos-dot--${p.id}`} />
                    {p.label}
                  </button>
                ))}
              </div>
            </div>
            <div className="field">
              <div className="field-label">显示指标 <span className="field-hint">至少保留 1 项，最多 8 项</span></div>
              <div className="chip-toggle-row">
                {OVERLAY_METRICS.map((m) => {
                  const on = overlay.metrics.includes(m.id);
                  return (
                    <button key={m.id} disabled={overlayBusy} className={`chip-toggle ${on ? 'is-on' : ''}`} onClick={() => void toggleOverlayMetric(m.id)}>
                      {on && <span className="chip-check">✓</span>} {m.label}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="field">
              <div className="field-label">不透明度 <span className="field-value">{opacityDraft ?? Math.round(overlay.opacity * 100)}%</span></div>
              <input
                type="range"
                min={55}
                max={100}
                value={opacityDraft ?? Math.round(overlay.opacity * 100)}
                onChange={(e) => onOpacityInput(Number(e.target.value))}
                onPointerUp={(e) => commitOpacity(Number(e.currentTarget.value))}
                onKeyUp={(e) => commitOpacity(Number(e.currentTarget.value))}
                onBlur={(e) => { if (opacityDraft !== null) commitOpacity(Number(e.currentTarget.value)); }}
                className="slider"
              />
            </div>
            <div className="info-banner">
              <Leaf size={15} />
              <span>悬浮窗置顶显示且启用鼠标穿透（<code>WS_EX_TRANSPARENT</code>），不会拦截点击；独占全屏游戏中是否可见取决于游戏显示模式，建议使用无边框全屏。</span>
            </div>
          </div>
        </div>
      </Panel>

      <Panel
        eyebrow="PROCESS EXPLORER // 增量缓存"
        title="进程能效管理"
        right={
          <div className="proc-toolbar">
            <div className="search-box">
              <Search size={14} />
              <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="搜索进程名 / PID / 路径" />
              {search && <button className="search-clear" onClick={() => setSearch('')}><X size={13} /></button>}
            </div>
            <Segmented<SortKey>
              size="sm"
              value={sortKey}
              onChange={setSortKey}
              options={[
                { value: 'cpu', label: '按 CPU' },
                { value: 'mem', label: '按内存' },
                { value: 'name', label: '按名称' },
              ]}
            />
          </div>
        }
        noPad
      >
        <div className="proc-filter-bar">
          <Segmented<FilterKey>
            value={filter}
            onChange={setFilter}
            options={[
              { value: 'all', label: `全部 ${counts.total}` },
              { value: 'active', label: `活跃 ${counts.active}` },
              { value: 'background', label: `后台 ${counts.background}` },
              { value: 'eco', label: `EcoQoS ${counts.eco}` },
              { value: 'system', label: `受保护 ${counts.protected}` },
            ]}
          />
          <div className="proc-hint">
            <Leaf size={13} /> 效率模式通过 <code>SetProcessInformation(ProcessPowerThrottling)</code> 降低后台进程调度优先级
          </div>
        </div>
        <div className="proc-table-wrap">
          <table className="table proc-table">
            <thead>
              <tr>
                <th>进程</th>
                <th className="num">PID</th>
                <th className="num">CPU</th>
                <th className="num">内存</th>
                <th>状态</th>
                <th>优先级</th>
                <th className="act-col">操作</th>
              </tr>
            </thead>
            <tbody>
              {filtered.length === 0 && (
                <tr>
                  <td colSpan={7}><div className="empty-inline">{processes.length === 0 ? '正在收集进程快照…' : '没有符合条件的进程'}</div></td>
                </tr>
              )}
              {filtered.map((p) => (
                <ProcRow
                  key={p.pid}
                  p={p}
                  pending={pending && pending.pid === p.pid ? (pending.action === 'kill' ? 'kill' : 'eco') : null}
                  onEco={toggleEco}
                  onPriority={changePriority}
                  onKill={killProc}
                />
              ))}
            </tbody>
          </table>
        </div>
        <div className="table-foot">
          <span>显示 {filtered.length} / {processes.length} 个进程</span>
          <span>本页可见时每 2 秒增量核对一次，其余时间每 12 秒低频对账</span>
        </div>
      </Panel>
    </div>
  );
}
