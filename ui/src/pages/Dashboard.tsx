import React, { useMemo } from 'react';
import {
  Activity,
  ArrowUpRight,
  Cpu,
  Gamepad2,
  Leaf,
  MemoryStick,
  Monitor,
  Play,
  Power,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Square,
  Thermometer,
  Wrench,
  Zap,
} from '../components/icons';
import type { AppCtx } from '../ctx';
import { RadialGauge, Sparkline } from '../components/charts';
import { Panel, PageHead, ProgressBar, RecommendButton, Tag, Toggle } from '../components/ui';
import { formatAgo, formatBytes, formatKbps, moduleLabel } from '../format';

function scoreTone(score: number) {
  if (score >= 80) return '#5eead4';
  if (score >= 60) return '#8b7bff';
  if (score >= 40) return '#ff9a6b';
  return '#ff5d7a';
}

export default function Dashboard({ ctx }: { ctx: AppCtx }) {
  const { metrics, history, scene, health, logs, processes, settings, caps } = ctx;
  const cpuSeries = useMemo(() => history.map((h) => h.cpuUsage), [history]);
  const gpuSeries = useMemo(() => history.map((h) => h.gpuUsage), [history]);
  const memSeries = useMemo(() => history.map((h) => h.memPercent), [history]);
  const tempSeries = useMemo(() => history.map((h) => h.tempC ?? 0), [history]);
  const topProcs = useMemo(
    () => [...processes].sort((a, b) => b.cpu - a.cpu || b.memoryMb - a.memoryMb).slice(0, 6),
    [processes],
  );
  const net = formatKbps(metrics.netDownKbps);
  const strategy = settings.game;
  const strategyItems: { label: string; on: boolean }[] = [
    { label: '后台 EcoQoS', on: strategy.ecoqosBackground },
    { label: '内存管控', on: strategy.memoryTrim },
    { label: '高性能电源', on: strategy.highPerfPower },
    { label: '暂停维护', on: strategy.pauseMaintenance },
    { label: '静音通知', on: strategy.muteNotifications },
    { label: 'GPU 偏好', on: strategy.gpuPreference },
    { label: '关闭全屏优化', on: strategy.disableFso },
  ];

  return (
    <div className="page">
      <PageHead
        eyebrow="系统总览"
        title="系统总览"
        desc={`${caps.hostname} · ${caps.osName} ${caps.osDisplayVersion || caps.osBuild} · ${caps.cpuName.split(' with ')[0]}`}
        actions={<RecommendButton onClick={ctx.applyRecommended} />}
      />

      <div className="quick-strip">
        <div className={`quick-card ${scene.gameMode ? 'is-live' : ''}`}>
          <div className="quick-icon quick-icon--lime"><Gamepad2 size={18} /></div>
          <div className="quick-text">
            <div className="quick-title">游戏模式</div>
            <div className="quick-desc">{scene.gameMode ? `${scene.game?.short || '游戏'} 场景策略生效中` : '自动识别游戏并切换场景策略，可在下方场景面板开启'}</div>
          </div>
          <Tag tone={scene.gameMode ? 'cyan' : 'muted'}>{scene.gameMode ? '生效中' : '待机'}</Tag>
        </div>
        <div className="quick-card">
          <div className="quick-icon quick-icon--cyan"><Monitor size={18} /></div>
          <div className="quick-text">
            <div className="quick-title">性能悬浮窗</div>
            <div className="quick-desc">置顶显示 · 鼠标穿透 · 不遮挡点击</div>
          </div>
          <Toggle checked={settings.overlay.enabled} onChange={(v) => void ctx.setOverlay({ enabled: v })} />
        </div>
        <div className="quick-card">
          <div className="quick-icon quick-icon--green"><Leaf size={18} /></div>
          <div className="quick-text">
            <div className="quick-title">后台能效 EcoQoS</div>
            <div className="quick-desc">为后台进程开启效率模式，让出前台资源</div>
          </div>
          <Toggle checked={settings.backgroundEcoqos} onChange={(v) => void ctx.updateSettings({ backgroundEcoqos: v })} />
        </div>
        <div className="quick-card">
          <div className="quick-icon quick-icon--orange"><Wrench size={18} /></div>
          <div className="quick-text">
            <div className="quick-title">自动维护</div>
            <div className="quick-desc">每 {settings.maintenanceIntervalMin} 分钟清理安全垃圾（游戏时暂停）</div>
          </div>
          <Toggle checked={settings.autoMaintenance} onChange={(v) => void ctx.updateSettings({ autoMaintenance: v })} />
        </div>
      </div>

      <div className="dash-hero">
        <Panel eyebrow="健康评分" title="系统状态" className="hero-score-panel" tone="lime">
          <div className="hero-score">
            <RadialGauge value={health.score} color={scoreTone(health.score)} sub={health.score >= 80 ? '状态优秀' : health.score >= 60 ? '可进一步优化' : '建议立即优化'} />
            <div className="score-parts">
              <div className="score-part">
                <div className="score-part-head">
                  <span>启动项</span>
                  <strong style={{ color: scoreTone(health.parts.startup.score) }}>{health.parts.startup.score}</strong>
                </div>
                <ProgressBar value={health.parts.startup.score} tone="lime" />
                <div className="score-part-sub">{health.parts.startup.enabled} 个自启动项处于启用状态</div>
              </div>
              <div className="score-part">
                <div className="score-part-head">
                  <span>自动服务</span>
                  <strong style={{ color: scoreTone(health.parts.services.score) }}>{health.parts.services.score}</strong>
                </div>
                <ProgressBar value={health.parts.services.score} tone="cyan" />
                <div className="score-part-sub">{health.parts.services.auto} 个自动启动服务（含系统组件）</div>
              </div>
              <div className="score-part">
                <div className="score-part-head">
                  <span>隐私保护</span>
                  <strong style={{ color: scoreTone(health.parts.privacy.score) }}>{health.parts.privacy.score}</strong>
                </div>
                <ProgressBar value={health.parts.privacy.score} tone="green" />
                <div className="score-part-sub">推荐隐私项已开启 {health.parts.privacy.active} / {health.parts.privacy.total}</div>
              </div>
              <div className="score-part">
                <div className="score-part-head">
                  <span>性能策略</span>
                  <strong style={{ color: scoreTone(health.parts.performance.score) }}>{health.parts.performance.score}</strong>
                </div>
                <ProgressBar value={health.parts.performance.score} tone="orange" />
                <div className="score-part-sub">EcoQoS · 游戏场景 · 电源策略</div>
              </div>
            </div>
          </div>
          <div className="hero-foot">
            <span><ShieldCheck size={14} /> 所有系统调校均写入备份，可在「设置与还原」中恢复</span>
            <button className="link-btn" onClick={() => ctx.navigate('settings')}>查看 {ctx.unrestored} 项可还原更改 <ArrowUpRight size={13} /></button>
          </div>
        </Panel>

        <Panel
          eyebrow="SCENE ENGINE // 场景引擎"
          title={scene.gameMode ? '游戏场景生效中' : '桌面场景'}
          className={`scene-panel ${scene.gameMode ? 'is-game' : ''}`}
          tone={scene.gameMode ? 'cyan' : undefined}
          right={<Tag tone={scene.gameMode ? 'cyan' : 'muted'}>{scene.gameMode ? (scene.autoDetected ? '自动识别' : '手动') : '桌面'}</Tag>}
        >
          <div className="scene-main">
            <div className="scene-orb">
              {scene.gameMode ? <Gamepad2 size={30} /> : <Monitor size={30} />}
            </div>
            <div className="scene-main-text">
              <div className="scene-name">{scene.gameMode ? scene.game?.name || '游戏模式' : '桌面 · 日常模式'}</div>
              <div className="scene-sub">
                {scene.gameMode
                  ? `${scene.game?.genre || '游戏'} · ${scene.game?.publisher || '运行中'} · 电源方案 ${scene.powerPlan.name}`
                  : `前台 ${scene.foreground.name || '未知'} · 电源方案 ${scene.powerPlan.name}`}
              </div>
              <div className="scene-tags">
                {scene.gameMode ? (
                  <>
                    <Tag tone="cyan">EcoQoS {scene.ecoManaged}</Tag>
                    {scene.maintenancePaused && <Tag tone="lime">维护已暂停</Tag>}
                    {scene.notificationsMuted && <Tag tone="orange">通知已静音</Tag>}
                    <Tag tone="muted">{metrics.fps != null ? `${Math.round(metrics.fps)} FPS` : 'FPS --'}</Tag>
                  </>
                ) : (
                  <>
                    <Tag tone="muted">{metrics.processCount} 个进程</Tag>
                    <Tag tone="lime">{metrics.ecoCount} 个 EcoQoS</Tag>
                    <Tag tone="muted">{scene.autoDetect ? '自动识别已开启' : '自动识别已关闭'}</Tag>
                  </>
                )}
              </div>
            </div>
          </div>

          <div className="strategy-grid">
            {strategyItems.map((s) => (
              <div key={s.label} className={`strategy-chip ${s.on ? 'is-on' : ''}`}>
                <span className="strategy-dot" /> {s.label}
              </div>
            ))}
          </div>

          <div className="scene-actions">
            <button className={`btn btn--lg ${scene.gameMode ? 'btn--danger' : 'btn--primary'} btn--block`} onClick={() => void ctx.toggleGameMode()}>
              {scene.gameMode ? <><Square size={16} /> 退出游戏模式</> : <><Zap size={16} /> 一键开启游戏模式</>}
            </button>
          </div>
          <div className="scene-foot">
            <div className="inline-toggle">
              <span>自动识别游戏</span>
              <Toggle checked={settings.autoGameMode} onChange={(v) => void ctx.updateSettings({ autoGameMode: v })} />
            </div>
            <button className="link-btn" onClick={() => ctx.navigate('game')}>场景策略与战绩 <ArrowUpRight size={13} /></button>
          </div>
        </Panel>
      </div>

      <div className="metric-grid">
        <div className="metric-card metric-card--lime" onClick={() => ctx.navigate('performance')}>
          <div className="metric-head">
            <span className="metric-label"><Cpu size={14} /> CPU 占用</span>
            <span className="metric-trend">{metrics.cpuFreqGhz.toFixed(2)} GHz</span>
          </div>
          <div className="metric-value">{metrics.cpuUsage.toFixed(1)}<small>%</small></div>
          <div className="metric-sub">{caps.cpuCores} 核 {caps.cpuThreads} 线程 · 温度 {metrics.cpuTemp != null ? `${Math.round(metrics.cpuTemp)}°C` : '--'}</div>
          <Sparkline data={cpuSeries} color="#8b7bff" />
        </div>
        <div className="metric-card metric-card--cyan" onClick={() => ctx.navigate('performance')}>
          <div className="metric-head">
            <span className="metric-label"><Monitor size={14} /> GPU 占用</span>
            <span className="metric-trend">{metrics.gpuName.replace(/NVIDIA |AMD |Intel /g, '').slice(0, 22)}</span>
          </div>
          <div className="metric-value">{metrics.gpuUsage.toFixed(1)}<small>%</small></div>
          <div className="metric-sub">温度 {metrics.gpuTemp != null ? `${Math.round(metrics.gpuTemp)}°C` : '--'} · 功耗 {metrics.gpuPowerW != null ? `${metrics.gpuPowerW.toFixed(0)} W` : '--'}</div>
          <Sparkline data={gpuSeries} color="#ff5fd2" />
        </div>
        <div className="metric-card metric-card--orange" onClick={() => ctx.navigate('memory')}>
          <div className="metric-head">
            <span className="metric-label"><MemoryStick size={14} /> 内存</span>
            <span className="metric-trend">{metrics.memUsedGb.toFixed(1)} / {metrics.memTotalGb.toFixed(1)} GB</span>
          </div>
          <div className="metric-value">{metrics.memPercent.toFixed(0)}<small>%</small></div>
          <div className="metric-sub">可用约 {(metrics.memTotalGb - metrics.memUsedGb).toFixed(1)} GB · 点击进行内存加速</div>
          <Sparkline data={memSeries} color="#ff9a6b" />
        </div>
        <div className="metric-card metric-card--green" onClick={() => ctx.navigate('performance')}>
          <div className="metric-head">
            <span className="metric-label"><Thermometer size={14} /> 温度 / 功耗</span>
            <span className="metric-trend">{metrics.acOnline ? 'AC 供电' : `电池 ${metrics.batteryPercent != null ? Math.round(metrics.batteryPercent) + '%' : '--'}`}</span>
          </div>
          <div className="metric-value">{metrics.tempC != null ? Math.round(metrics.tempC) : '--'}<small>°C</small></div>
          <div className="metric-sub">GPU {metrics.gpuPowerW != null ? `${metrics.gpuPowerW.toFixed(0)} W` : '--'} · 网络 ↓ {net.value} {net.unit}</div>
          <Sparkline data={tempSeries} color="#5eead4" />
        </div>
      </div>

      <div className="dash-bottom">
        <Panel
          eyebrow="PROCESS WATCH // 增量更新"
          title="实时进程"
          right={
            <button className="link-btn" onClick={() => ctx.navigate('performance')}>
              全部进程 <ArrowUpRight size={13} />
            </button>
          }
          noPad
        >
          <div className="proc-mini-list">
            {topProcs.length === 0 && <div className="empty-inline">正在收集进程快照…</div>}
            {topProcs.map((p) => (
              <div className="proc-mini-row" key={p.pid}>
                <div className="proc-mini-name">
                  <span className={`proc-dot ${p.isGame ? 'is-game' : p.isForeground ? 'is-fg' : p.eco ? 'is-eco' : p.protected ? 'is-sys' : ''}`} />
                  <div>
                    <div className="proc-mini-title">{p.name}</div>
                    <div className="proc-mini-pid">PID {p.pid}{p.isForeground ? ' · 前台' : p.isGame ? ' · 游戏' : p.eco ? ' · EcoQoS' : ''}</div>
                  </div>
                </div>
                <div className="proc-mini-bars">
                  <div className="mini-bar-row">
                    <span>CPU</span>
                    <div className="mini-bar"><i style={{ width: `${Math.min(100, p.cpu)}%` }} /></div>
                    <b>{p.cpu.toFixed(1)}%</b>
                  </div>
                  <div className="mini-bar-row">
                    <span>内存</span>
                    <div className="mini-bar mini-bar--cyan"><i style={{ width: `${Math.min(100, (p.memoryMb / 1024) * 100)}%` }} /></div>
                    <b>{p.memoryMb >= 1024 ? `${(p.memoryMb / 1024).toFixed(1)}G` : `${p.memoryMb.toFixed(0)}M`}</b>
                  </div>
                </div>
              </div>
            ))}
          </div>
        </Panel>

        <Panel
          eyebrow="ACTIVITY FEED // 系统动态"
          title="最近动态"
          right={<span className="muted-note">最近 {Math.min(7, logs.length)} 条</span>}
        >
          <div className="log-feed">
            {logs.length === 0 && <div className="empty-inline">暂无动态</div>}
            {logs.slice(0, 7).map((log) => (
              <div className="log-row" key={log.id}>
                <span className={`log-dot log-dot--${log.level}`} />
                <div className="log-main">
                  <div className="log-msg">{log.message}</div>
                  <div className="log-meta">{moduleLabel(log.module)} · {formatAgo(log.ts)}</div>
                </div>
              </div>
            ))}
          </div>
        </Panel>
      </div>

      <div className="dash-foot-strip">
        <div><Activity size={14} /> 指标每 1 秒采样，进程列表由事件触发增量更新（非每秒全量扫描）</div>
        <div><Power size={14} /> 监控线程与优化线程隔离，清理/卸载不会阻塞仪表盘</div>
        <div><RefreshCw size={14} /> 内存占用 {formatBytes((processes.find((p) => ['minima.exe', 'nexuscontrol.exe'].includes(p.name.toLowerCase()))?.memoryMb || 64) * 1048576)} · 本地 SQLite 规则引擎</div>
      </div>
    </div>
  );
}
