import React, { useEffect, useState } from 'react';
import {
  CheckCircle2,
  Database,
  Eraser,
  HardDrive,
  Info,
  Layers,
  MemoryStick,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Timer,
  Zap,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { RadialGauge } from '../components/charts';
import { EmptyState, Panel, PageHead, ProgressBar, RecommendButton, Select, Spinner, Tag, Toggle } from '../components/ui';
import type { MemoryBoostResult, MemoryInfo } from '../types';

const RECOMMENDED_METHODS = ['trimWorkingSets', 'emptyFileCache', 'purgeLowPriority'];
const MEM_REDUCT_METHODS = ['trimWorkingSets', 'emptyWorkingSets', 'emptyFileCache', 'purgeLowPriority'];

const METHOD_OPTIONS = [
  {
    key: 'trimWorkingSets',
    title: '回收后台进程工作集',
    tag: '安全',
    icon: Eraser,
    desc: '对非前台、非游戏、非受保护且占用 ≥ 25 MB 的进程调用 SetProcessWorkingSetSize(-1, -1)，把不活跃内存页交还系统。',
  },
  {
    key: 'emptyWorkingSets',
    title: '清空全部进程工作集',
    tag: 'Mem Reduct',
    icon: Zap,
    desc: '调用 NtSetSystemInformation(MemoryEmptyWorkingSets)，由内存管理器裁剪所有进程的工作集；效果明显，但前台程序可能短暂重新加载页面。',
  },
  {
    key: 'emptyFileCache',
    title: '清空系统文件缓存',
    tag: '安全',
    icon: Database,
    desc: '调用 SetSystemFileCacheSize(-1, -1, 0) 清空系统文件缓存，对应 Mem Reduct 的 System file cache，可释放较多缓存内存。',
  },
  {
    key: 'purgeLowPriority',
    title: '清空低优先级待机列表',
    tag: '安全',
    icon: Layers,
    desc: '调用 MemoryPurgeLowPriorityStandbyList，仅清理优先级最低的备用缓存，对常用程序启动速度影响较小。',
  },
  {
    key: 'purgeStandby',
    title: '清空待机列表',
    tag: '高级',
    icon: Layers,
    desc: '调用 MemoryPurgeStandbyList 清空全部待机内存列表，释放量最大，但之后打开常用程序可能短暂变慢，建议仅在内存紧张时开启。',
  },
  {
    key: 'flushModified',
    title: '刷新已修改页面列表',
    tag: '高级',
    icon: RefreshCw,
    desc: '调用 MemoryFlushModifiedList，将已修改但尚未写回的页面刷写并释放，可能带来短暂磁盘与 CPU 占用。',
  },
] as const;

type MethodKey = (typeof METHOD_OPTIONS)[number]['key'];

export default function Memory({ ctx }: { ctx: AppCtx }) {
  const { scene, settings } = ctx;
  const [info, setInfo] = useState<MemoryInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [boosting, setBoosting] = useState(false);
  const [result, setResult] = useState<MemoryBoostResult | null>(null);

  // 默认所有清理方式开关关闭；点击「一键推荐设置」后再开启推荐项
  const savedMethods = settings.memoryCleanMethods ?? [];
  const has = (key: MethodKey) => savedMethods.includes(key);

  const setMethod = (key: MethodKey, enabled: boolean) => {
    const next = enabled ? Array.from(new Set([...savedMethods, key])) : savedMethods.filter((k) => k !== key);
    if (next.length === 0) {
      ctx.toast('warn', '至少保留一种清理方式', '可点击「一键推荐」恢复安全组合');
      return;
    }
    void ctx.updateSettings({ memoryCleanMethods: next });
  };

  const load = async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await call<MemoryInfo>('memory.info');
      setInfo(res);
    } catch (e) {
      ctx.toast('error', '读取内存信息失败', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const boost = async () => {
    const selected = METHOD_OPTIONS.filter((m) => has(m.key));
    if (selected.length === 0) {
      ctx.toast('warn', '请至少选择一种清理方式', '可先点击「Mem Reduct 模式」或「一键推荐」');
      return;
    }
    const aggressive = has('emptyWorkingSets') || has('purgeStandby') || has('flushModified');
    const ok = await ctx.confirm({
      title: '执行内存加速？',
      eyebrow: 'MEMORY BOOST',
      tone: aggressive ? 'default' : 'lime',
      message: '将按已勾选的清理项执行 Mem Reduct 风格的内存清理。游戏模式下该功能已暂停。',
      details: [
        ...selected.map((m) => m.title),
        has('emptyWorkingSets') ? '清空全部进程工作集会裁剪所有进程工作集，前台程序可能瞬间卡顿后重新加载' : '',
        has('purgeStandby') || has('flushModified') ? '待机列表 / 已修改页面列表清理后，常用程序短时间内可能需要重新读盘' : '',
        '清理结果与各项执行状态会在完成后显示',
      ].filter(Boolean),
      confirmLabel: '开始加速',
    });
    if (!ok) return;
    setBoosting(true);
    try {
      const res = await call<MemoryBoostResult>('memory.boost', {
        trimWorkingSets: has('trimWorkingSets'),
        emptyWorkingSets: has('emptyWorkingSets'),
        emptyFileCache: has('emptyFileCache'),
        flushModified: has('flushModified'),
        purgeLowPriority: has('purgeLowPriority'),
        purgeStandby: has('purgeStandby'),
      });
      setResult(res);
      const okCount = res.methods.filter((m) => m.ok).length;
      ctx.toast('success', '内存加速完成', `释放约 ${res.freedMb.toFixed(0)} MB，完成 ${okCount} 项清理`);
      await load(true);
      await ctx.reloadBootstrap();
    } catch (e) {
      ctx.toast('error', '内存加速失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBoosting(false);
    }
  };

  const applyRecommended = async () => {
    const ok = await ctx.confirm({
      title: '应用内存加速推荐设置？',
      tone: 'lime',
      message: '将清理项恢复为安全推荐组合，并开启自动清理（阈值 90%、每 30 分钟定时检查）。不会立即执行加速。',
      details: [
        '回收后台进程工作集：开启',
        '清空系统文件缓存：开启',
        '清空低优先级待机列表：开启',
        '清空全部进程工作集、待机列表、已修改页面列表：关闭',
        '自动清理：开启，内存占用 ≥ 90% 或每 30 分钟触发（游戏模式下暂停）',
        '点击右上角「执行内存加速」可立即手动运行',
      ],
      confirmLabel: '应用推荐设置',
    });
    if (!ok) return;
    await ctx.updateSettings({
      memoryCleanMethods: RECOMMENDED_METHODS,
      autoMemoryClean: true,
      memoryCleanThreshold: 90,
      memoryCleanIntervalMin: 30,
    });
    ctx.toast('success', '内存加速推荐设置已应用', '已启用推荐清理项与自动清理（90% / 30 分钟）');
  };

  const applyMemReduct = async () => {
    await ctx.updateSettings({ memoryCleanMethods: MEM_REDUCT_METHODS });
    ctx.toast('success', '已切换为 Mem Reduct 模式', '已勾选后台工作集、全部进程工作集、系统文件缓存与低优先级待机列表');
  };

  const gaugeColor = info ? (info.percent >= 88 ? '#ff5d7a' : info.percent >= 70 ? '#ff9a6b' : '#5eead4') : '#5eead4';
  const availableGb = info ? Math.max(0, info.totalGb - info.usedGb) : 0;
  const autoThreshold = settings.memoryCleanThreshold ?? 90;
  const autoInterval = settings.memoryCleanIntervalMin ?? 30;

  return (
    <div className="page">
      <PageHead
        eyebrow="MEMORY ENGINE // 08"
        title="内存管理"
        desc="查看物理内存、缓存、提交与磁盘空间，按 Mem Reduct 风格选择原生清理项，支持工作集、系统文件缓存、待机列表与已修改页面列表清理，并可配置自动清理。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={boosting || !info} />
            <button className="btn btn--primary" onClick={() => void boost()} disabled={boosting || scene.gameMode || !info}>
              {boosting ? <Spinner size={14} /> : <Sparkles size={15} />} 执行内存加速
            </button>
            <button className="btn btn--ghost" onClick={() => void load()} disabled={loading || boosting}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 刷新
            </button>
          </>
        }
      />

      {scene.gameMode && (
        <div className="warn-banner">
          <ShieldAlert size={16} />
          <span>游戏模式进行中：为避免卡顿，内存加速与自动清理已暂停，退出游戏后即可使用。</span>
          <button className="btn btn--danger btn--sm" onClick={() => void ctx.toggleGameMode()}>退出游戏模式</button>
        </div>
      )}

      {loading && !info ? (
        <div className="loading-block"><Spinner size={18} /> 正在读取内存与磁盘信息…</div>
      ) : info ? (
        <>
          <div className="memory-hero">
            <div className="memory-left-col">
            <Panel eyebrow="PHYSICAL MEMORY" title="物理内存" tone="orange" className="memory-gauge-panel">
              <div className="memory-gauge-wrap">
                <RadialGauge value={info.percent} color={gaugeColor} label="内存占用" sub={`${info.usedGb.toFixed(1)} / ${info.totalGb.toFixed(1)} GB`} size={196} />
                <div className="memory-facts">
                  <div className="memory-fact">
                    <span>已用内存</span>
                    <b>{info.usedGb.toFixed(2)} <small>GB</small></b>
                    <ProgressBar value={info.percent} tone={info.percent >= 88 ? 'red' : info.percent >= 70 ? 'orange' : 'green'} />
                  </div>
                  <div className="memory-fact-row">
                    <div><span>可用内存</span><b className="green">{availableGb.toFixed(2)} GB</b></div>
                    <div><span>缓存 / 待机</span><b className="cyan">{info.cachedGb.toFixed(2)} GB</b></div>
                    <div><span>已提交</span><b>{info.commitUsedGb.toFixed(2)} / {info.commitLimitGb.toFixed(2)} GB</b></div>
                  </div>
                  <div className="memory-note">
                    <Info size={13} /> 内存占用率 {info.percent.toFixed(1)}% · {info.percent >= 80 ? '建议执行内存加速或关闭高占用后台程序' : '内存状态健康，无需频繁加速'}
                  </div>
                </div>
              </div>
            </Panel>

              <Panel eyebrow="AUTO CLEAN" title="自动清理（Mem Reduct 自动模式）" className="memory-auto-panel">
                <div className="memory-auto-grid">
                  <div className="cleanup-auto-card">
                    <div className="cleanup-auto-head">
                      <div className="quick-icon quick-icon--orange"><Timer size={18} /></div>
                      <div>
                        <div className="quick-title">自动内存清理</div>
                        <div className="quick-desc">满足内存阈值或到达定时间隔时，自动执行上方已勾选的清理项</div>
                      </div>
                      <Toggle
                        checked={settings.autoMemoryClean}
                        onChange={(v) => {
                          if (v && savedMethods.length === 0) {
                            ctx.toast('warn', '请先勾选清理方式', '开启自动清理前至少选择一种清理项，或点击右上角「一键推荐设置」');
                            return;
                          }
                          void ctx.updateSettings({ autoMemoryClean: v });
                        }}
                      />
                    </div>
                    <div className="cleanup-auto-row">
                      <span><MemoryStick size={14} /> 内存阈值</span>
                      <Select
                        value={autoThreshold}
                        disabled={!settings.autoMemoryClean}
                        options={[
                          { value: '0', label: '关闭阈值触发' },
                          { value: '80', label: '占用 ≥ 80%' },
                          { value: '85', label: '占用 ≥ 85%' },
                          { value: '90', label: '占用 ≥ 90%' },
                          { value: '95', label: '占用 ≥ 95%' },
                        ]}
                        onChange={(v) => void ctx.updateSettings({ memoryCleanThreshold: Number(v) })}
                      />
                    </div>
                    <div className="cleanup-auto-row">
                      <span><RefreshCw size={14} /> 定时清理</span>
                      <Select
                        value={autoInterval}
                        disabled={!settings.autoMemoryClean}
                        options={[
                          { value: '0', label: '关闭定时清理' },
                          { value: '15', label: '每 15 分钟' },
                          { value: '30', label: '每 30 分钟' },
                          { value: '60', label: '每 60 分钟' },
                          { value: '120', label: '每 120 分钟' },
                          { value: '180', label: '每 180 分钟' },
                        ]}
                        onChange={(v) => void ctx.updateSettings({ memoryCleanIntervalMin: Number(v) })}
                      />
                    </div>
                    <div className="cleanup-auto-note">
                      上次清理：{settings.lastMemoryClean ? new Date(settings.lastMemoryClean * 1000).toLocaleString() : '尚未执行'}
                    </div>
                  </div>
                  <div className="memory-auto-info">
                    <div className="memory-auto-title">自动清理规则</div>
                    <ul>
                      <li>内存占用达到阈值或到达设定间隔时触发，两者满足任意一个即执行；每次执行后有 30 秒冷却，避免反复清理。</li>
                      <li>自动清理严格使用上方已勾选的清理项，调整勾选后立即生效。</li>
                      <li>游戏模式、手动内存加速进行中会自动跳过；建议阈值不低于 85%，避免系统频繁重建缓存。</li>
                    </ul>
                  </div>
                </div>
              </Panel>
            </div>

            <Panel eyebrow="BOOST OPTIONS" title="内存加速选项">
              <div className="boost-preset-row">
                <span>清理预设</span>
                <button className="btn btn--ghost btn--sm" onClick={() => void applyMemReduct()} disabled={boosting}>
                  <Zap size={13} /> Mem Reduct 模式
                </button>
              </div>
              <div className="boost-options">
                {METHOD_OPTIONS.map((m) => {
                  const Icon = m.icon;
                  return (
                    <div className="boost-opt-row" key={m.key}>
                      <div className="boost-opt-icon"><Icon size={17} /></div>
                      <div className="boost-opt-text">
                        <div className="boost-opt-title">
                          {m.title}
                          <Tag tone={m.tag === '安全' ? 'green' : m.tag === '高级' ? 'red' : 'cyan'}>{m.tag}</Tag>
                        </div>
                        <div className="boost-opt-desc">{m.desc}</div>
                      </div>
                      <Toggle checked={has(m.key)} onChange={(v) => setMethod(m.key, v)} disabled={boosting} />
                    </div>
                  );
                })}
              </div>
              <div className="memory-safe-note">
                <CheckCircle2 size={14} /> 游戏模式下自动暂停；所有清理项均不修改系统文件或注册表，勾选状态会同步用于自动清理。
              </div>
            </Panel>
          </div>

          {result && (
            <Panel eyebrow="BOOST RESULT" title="上次加速结果" tone="lime" className="result-panel">
              <div className="result-strip">
                <div><span>释放内存</span><b className="lime">{result.freedMb.toFixed(0)} MB</b></div>
                <div><span>加速前</span><b>{result.beforeUsedGb.toFixed(2)} GB</b></div>
                <div><span>加速后</span><b>{result.afterUsedGb.toFixed(2)} GB</b></div>
                <div><span>回收进程</span><b>{result.trimmed} 个</b></div>
                <div><span>待机列表</span><b>{result.standbyPurged ? '已清空' : '未清空'}</b></div>
              </div>
              {result.methods && result.methods.length > 0 && (
                <div className="result-cats">
                  {result.methods.map((m) => (
                    <div className="result-cat" key={m.key}>
                      {m.ok ? <CheckCircle2 size={14} /> : <ShieldAlert size={14} />}
                      <span>{m.label}</span>
                      <b>{m.ok ? '完成' : '失败'}</b>
                      <em>{m.message}</em>
                    </div>
                  ))}
                </div>
              )}
              <div className="result-note">
                {result.note}
                {result.standbyMessage ? ` · ${result.standbyMessage}` : ''}
              </div>
            </Panel>
          )}

          <div className="memory-bottom">
            <Panel eyebrow="TOP MEMORY CONSUMERS" title="内存占用 Top 进程" noPad>
              {info.topProcesses.length === 0 ? (
                <EmptyState icon={<MemoryStick size={26} />} title="暂无进程数据" />
              ) : (
                <div className="table-wrap">
                  <table className="table">
                    <thead>
                      <tr>
                        <th>进程</th>
                        <th className="num">PID</th>
                        <th className="num">内存</th>
                        <th className="num">CPU</th>
                        <th>状态</th>
                      </tr>
                    </thead>
                    <tbody>
                      {info.topProcesses.map((p) => (
                        <tr key={p.pid}>
                          <td><span className="proc-name">{p.name}</span></td>
                          <td className="num mono">{p.pid}</td>
                          <td className="num"><b>{p.memoryMb >= 1024 ? `${(p.memoryMb / 1024).toFixed(2)} GB` : `${p.memoryMb.toFixed(0)} MB`}</b></td>
                          <td className="num mono">{p.cpu.toFixed(1)}%</td>
                          <td>
                            <div className="tag-row">
                              {p.protected && <Tag tone="muted">受保护</Tag>}
                              {p.status && <Tag tone={p.status === '前台' || p.status === '游戏' ? 'lime' : 'muted'}>{p.status}</Tag>}
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
              <div className="table-foot">
                <span>仅显示内存占用最高的进程</span>
                <button className="link-btn" onClick={() => ctx.navigate('performance')}>前往性能监控管理进程 →</button>
              </div>
            </Panel>

            <Panel eyebrow="DISK SPACE" title="磁盘空间">
              {info.disks.length === 0 ? (
                <EmptyState icon={<HardDrive size={26} />} title="未检测到磁盘" />
              ) : (
                <div className="disk-list">
                  {info.disks.map((d) => {
                    const used = Math.max(0, d.totalGb - d.freeGb);
                    const pct = d.totalGb > 0 ? (used / d.totalGb) * 100 : 0;
                    return (
                      <div className="disk-card" key={d.mount}>
                        <div className="disk-head">
                          <div className="disk-name"><HardDrive size={15} /> <b>{d.mount}</b> <span>{d.name}</span></div>
                          <Tag tone={pct > 90 ? 'red' : pct > 75 ? 'orange' : 'green'}>{pct.toFixed(0)}% 已用</Tag>
                        </div>
                        <ProgressBar value={pct} tone={pct > 90 ? 'red' : pct > 75 ? 'orange' : 'cyan'} height={8} />
                        <div className="disk-foot">
                          <span>已用 {used.toFixed(1)} GB</span>
                          <span>可用 <b>{d.freeGb.toFixed(1)} GB</b> / {d.totalGb.toFixed(1)} GB</span>
                        </div>
                      </div>
                    );
                  })}
                  <button className="btn btn--ghost btn--sm btn--block" onClick={() => ctx.navigate('cleanup')}>
                    <Sparkles size={14} /> 前往系统清理释放磁盘空间
                  </button>
                </div>
              )}
            </Panel>
          </div>
        </>
      ) : (
        <EmptyState icon={<MemoryStick size={26} />} title="无法读取内存信息" desc="点击右上角刷新重试。" />
      )}
    </div>
  );
}
