import React, { useCallback, useMemo, useState } from 'react';
import {
  Activity,
  Clock,
  Cpu,
  Gamepad2,
  Info,
  Leaf,
  MemoryStick,
  Monitor,
  Play,
  Plus,
  Search,
  Shield,
  Square,
  Thermometer,
  Trash2,
  Trophy,
  X,
  Zap,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { Modal, Panel, PageHead, RecommendButton, Select, Spinner, Tag, Toggle } from '../components/ui';
import { formatDateTime, formatDuration, formatUptime } from '../format';
import type { GameRule, GameSession, Scene } from '../types';

const STRATEGY_DEFS: { key: keyof AppCtx['settings']['game']; title: string; desc: string; icon: React.ReactNode; tag?: string }[] = [
  { key: 'ecoqosBackground', title: '后台 EcoQoS 效率模式', desc: '游戏时把后台进程切换为效率模式，将 CPU / GPU 调度优先让给游戏进程。', icon: <Leaf size={15} />, tag: '推荐' },
  { key: 'memoryTrim', title: '后台内存管控', desc: '把第三方后台进程的内存优先级降到最低并回收其工作集，腾出内存给游戏；不挂起、不结束进程，退出游戏自动恢复内存优先级。', icon: <MemoryStick size={15} />, tag: '推荐' },
  { key: 'boostForeground', title: '提升游戏进程优先级', desc: '清除游戏进程的 EcoQoS 限制，并把进程优先级提升为「高」。', icon: <Zap size={15} />, tag: '推荐' },
  { key: 'highPerfPower', title: '切换高性能电源方案', desc: '进入游戏自动切换到高性能 / 卓越性能方案，退出时恢复原方案。', icon: <Activity size={15} />, tag: '推荐' },
  { key: 'pauseMaintenance', title: '暂停自动维护', desc: '游戏期间暂停垃圾清理、更新扫描、索引与备份等后台任务。', icon: <Shield size={15} />, tag: '推荐' },
  { key: 'muteNotifications', title: '静音系统通知', desc: '临时关闭 Windows Toast 通知，避免弹窗打断与抢占焦点；退出游戏自动恢复。', icon: <Info size={15} /> },
  { key: 'gpuPreference', title: 'GPU 高性能偏好', desc: '为游戏可执行文件写入独立显卡高性能偏好（UserGpuPreferences）。', icon: <Monitor size={15} />, tag: '推荐' },
  { key: 'disableFso', title: '关闭全屏优化', desc: '写入 AppCompatFlags 关闭该游戏的全屏优化，减少合成开销；可随时还原。', icon: <Gamepad2 size={15} />, tag: '谨慎' },
];

/** 规则库条目：列表滚动/实时指标刷新时保持稳定渲染 */
const LibraryItem = React.memo(function LibraryItem({
  g,
  disabled,
  removing,
  onEnter,
  onRemove,
}: {
  g: GameRule;
  disabled: boolean;
  removing: boolean;
  onEnter: (g: GameRule) => void;
  onRemove: (g: GameRule) => void;
}) {
  return (
    <div className={`library-item ${g.custom ? 'is-custom' : ''}`}>
      <div className="library-icon"><Gamepad2 size={16} /></div>
      <div className="library-info">
        <div className="library-name">
          {g.name}
          {g.custom && <Tag tone="violet" outline>自定义</Tag>}
        </div>
        <div className="library-exe">{g.exe}</div>
        <div className="library-sub">{g.genre || '未分类'}{g.publisher ? ` · ${g.publisher}` : ''}</div>
      </div>
      <div className="library-actions">
        <button className="row-act" title={`以「${g.name}」手动进入游戏场景`} onClick={() => onEnter(g)} disabled={disabled}>
          <Play size={14} />
        </button>
        {g.custom && (
          <button className="row-act row-act--danger" title="移除自定义游戏" onClick={() => onRemove(g)} disabled={removing}>
            {removing ? <Spinner size={14} /> : <Trash2 size={14} />}
          </button>
        )}
      </div>
    </div>
  );
});

export default function GameCenter({ ctx }: { ctx: AppCtx }) {
  const { scene, settings, library, sessions, metrics, toast, confirm, refreshHealth, reloadBootstrap } = ctx;
  const [search, setSearch] = useState('');
  const [genre, setGenre] = useState('all');
  const [addOpen, setAddOpen] = useState(false);
  const [form, setForm] = useState({ exe: '', name: '', genre: '', publisher: '' });
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const genres = useMemo(() => {
    const set = new Set<string>();
    library.games.forEach((g) => g.genre && set.add(g.genre));
    return ['all', ...Array.from(set)];
  }, [library.games]);

  const filteredGames = useMemo(() => {
    const q = search.trim().toLowerCase();
    return library.games.filter((g) => {
      if (genre !== 'all' && g.genre !== genre) return false;
      if (!q) return true;
      return g.name.toLowerCase().includes(q) || g.exe.toLowerCase().includes(q) || g.publisher.toLowerCase().includes(q) || g.short.toLowerCase().includes(q);
    });
  }, [library.games, search, genre]);

  const toggleStrategy = async (key: keyof AppCtx['settings']['game'], value: boolean) => {
    setBusyKey(String(key));
    const ok = await ctx.updateSettings({ game: { [key]: value } });
    setBusyKey(null);
    if (ok) ctx.toast('success', '策略已保存', `${scene.gameMode ? '将在下次进入游戏时生效' : '下次进入游戏时生效'}`);
  };

  const toggleAutoDetect = async (v: boolean) => {
    await ctx.updateSettings({ autoGameMode: v });
    ctx.toast('success', v ? '已开启自动识别游戏' : '已关闭自动识别游戏', v ? '前台出现规则库中的游戏时自动进入游戏场景' : '仍可手动开启游戏模式');
  };

  const addCustom = async () => {
    if (!form.exe.trim() || !form.name.trim()) {
      ctx.toast('warn', '请填写游戏名称与进程名', '进程名需以 .exe 结尾，例如 mygame.exe');
      return;
    }
    setAdding(true);
    try {
      await call('game.addCustom', { exe: form.exe.trim(), name: form.name.trim(), genre: form.genre.trim() || '自定义', publisher: form.publisher.trim() });
      await ctx.reloadBootstrap();
      setAddOpen(false);
      setForm({ exe: '', name: '', genre: '', publisher: '' });
      ctx.toast('success', '已加入游戏规则库', `${form.name.trim()} · ${form.exe.trim()}`);
    } catch (e) {
      ctx.toast('error', '添加失败', e instanceof Error ? e.message : String(e));
    } finally {
      setAdding(false);
    }
  };

  const removeCustom = useCallback(async (g: GameRule) => {
    const ok = await confirm({
      title: '移除自定义游戏？',
      eyebrow: 'REMOVE RULE',
      tone: 'danger',
      message: `将从规则库移除「${g.name}」（${g.exe}），之后不再自动识别为游戏。`,
      confirmLabel: '移除',
    });
    if (!ok) return;
    setRemoving(g.exe);
    try {
      await call('game.removeCustom', { exe: g.exe });
      await reloadBootstrap();
      toast('success', '已移除自定义规则', g.name);
    } catch (e) {
      toast('error', '移除失败', e instanceof Error ? e.message : String(e));
    } finally {
      setRemoving(null);
    }
  }, [confirm, reloadBootstrap, toast]);

  const manualEnter = useCallback(async (g: GameRule) => {
    try {
      const res = await call<Scene>('game.enter', { exe: g.exe, name: g.name });
      toast('success', '已进入游戏场景', `${g.name} · 手动模式`);
      // 后端会广播 scene 事件；同时刷新健康分
      void refreshHealth();
      return res;
    } catch (e) {
      toast('error', '进入游戏模式失败', e instanceof Error ? e.message : String(e));
    }
  }, [refreshHealth, toast]);

  const applyRecommended = async () => {
    const ok = await ctx.confirm({
      title: '应用游戏模式推荐设置？',
      tone: 'lime',
      message: '将开启推荐的场景策略与自动识别，适合大多数游戏场景。谨慎项（关闭全屏优化、静音通知）保持默认关闭。',
      details: [
        '开启：后台 EcoQoS、后台内存管控、提升游戏进程优先级、高性能电源方案、暂停自动维护、GPU 高性能偏好',
        '开启：自动识别游戏启动与前台切换',
        '所有写入注册表的策略（GPU 偏好等）均可还原',
      ],
      confirmLabel: '应用推荐设置',
    });
    if (!ok) return;
    const saved = await ctx.updateSettings({
      autoGameMode: true,
      game: {
        ecoqosBackground: true,
        memoryTrim: true,
        boostForeground: true,
        highPerfPower: true,
        pauseMaintenance: true,
        muteNotifications: false,
        gpuPreference: true,
        disableFso: false,
      },
    });
    if (saved) ctx.toast('success', '游戏模式推荐设置已应用', '场景策略与自动识别已更新');
  };

  const elapsedMs = scene.gameMode && scene.startedAt ? Math.max(0, ctx.nowMs - (scene.startedAt > 1e12 ? scene.startedAt : scene.startedAt * 1000)) : 0;
  const lastSession: GameSession | undefined = sessions[0];

  return (
    <div className="page">
      <PageHead
        eyebrow="SCENE ENGINE // 03"
        title="游戏模式"
        desc="自动识别游戏启动、退出、前台切换与电源变化，执行场景策略并记录每场战绩。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} />
            <button className={`btn ${scene.gameMode ? 'btn--danger' : 'btn--primary'}`} onClick={() => void ctx.toggleGameMode()}>
              {scene.gameMode ? <><Square size={14} /> 退出游戏模式</> : <><Play size={14} /> 手动开启游戏模式</>}
            </button>
            <button className="btn btn--ghost" onClick={() => setAddOpen(true)}><Plus size={15} /> 添加自定义游戏</button>
          </>
        }
      />

      <div className="game-hero">
        <div className="game-left-col">
        <Panel
          eyebrow={scene.gameMode ? 'GAME SESSION // ACTIVE' : 'GAME SESSION // STANDBY'}
          title={scene.gameMode ? (scene.game?.name || '游戏模式') : '等待游戏启动'}
          className={`game-live-panel ${scene.gameMode ? 'is-game' : ''}`}
          tone={scene.gameMode ? 'cyan' : undefined}
          right={<Tag tone={scene.gameMode ? (scene.autoDetected ? 'cyan' : 'lime') : 'muted'}>{scene.gameMode ? (scene.autoDetected ? '自动识别' : '手动') : '待机'}</Tag>}
        >
          {scene.gameMode ? (
            <>
              <div className="game-live-top">
                <div className="game-live-orb"><Gamepad2 size={34} /></div>
                <div className="game-live-meta">
                  <div className="game-live-sub">
                    {scene.game?.genre || '游戏'}{scene.game?.publisher ? ` · ${scene.game.publisher}` : ''} · {scene.game?.exe}
                  </div>
                  <div className="game-live-tags">
                    <Tag tone="cyan"><Clock size={11} /> 已运行 {formatUptime(ctx.nowMs - elapsedMs, ctx.nowMs)}</Tag>
                    <Tag tone={scene.powerPlan.switched ? 'lime' : 'muted'}>电源 {scene.powerPlan.name}</Tag>
                    <Tag tone="green"><Leaf size={11} /> EcoQoS {scene.ecoManaged}</Tag>
                    {scene.memoryTrimmed > 0 && <Tag tone="violet"><MemoryStick size={11} /> 内存管控 {scene.memoryTrimmed}</Tag>}
                    {scene.maintenancePaused && <Tag tone="lime">自动维护已暂停</Tag>}
                    {scene.notificationsMuted && <Tag tone="orange">通知已静音</Tag>}
                  </div>
                </div>
              </div>
              <div className="game-live-metrics">
                <div><span><Cpu size={13} /> CPU</span><b>{metrics.cpuUsage.toFixed(1)}<small>%</small></b></div>
                <div><span><Monitor size={13} /> GPU</span><b>{metrics.gpuUsage.toFixed(1)}<small>%</small></b></div>
                <div><span><Thermometer size={13} /> 温度</span><b>{metrics.tempC != null ? Math.round(metrics.tempC) : '--'}<small>°C</small></b></div>
                <div><span><Zap size={13} /> GPU 功耗</span><b>{metrics.gpuPowerW != null ? metrics.gpuPowerW.toFixed(0) : '--'}<small>W</small></b></div>
                <div><span><Activity size={13} /> FPS</span>{metrics.fps != null ? <b>{Math.round(metrics.fps)}<small> FPS</small></b> : <b className="dim">--</b>}</div>
              </div>
              <div className="info-banner info-banner--cyan">
                <Info size={15} />
                <span>会话采样每秒记录 CPU / GPU / 温度 / 功耗；卡顿事件由前台窗口无响应或 PresentMon 帧时间明显超出近期中位数判定。退出游戏后自动结算战绩并恢复桌面策略。</span>
              </div>
            </>
          ) : (
            <>
              <div className="game-idle">
                <div className="game-idle-orb"><Gamepad2 size={34} /></div>
                <div>
                  <div className="game-idle-title">当前没有运行中的游戏场景</div>
                  <div className="game-idle-desc">
                    {settings.autoGameMode
                      ? `正在监听前台窗口：命中规则库 ${library.games.length} 款游戏或游戏目录启发式时自动进入。`
                      : '自动识别已关闭，可在下方开启或手动进入游戏模式。'}
                  </div>
                  <div className="game-idle-tags">
                    <Tag tone="muted">前台 {scene.foreground.name || '未知'}</Tag>
                    <Tag tone="muted">电源 {scene.powerPlan.name}</Tag>
                    {lastSession && <Tag tone="lime"><Trophy size={11} /> 上场 {lastSession.game} · 平均 {lastSession.avgGpu.toFixed(0)}% GPU</Tag>}
                  </div>
                </div>
              </div>
            </>
          )}
          <div className="scene-foot">
            <div className="inline-toggle">
              <span>自动识别游戏启动与前台切换</span>
              <Toggle checked={settings.autoGameMode} onChange={(v) => void toggleAutoDetect(v)} />
            </div>
            <span className="muted-note">离开游戏 20 秒宽限后自动退出 · 手动模式不自动退出</span>
          </div>
        </Panel>

          <Panel
            eyebrow="SESSION LOG // 战绩"
            title="游戏会话记录"
            className="game-session-panel"
            right={<span className="muted-note">{sessions.length > 0 ? `最近 ${Math.min(sessions.length, 12)} 场` : '暂无记录'}</span>}
            noPad
          >
            {sessions.length === 0 ? (
              <div className="session-compact-empty">
                <div className="session-compact-empty-icon"><Trophy size={18} /></div>
                <div>
                  <b>还没有游戏战绩</b>
                  <span>进入游戏模式并保持游戏在前台，退出后会自动记录 CPU / GPU / 温度 / 功耗与卡顿次数。</span>
                </div>
              </div>
            ) : (
              <div className="session-compact-scroll">
                {sessions.slice(0, 12).map((s) => (
                  <div className="session-compact-row" key={s.id}>
                    <div className="session-compact-main">
                      <div className="session-game">{s.game}</div>
                      <div className="session-time">{formatDateTime(s.startedAt)} · {formatDuration(s.durationSec)} · {s.autoDetected ? '自动' : '手动'}</div>
                    </div>
                    <div className="session-compact-stat"><span>CPU 均/峰</span><b>{s.avgCpu.toFixed(0)} / {s.maxCpu.toFixed(0)}%</b></div>
                    <div className="session-compact-stat"><span>GPU 均/峰</span><b>{s.avgGpu.toFixed(0)} / {s.maxGpu.toFixed(0)}%</b></div>
                    <div className="session-compact-stat"><span>温度</span><b>{s.maxTemp > 0 ? `${s.maxTemp.toFixed(0)}°C` : '--'}</b></div>
                    <div className="session-compact-stat"><span>功耗</span><b>{s.powerW > 0 ? `${s.powerW.toFixed(0)}W` : '--'}</b></div>
                    <div className="session-compact-stat"><span>卡顿</span><b className={s.stutters > 0 ? 'stutter-warn' : ''}>{s.stutters} 次</b></div>
                  </div>
                ))}
              </div>
            )}
          </Panel>
        </div>

        <Panel eyebrow="STRATEGY // 场景策略" title="游戏模式策略" right={<span className="muted-note">全部可开关</span>}>
          <div className="strategy-list">
            {STRATEGY_DEFS.map((s) => {
              const on = settings.game[s.key];
              return (
                <div key={String(s.key)} className={`strategy-row ${on ? 'is-on' : ''}`}>
                  <div className="strategy-row-icon">{s.icon}</div>
                  <div className="strategy-row-text">
                    <div className="strategy-row-title">
                      {s.title}
                      {s.tag && <Tag tone={s.tag === '谨慎' ? 'orange' : 'lime'} outline>{s.tag}</Tag>}
                    </div>
                    <div className="strategy-row-desc">{s.desc}</div>
                  </div>
                  <Toggle checked={on} disabled={busyKey === String(s.key)} onChange={(v) => void toggleStrategy(s.key, v)} />
                </div>
              );
            })}
          </div>
          <div className="info-banner">
            <Leaf size={15} />
            <span><b>EcoQoS 与内存管控策略：</b>游戏模式下，游戏进程清除效率模式并提升为高优先级；其余后台进程开启 EcoQoS 效率模式，符合条件的第三方后台进程还会被降低内存优先级并回收工作集（页面换出到待机列表/页面文件，需要时由系统自动换回，不挂起也不结束进程）。退出游戏后恢复原优先级与内存优先级，并按「后台能效」总开关决定是否继续对后台进程启用。</span>
          </div>
        </Panel>
      </div>

      <Panel
        eyebrow="GAME LIBRARY // 规则库"
        title={`游戏识别规则（${library.games.length} 款）`}
        right={
          <div className="proc-toolbar">
            <div className="search-box">
              <Search size={14} />
              <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="搜索游戏名 / 进程 / 发行商" />
              {search && <button className="search-clear" onClick={() => setSearch('')}><X size={13} /></button>}
            </div>
            <Select
              value={genre}
              options={genres.map((g) => ({ value: g, label: g === 'all' ? '全部类型' : g }))}
              onChange={setGenre}
            />
          </div>
        }
        noPad
      >
        <div className="library-meta">
          <span>{library.version > 0 ? `规则版本 v${library.version} · 更新于 ${library.updated || '—'}` : '尚未下载云端规则，请到「设置还原 → 规则库与本地数据」下载'}</span>
          <span>目录启发式：Steam / Epic / WeGame / 网易 / 腾讯 / EA / Ubisoft / Xbox 等及 UE 引擎自动识别</span>
          <span>规则目录：<code>{library.rulesDir}</code></span>
        </div>
        <div className="library-grid">
          {filteredGames.length === 0 && <div className="empty-inline">没有匹配的游戏规则</div>}
          {filteredGames.map((g) => (
            <LibraryItem
              key={g.exe}
              g={g}
              disabled={scene.gameMode}
              removing={removing === g.exe}
              onEnter={manualEnter}
              onRemove={removeCustom}
            />
          ))}
        </div>
        <div className="table-foot">
          <span>显示 {filteredGames.length} / {library.games.length} 条规则</span>
          <span>命中规则或游戏目录中的 exe 时自动进入场景；启动器（Steam、Epic 等）不会误判为游戏</span>
        </div>
      </Panel>

      <Modal
        open={addOpen}
        title="添加自定义游戏"
        eyebrow="CUSTOM GAME RULE"
        onClose={() => setAddOpen(false)}
        footer={
          <>
            <button className="btn btn--primary" onClick={() => void addCustom()} disabled={adding}>{adding ? <Spinner size={14} /> : <Plus size={14} />} 保存到规则库</button>
            <button className="btn btn--ghost" onClick={() => setAddOpen(false)}>取消</button>
          </>
        }
      >
        <div className="form-grid">
          <label className="field">
            <span className="field-label">游戏名称</span>
            <input className="input" value={form.name} maxLength={40} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="例如：我的世界" />
          </label>
          <label className="field">
            <span className="field-label">进程名 / exe 路径 <span className="req">*</span></span>
            <input className="input mono" value={form.exe} onChange={(e) => setForm({ ...form, exe: e.target.value })} placeholder="javaw.exe 或完整路径" />
            <span className="field-hint">仅取文件名并转为小写；以 .exe 结尾</span>
          </label>
          <div className="form-row">
            <label className="field">
              <span className="field-label">类型</span>
              <input className="input" value={form.genre} onChange={(e) => setForm({ ...form, genre: e.target.value })} placeholder="例如：沙盒 / 网游" />
            </label>
            <label className="field">
              <span className="field-label">发行商</span>
              <input className="input" value={form.publisher} onChange={(e) => setForm({ ...form, publisher: e.target.value })} placeholder="可选" />
            </label>
          </div>
          <div className="info-banner">
            <Info size={15} />
            <span>自定义规则保存在 <code>{library.rulesDir}\game.json</code>，不会覆盖云端规则；随时可在此移除。</span>
          </div>
        </div>
      </Modal>
    </div>
  );
}
