import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Check,
  Clock,
  Cpu,
  Database,
  ExternalLink,
  FileText,
  FolderOpen,
  Gamepad2,
  HardDrive,
  Info,
  Layers,
  MemoryStick,
  Monitor,
  PackageX,
  Power,
  RefreshCw,
  Rocket,
  RotateCcw,
  Settings as SettingsIcon,
  Sparkles,
  Trash2,
  Wifi,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { EmptyState, Panel, PageHead, RecommendButton, Segmented, Select, Spinner, Tag, Toggle } from '../components/ui';
import { LogoMark } from '../components/Logo';
import { formatDateTime, formatDuration } from '../format';
import type { ChangeRecord, Health, Modules, PageId } from '../types';

const MODULE_DEFS: { key: keyof Modules; label: string; desc: string; icon: React.ReactNode }[] = [
  { key: 'monitor', label: '性能监控', desc: '指标采集、进程能效管理与桌面悬浮窗', icon: <Activity size={17} /> },
  { key: 'game', label: '游戏模式', desc: '自动识别游戏、场景策略切换与战绩记录', icon: <Gamepad2 size={17} /> },
  { key: 'startup', label: '启动项与服务', desc: '启动入口、服务、驱动与资源管理器扩展管理', icon: <Rocket size={17} /> },
  { key: 'cleanup', label: '系统清理', desc: '垃圾扫描、清理与自动维护', icon: <Trash2 size={17} /> },
  { key: 'debloat', label: '瘦身与隐私', desc: '预装应用批量处理与隐私遥测保护', icon: <PackageX size={17} /> },
  { key: 'gpu', label: '显卡管理', desc: 'HAGS、GPU 偏好与全屏优化', icon: <Monitor size={17} /> },
  { key: 'memory', label: '内存管理', desc: '内存加速、待机列表清理与磁盘概览', icon: <MemoryStick size={17} /> },
  { key: 'network', label: '网络优化', desc: 'DNS、Nagle 算法与网络节流', icon: <Wifi size={17} /> },
  { key: 'winupdate', label: '更新管理', desc: 'Windows 更新暂停至 9999 年、自动续期与兼容策略', icon: <RefreshCw size={17} /> },
];

const LAUNCH_PAGES: { value: PageId; label: string; module?: keyof Modules }[] = [
  { value: 'dashboard', label: '总览（推荐）' },
  { value: 'performance', label: '性能监控', module: 'monitor' },
  { value: 'game', label: '游戏模式', module: 'game' },
  { value: 'startup', label: '启动项与服务', module: 'startup' },
  { value: 'cleanup', label: '系统清理', module: 'cleanup' },
  { value: 'debloat', label: '瘦身与隐私', module: 'debloat' },
  { value: 'gpu', label: '显卡管理', module: 'gpu' },
  { value: 'memory', label: '内存管理', module: 'memory' },
  { value: 'network', label: '网络优化', module: 'network' },
  { value: 'winupdate', label: '更新管理', module: 'winupdate' },
  { value: 'update', label: '软件更新' },
];

const KIND_LABEL: Record<string, string> = {
  reg: '注册表',
  startup_file: '启动文件',
  run_rename: '启动项改名',
  dns: '网络 DNS',
};

function kindTone(kind: string): 'lime' | 'cyan' | 'orange' | 'violet' | 'muted' {
  switch (kind) {
    case 'reg':
      return 'lime';
    case 'startup_file':
      return 'cyan';
    case 'run_rename':
      return 'orange';
    case 'dns':
      return 'violet';
    default:
      return 'muted';
  }
}

function previewValue(v: unknown): string {
  if (v == null) return '—';
  try {
    const s = typeof v === 'string' ? v : JSON.stringify(v);
    return s.length > 80 ? s.slice(0, 80) + '…' : s;
  } catch {
    return String(v);
  }
}

/** 备份记录行：数据与忙碌状态不变时不随每秒指标刷新重渲染 */
const ChangeRow = React.memo(function ChangeRow({
  c,
  busy,
  locked,
  onRestore,
}: {
  c: ChangeRecord;
  busy: boolean;
  locked: boolean;
  onRestore: (c: ChangeRecord) => void;
}) {
  return (
    <tr className={c.restored ? 'row-disabled' : ''}>
      <td className="mono nowrap">{formatDateTime(c.ts)}</td>
      <td><Tag tone={kindTone(c.kind)}>{KIND_LABEL[c.kind] || c.kind}</Tag></td>
      <td>
        <div className="change-label">{c.label}</div>
        <div className="change-target mono" title={c.target}>{c.target}</div>
      </td>
      <td>
        <div className="change-diff">
          <code title={previewValue(c.before)}>{previewValue(c.before)}</code>
          <span>→</span>
          <code title={previewValue(c.after)}>{previewValue(c.after)}</code>
        </div>
      </td>
      <td>{c.restored ? <Tag tone="muted">已还原</Tag> : <Tag tone="lime">可还原</Tag>}</td>
      <td className="act-col">
        {c.restored ? (
          <span className="muted-note">—</span>
        ) : (
          <button className="btn btn--ghost btn--sm" onClick={() => onRestore(c)} disabled={busy || locked}>
            {busy ? <Spinner size={13} /> : <RotateCcw size={13} />} 还原
          </button>
        )}
      </td>
    </tr>
  );
});

export default function SettingsPage({ ctx }: { ctx: AppCtx }) {
  const { settings, caps, library, toast, confirm, refreshHealth, refreshChanges, reloadBootstrap } = ctx;
  const [changes, setChanges] = useState<ChangeRecord[]>([]);
  const [changesLoading, setChangesLoading] = useState(true);
  const [changeFilter, setChangeFilter] = useState<'all' | 'active'>('all');
  const [busyId, setBusyId] = useState<number | null>(null);
  const [restoringAll, setRestoringAll] = useState(false);
  const [rulesBusy, setRulesBusy] = useState(false);
  const [rulesChecking, setRulesChecking] = useState(false);
  const [rulesFileBusy, setRulesFileBusy] = useState<string | null>(null);
  const [modBusy, setModBusy] = useState<string | null>(null);

  const loadChanges = async (silent = false) => {
    if (!silent) setChangesLoading(true);
    try {
      const res = await call<{ changes: ChangeRecord[]; unrestored: number }>('changes.list', { limit: 200 });
      setChanges(res.changes);
    } catch (e) {
      ctx.toast('error', '读取备份记录失败', e instanceof Error ? e.message : String(e));
    } finally {
      setChangesLoading(false);
    }
  };

  useEffect(() => {
    void loadChanges();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ctx.unrestored]);

  const toggleModule = async (key: keyof Modules, value: boolean) => {
    setModBusy(key);
    const ok = await ctx.updateSettings({ modules: { [key]: value } });
    setModBusy(null);
    if (ok) {
      ctx.toast(value ? 'success' : 'info', value ? '模块已启用' : '模块已停用', value ? `${MODULE_DEFS.find((m) => m.key === key)?.label} 已恢复运行` : '对应页面将从侧栏隐藏，后台自动化同步停止');
      void ctx.refreshHealth();
    }
  };

  const reloadRules = async () => {
    setRulesBusy(true);
    try {
      await call('rules.reload');
      await ctx.reloadBootstrap();
      ctx.toast('success', '规则已重新加载', `游戏规则 ${ctx.library.games.length} 条 · 已重新评估场景`);
    } catch (e) {
      ctx.toast('error', '重载规则失败', e instanceof Error ? e.message : String(e));
    } finally {
      setRulesBusy(false);
    }
  };

  const syncRules = async (file?: string) => {
    if (file) setRulesFileBusy(file);
    else setRulesChecking(true);
    try {
      const res = await call<import('../types').RulesSyncResult>('rules.sync', file ? { file } : {});
      await ctx.reloadBootstrap();
      const updated = res.results.filter((r) => r.status === 'updated');
      if (res.updated) {
        ctx.toast('success', file ? `${file} 已更新` : '云端规则已更新', updated.map((r) => `${r.file} v${r.version}（${r.count} 条）`).join(' · '));
      } else if (res.errors.length > 0) {
        ctx.toast('warn', '部分规则同步失败', res.errors.join('；'));
      } else {
        ctx.toast('info', '规则已是最新', res.results.map((r) => `${r.file} v${r.version}`).join(' · '));
      }
    } catch (e) {
      ctx.toast('error', '同步云端规则失败', e instanceof Error ? e.message : String(e));
    } finally {
      if (file) setRulesFileBusy(null);
      else setRulesChecking(false);
    }
  };

  const openTarget = async (target: string, label: string) => {
    try {
      await call('system.open', { target });
      ctx.toast('info', `已打开${label}`, '');
    } catch (e) {
      ctx.toast('error', '打开失败', e instanceof Error ? e.message : String(e));
    }
  };

  const restoreOne = useCallback(async (c: ChangeRecord) => {
    const ok = await confirm({
      title: '还原此更改？',
      eyebrow: 'RESTORE CHANGE',
      tone: 'danger',
      message: `将把「${c.label}」恢复到修改前的值。`,
      details: [`类型：${KIND_LABEL[c.kind] || c.kind}`, `目标：${c.target}`, `修改前：${previewValue(c.before)}`, `修改后：${previewValue(c.after)}`],
      confirmLabel: '还原',
    });
    if (!ok) return;
    setBusyId(c.id);
    try {
      const res = await call<{ changes: ChangeRecord[]; unrestored: number }>('changes.restore', { id: c.id });
      setChanges(res.changes);
      toast('success', '已还原', c.label);
      void refreshHealth();
      void refreshChanges();
    } catch (e) {
      toast('error', '还原失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBusyId(null);
    }
  }, [confirm, toast, refreshHealth, refreshChanges]);

  const restoreAll = async () => {
    const count = changes.filter((c) => !c.restored).length;
    if (count === 0) return;
    const ok = await ctx.confirm({
      title: '还原全部未恢复的更改？',
      eyebrow: 'RESTORE ALL',
      tone: 'danger',
      message: `将按备份记录逐项恢复 ${count} 项系统更改（注册表、启动项、DNS 等）。部分更改可能需要重启或重新进入游戏后完全生效。`,
      details: ['恢复为修改前的原始值', '失败项会在结果中列出，不会中断其余还原', '还原后健康评分会重新计算'],
      confirmLabel: '全部还原',
      ackText: `我确认还原全部 ${count} 项未恢复的更改`,
      force: true,
    });
    if (!ok) return;
    setRestoringAll(true);
    try {
      const res = await call<{ restored: number; errors: string[]; changes: ChangeRecord[]; unrestored: number }>('changes.restoreAll');
      setChanges(res.changes);
      ctx.toast(res.errors.length === 0 ? 'success' : 'warn', '批量还原完成', `成功 ${res.restored} 项${res.errors.length ? `，失败 ${res.errors.length} 项` : ''}`);
      res.errors.slice(0, 3).forEach((er) => ctx.toast('error', '还原失败', er));
      await ctx.refreshHealth();
      await ctx.refreshChanges();
      await ctx.reloadBootstrap();
    } catch (e) {
      ctx.toast('error', '批量还原失败', e instanceof Error ? e.message : String(e));
    } finally {
      setRestoringAll(false);
    }
  };

  const visibleChanges = useMemo(() => (changeFilter === 'active' ? changes.filter((c) => !c.restored) : changes), [changes, changeFilter]);
  const unrestoredCount = changes.filter((c) => !c.restored).length;

  const capRows: { label: string; value: React.ReactNode; ok: boolean | null }[] = [
    { label: '操作系统', value: `${caps.osName} ${caps.osEdition} · ${caps.osDisplayVersion || ''} Build ${caps.osBuild}.${caps.osUbr}`, ok: true },
    { label: '处理器', value: `${caps.cpuName} · ${caps.cpuCores} 核 ${caps.cpuThreads} 线程`, ok: true },
    { label: '物理内存', value: `${caps.totalRamGb.toFixed(1)} GB`, ok: true },
    { label: '显卡', value: caps.gpuNames.length ? caps.gpuNames.join(' / ') : '未检测到', ok: caps.gpuNames.length > 0 },
    { label: 'EcoQoS 效率模式', value: caps.supportsEcoqos ? '支持 SetProcessInformation(ProcessPowerThrottling)' : '系统版本不支持（需 Win10 1709+）', ok: caps.supportsEcoqos },
    { label: '硬件加速 GPU 计划 (HAGS)', value: caps.supportsHags ? '支持 HwSchMode 注册表开关（需 Win10 2004+）' : '不支持（需 Win10 2004 / Build 19041+）', ok: caps.supportsHags },
    { label: '温度传感器', value: caps.supportsThermal ? '支持 PDH 热区温度读取' : '不可用，温度显示为 --', ok: caps.supportsThermal },
    { label: 'NVIDIA nvidia-smi', value: caps.supportsNvidiaSmi ? '可用，读取 GPU 温度与功耗' : '未检测到，GPU 温度与功耗显示为不可用', ok: caps.supportsNvidiaSmi },
    { label: '设备类型', value: caps.isLaptop ? '笔记本（电池供电时自动降级高功耗策略）' : '台式机', ok: true },
  ];

  return (
    <div className="page">
      <PageHead
        eyebrow="CONTROL & RESTORE // 10"
        title="设置与还原"
        desc="所有功能模块与自动化均可独立开关；每次系统调校都记录备份，可逐项或一键还原。"
        actions={<RecommendButton onClick={ctx.applyRecommended} />}
      />

      <div className="info-banner">
        <Info size={15} />
        <span><b>备份与还原范围：</b>启动项、服务 / 驱动、DNS（IPv4 / IPv6）、网络调优、隐私策略、HAGS、GPU 偏好、全屏优化等系统更改都会写入备份，可在此逐项或一键还原；<b>临时文件清理</b>与<b>预装应用卸载</b>属于永久操作，不写入还原备份。</span>
      </div>

      <Panel
        eyebrow="MODULES // 功能模块开关"
        title="功能模块"
        right={<span className="muted-note">默认全部开启；关闭模块后对应页面隐藏，相关后台自动化同步停止</span>}
      >
        <div className="module-grid">
          {MODULE_DEFS.map((m) => {
            const on = settings.modules[m.key];
            return (
              <div key={m.key} className={`module-card ${on ? 'is-on' : ''}`}>
                <div className="module-icon">{m.icon}</div>
                <div className="module-text">
                  <div className="module-title">{m.label}</div>
                  <div className="module-desc">{m.desc}</div>
                </div>
                <div className="toggle-cell">
                  {modBusy === m.key && <Spinner size={14} />}
                  <Toggle checked={on} disabled={modBusy === m.key} onChange={(v) => void toggleModule(m.key, v)} />
                </div>
              </div>
            );
          })}
        </div>
      </Panel>

      <div className="settings-grid">
        <Panel eyebrow="GENERAL" title="通用与自动化">
          <div className="setting-list">
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">开机自启动</div>
                <div className="setting-desc">默认开启：登录 Windows 后自动以管理员权限启动 Minima 控制台（登录计划任务，最高权限运行且无需 UAC 提示，可随时关闭）</div>
              </div>
              <Toggle checked={settings.autoStart} onChange={(v) => void ctx.updateSettings({ autoStart: v })} />
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">默认启动页</div>
                <div className="setting-desc">每次打开控制台时首先显示的页面</div>
              </div>
              <Select
                value={settings.launchPage}
                options={LAUNCH_PAGES.filter((p) => !p.module || settings.modules[p.module]).map((p) => ({ value: p.value, label: p.label }))}
                onChange={(v) => void ctx.updateSettings({ launchPage: v })}
              />
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">危险操作二次确认</div>
                <div className="setting-desc">默认开启：卸载、禁用服务 / 驱动、还原更改等操作前都会弹窗确认；关闭后仅卸载应用、结束进程、清理文件、还原全部更改等高危操作保留确认</div>
              </div>
              <Toggle checked={settings.confirmDangerous} onChange={(v) => void ctx.updateSettings({ confirmDangerous: v })} />
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">后台能效 EcoQoS</div>
                <div className="setting-desc">默认关闭：开启后桌面场景下为后台进程启用效率模式，把 CPU / GPU 让给前台应用（推荐项，点击「一键推荐设置」可自动开启）</div>
              </div>
              <Toggle checked={settings.backgroundEcoqos} onChange={(v) => void ctx.updateSettings({ backgroundEcoqos: v })} />
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">自动识别游戏</div>
                <div className="setting-desc">前台出现规则库游戏时自动进入游戏模式，离开 20 秒后退出</div>
              </div>
              <Toggle checked={settings.autoGameMode} onChange={(v) => void ctx.updateSettings({ autoGameMode: v })} />
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">自动维护</div>
                <div className="setting-desc">默认关闭：开启后按间隔清理推荐垃圾类别；游戏模式、清理或备份进行时自动暂停（推荐项，点击「一键推荐设置」可自动开启）</div>
              </div>
              <div className="setting-inline">
                <Select
                  value={settings.maintenanceIntervalMin}
                  options={[15, 30, 60, 120, 240].map((m) => ({ value: String(m), label: `每 ${m} 分钟` }))}
                  disabled={!settings.autoMaintenance}
                  onChange={(v) => void ctx.updateSettings({ maintenanceIntervalMin: Number(v) })}
                />
                <Toggle checked={settings.autoMaintenance} onChange={(v) => void ctx.updateSettings({ autoMaintenance: v })} />
              </div>
            </div>
            <div className="setting-row">
              <div className="setting-text">
                <div className="setting-title">桌面性能悬浮窗</div>
                <div className="setting-desc">默认关闭：开启后显示置顶、鼠标穿透的原生 Win32 悬浮窗，可在性能监控页配置位置、指标与透明度（推荐项，点击「一键推荐设置」可自动开启）</div>
              </div>
              <Toggle checked={settings.overlay.enabled} onChange={(v) => void ctx.setOverlay({ enabled: v })} />
            </div>
            <div className="setting-row setting-row--static">
              <div className="setting-text">
                <div className="setting-title">上次自动维护</div>
                <div className="setting-desc">
                  {settings.lastMaintenance ? `${formatDateTime(settings.lastMaintenance)} · ${formatDuration(Math.max(0, Math.floor(Date.now() / 1000) - settings.lastMaintenance))}前` : '尚未执行'}
                  {settings.recommendedAppliedAt ? ` · 推荐配置应用于 ${formatDateTime(settings.recommendedAppliedAt)}` : ''}
                </div>
              </div>
              <Clock size={17} className="dim" />
            </div>
          </div>
        </Panel>

        <Panel eyebrow="CAPABILITIES // 能力矩阵" title="系统与硬件能力">
          <div className="cap-list">
            {capRows.map((r) => (
              <div className="cap-row" key={r.label}>
                <span className="cap-label">{r.label}</span>
                <span className="cap-value">{r.value}</span>
                {r.ok === true && <span className="cap-mark is-ok"><Check size={13} /></span>}
                {r.ok === false && <span className="cap-mark is-no"><AlertTriangle size={13} /></span>}
                {r.ok === null && <span className="cap-mark" />}
              </div>
            ))}
          </div>
          <div className="info-banner">
            <Layers size={15} />
            <span>按系统版本与 CPU 能力自动降级：Win10 1709+ 启用 EcoQoS；Win10 2004 / Build 19041+ 启用 HAGS；Windows 11 专属隐私项（开始菜单推荐、锁屏广告）在 Win10 上自动隐藏；CPU 温度来自 PDH 热区传感器（不可用时显示 --），GPU 温度 / 功耗在无 NVIDIA 显卡时显示不可用。</span>
          </div>
        </Panel>
      </div>

      <Panel
        eyebrow="CHANGES & RESTORE // 备份库"
        title={`更改与还原（${unrestoredCount} 项可还原）`}
        right={
          <div className="proc-toolbar">
            <Segmented<'all' | 'active'>
              size="sm"
              value={changeFilter}
              onChange={setChangeFilter}
              options={[
                { value: 'all', label: `全部 ${changes.length}` },
                { value: 'active', label: `未还原 ${unrestoredCount}` },
              ]}
            />
            <button className="btn btn--danger btn--sm" onClick={() => void restoreAll()} disabled={unrestoredCount === 0 || restoringAll}>
              {restoringAll ? <Spinner size={13} /> : <RotateCcw size={14} />} 全部还原
            </button>
            <button className="btn btn--ghost btn--sm" onClick={() => void loadChanges()} disabled={changesLoading || restoringAll}>
              {changesLoading ? <Spinner size={13} /> : <RefreshCw size={14} />} 刷新
            </button>
          </div>
        }
        noPad
      >
        {changesLoading && changes.length === 0 ? (
          <div className="loading-block"><Spinner size={18} /> 正在读取备份记录…</div>
        ) : visibleChanges.length === 0 ? (
          <EmptyState icon={<Database size={26} />} title={changes.length === 0 ? '还没有系统更改记录' : '没有未还原的更改'} desc="禁用启动项、调整隐私策略、切换 DNS、关闭全屏优化等操作都会在此留下可还原的备份记录。" />
        ) : (
          <div className="table-wrap changes-table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th>时间</th>
                  <th>类型</th>
                  <th>说明 / 目标</th>
                  <th>修改前 → 修改后</th>
                  <th>状态</th>
                  <th className="act-col">操作</th>
                </tr>
              </thead>
              <tbody>
                {visibleChanges.map((c) => (
                  <ChangeRow key={c.id} c={c} busy={busyId === c.id} locked={restoringAll} onRestore={restoreOne} />
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div className="table-foot">
          <span>备份保存在本地 SQLite（%LOCALAPPDATA%\Minima\minima.db），不上传任何数据</span>
          <span>显示 {visibleChanges.length} / {changes.length} 条记录</span>
        </div>
      </Panel>

      <div className="settings-grid">
        <Panel eyebrow="RULES & DATA" title="规则库与本地数据">
          <div className="rules-info">
            <div className="rules-file-list">
              {[
                { key: 'game', fallback: { file: 'game.json', label: '游戏识别规则', exists: false, version: 0, updated: '', count: 0 } },
                { key: 'apps', fallback: { file: 'apps.json', label: '应用目录规则', exists: false, version: 0, updated: '', count: 0 } },
                { key: 'services', fallback: { file: 'services.json', label: '服务白名单规则', exists: false, version: 0, updated: '', count: 0 } },
              ].map(({ key, fallback }) => {
                const f = (library.files as any)?.[key] || fallback;
                const countText = key === 'game'
                  ? `${f.count} 款${f.customCount ? ` · 自定义 ${f.customCount}` : ''}`
                  : key === 'services'
                    ? `${f.count} 项白名单 · ${f.knownCount ?? library.servicesKnown ?? 0} 项说明`
                    : `${f.count} 项`;
                return (
                  <div className="rules-file-row" key={f.file}>
                    <div className="rules-file-icon"><FileText size={17} /></div>
                    <div className="rules-file-main">
                      <div className="rules-file-name">
                        <span>{f.label || fallback.label}</span>
                        <code>{f.file || fallback.file}</code>
                      </div>
                      <div className="rules-file-sub">
                        {f.exists
                          ? `版本 v${f.version} · ${countText} · 更新于 ${f.updated || '—'}`
                          : '未下载 · 点击右侧按钮从云端获取'}
                      </div>
                    </div>
                    <div className="rules-file-side">
                      <Tag tone={f.exists ? 'lime' : 'orange'}>{f.exists ? `v${f.version}` : '未下载'}</Tag>
                      <button
                        className="btn btn--ghost btn--sm"
                        onClick={() => void syncRules(f.file || fallback.file)}
                        disabled={rulesChecking || rulesFileBusy === (f.file || fallback.file)}
                      >
                        {rulesFileBusy === (f.file || fallback.file) ? <Spinner size={12} /> : <RefreshCw size={12} />} {f.exists ? '更新' : '下载'}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="rules-note">
              {library.allDownloaded
                ? '三个规则文件均已下载到本地；启动时与每 6 小时自动检查版本更新，也可手动下载或更新单个文件。'
                : '初始安装不内置规则文件，首次启动会自动从云端下载；若网络不可用，可稍后手动点击「下载 / 更新全部规则」。'}
              {library.lastSyncAt ? ` 上次同步：${formatDateTime(library.lastSyncAt)}` : ' 尚未同步云端规则。'}
            </div>
            <div className="rules-actions">
              <button className="btn btn--primary btn--sm" onClick={() => void syncRules()} disabled={rulesChecking || rulesFileBusy !== null}>{rulesChecking ? <Spinner size={13} /> : <RefreshCw size={14} />} 下载 / 更新全部规则</button>
              <button className="btn btn--ghost btn--sm" onClick={() => void reloadRules()} disabled={rulesBusy}>{rulesBusy ? <Spinner size={13} /> : <RefreshCw size={14} />} 重新加载规则</button>
              <button className="btn btn--ghost btn--sm" onClick={() => void openTarget('rules', '规则目录')}><FolderOpen size={14} /> 打开规则目录</button>
              <button className="btn btn--ghost btn--sm" onClick={() => void openTarget('data', '数据目录')}><Database size={14} /> 打开数据目录</button>
              <button className="btn btn--ghost btn--sm" onClick={() => void openTarget('ms-settings:', 'Windows 设置')}><ExternalLink size={14} /> Windows 设置</button>
            </div>
          </div>
        </Panel>

        <Panel eyebrow="ABOUT" title="关于 Minima 控制台">
          <div className="about-box">
            <div className="about-brand">
              <LogoMark size={44} />
              <div>
                <div className="about-name">Minima <small>v{caps.appVersion}</small></div>
                <div className="about-tag">Windows 11 / 10 系统优化控制台 · 轻量 · 低占用 · 可还原</div>
              </div>
            </div>
            <div className="about-points">
              <div><Check size={14} /> <span><b>架构：</b>Rust 原生后端 + WebView2 轻量前端（内嵌资源，无本地端口）+ SQLite 备份库 + 可编辑 JSON 规则</span></div>
              <div><Check size={14} /> <span><b>低占用：</b>不做每秒全量进程扫描；事件触发增量核对，UI 仅接收变化量；监控线程与优化线程隔离</span></div>
              <div><Check size={14} /> <span><b>可逆：</b>注册表 / 启动项 / DNS（IPv4 & IPv6）/ 网络调优 / 隐私 / GPU 更改写入前备份，支持逐项与一键还原</span></div>
              <div><Check size={14} /> <span><b>隐私：</b>全部配置、备份与日志仅保存在本机；仅访问更新服务（HTTPS）以检查/下载更新与同步游戏识别规则，以及在你点击 DNS 测速时向所选公共 DNS 发送查询，不收集或上传任何个人数据</span></div>
            </div>
            <div className="about-foot">
              <span><SettingsIcon size={13} /> 数据目录：%LOCALAPPDATA%\Minima</span>
              <span><Cpu size={13} /> {caps.hostname} · {caps.osName} {caps.osDisplayVersion || caps.osBuild}</span>
            </div>
          </div>
        </Panel>
      </div>
    </div>
  );
}
