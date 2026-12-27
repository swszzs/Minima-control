import React, { useEffect, useState } from 'react';
import {
  CheckCircle2,
  Database,
  Eraser,
  HardDrive,
  Info,
  MemoryStick,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Zap,
} from 'lucide-react';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { RadialGauge } from '../components/charts';
import { EmptyState, Panel, PageHead, ProgressBar, RecommendButton, Spinner, Tag, Toggle } from '../components/ui';
import type { MemoryBoostResult, MemoryInfo } from '../types';

export default function Memory({ ctx }: { ctx: AppCtx }) {
  const { scene, caps } = ctx;
  const [info, setInfo] = useState<MemoryInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [trim, setTrim] = useState(true);
  // 清空待机列表会让系统重新从磁盘载入常用程序，默认关闭，作为高级选项按需手动开启
  const [purge, setPurge] = useState(false);
  const [boosting, setBoosting] = useState(false);
  const [result, setResult] = useState<MemoryBoostResult | null>(null);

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
    if (!trim && !purge) {
      ctx.toast('warn', '请至少选择一种加速方式', '回收工作集或清空待机列表');
      return;
    }
    const ok = await ctx.confirm({
      title: '执行内存加速？',
      eyebrow: 'MEMORY BOOST',
      tone: 'lime',
      message: '将回收后台进程的工作集并（可选）清空系统待机内存列表。前台应用、游戏进程与受保护系统进程不会被裁剪。',
      details: [
        trim ? '回收非前台 / 非游戏 / 非受保护进程的工作集（SetProcessWorkingSetSize）' : '',
        purge ? '清空待机列表（NtSetSystemInformation，需要管理员权限）' : '',
        '加速完成后，被裁剪的进程在下次切回前台时可能短暂重新加载',
      ].filter(Boolean),
      confirmLabel: '开始加速',
    });
    if (!ok) return;
    setBoosting(true);
    try {
      const res = await call<MemoryBoostResult>('memory.boost', { trimWorkingSets: trim, purgeStandby: purge });
      setResult(res);
      ctx.toast('success', '内存加速完成', `释放约 ${res.freedMb.toFixed(0)} MB，回收 ${res.trimmed} 个后台进程${res.standbyPurged ? '，已清空待机列表' : ''}`);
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
      message: '将加速选项恢复为推荐组合：仅回收后台进程工作集。不会立即执行加速。',
      details: [
        '回收后台进程工作集：开启',
        '清空待机内存列表：关闭（高级选项，可能让常用程序短暂变慢，按需手动开启）',
        '点击右上角「执行内存加速」即可运行',
      ],
      confirmLabel: '应用推荐设置',
    });
    if (!ok) return;
    setTrim(true);
    setPurge(false);
    ctx.toast('success', '内存加速推荐设置已应用', '已启用工作集回收，待机列表清理保持关闭');
  };

  const gaugeColor = info ? (info.percent >= 88 ? '#ff5d7a' : info.percent >= 70 ? '#ff9a6b' : '#5eead4') : '#5eead4';
  const availableGb = info ? Math.max(0, info.totalGb - info.usedGb) : 0;

  return (
    <div className="page">
      <PageHead
        eyebrow="MEMORY ENGINE // 08"
        title="内存管理"
        desc="查看物理内存、缓存、提交与磁盘空间，一键回收后台进程工作集并清理待机内存列表，让前台游戏与应用获得更多可用内存。"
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
          <span>游戏模式进行中：为避免卡顿，内存加速已暂停，退出游戏后即可使用。</span>
          <button className="btn btn--danger btn--sm" onClick={() => void ctx.toggleGameMode()}>退出游戏模式</button>
        </div>
      )}

      {loading && !info ? (
        <div className="loading-block"><Spinner size={18} /> 正在读取内存与磁盘信息…</div>
      ) : info ? (
        <>
          <div className="memory-hero">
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

            <Panel eyebrow="BOOST OPTIONS" title="内存加速选项">
              <div className="boost-options">
                <div className="boost-opt-row">
                  <div className="boost-opt-icon"><Eraser size={17} /></div>
                  <div className="boost-opt-text">
                    <div className="boost-opt-title">回收后台进程工作集</div>
                    <div className="boost-opt-desc">对非前台、非游戏、非受保护且占用 ≥ 25 MB 的进程调用 <code>SetProcessWorkingSetSize(-1, -1)</code>，把不活跃内存页交还系统。</div>
                  </div>
                  <Toggle checked={trim} onChange={setTrim} disabled={boosting} />
                </div>
                <div className="boost-opt-row">
                  <div className="boost-opt-icon"><Database size={17} /></div>
                  <div className="boost-opt-text">
                    <div className="boost-opt-title">清空待机内存列表</div>
                    <div className="boost-opt-desc">高级选项：调用 <code>NtSetSystemInformation</code> 清空系统文件缓存待机列表，可快速释放大量「缓存」内存，但之后打开常用程序可能短暂变慢，建议仅在内存紧张时手动开启。</div>
                  </div>
                  <Toggle checked={purge} onChange={setPurge} disabled={boosting} />
                </div>
              </div>
              <div className="memory-safe-note">
                <CheckCircle2 size={14} /> 游戏模式与前台应用不会被打断；加速不修改任何系统文件或注册表。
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
