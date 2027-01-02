import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { HardDrive, Info, Lock, RefreshCw, Rocket, Search, Server, ShieldCheck, X } from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { EmptyState, Panel, PageHead, RecommendButton, Segmented, Spinner, Tag, Toggle } from '../components/ui';
import { kindLabel, riskLabel, riskTone } from '../format';
import type { StartupCounts, StartupItem } from '../types';

type TabKey = 'all' | 'startup' | 'service' | 'driver' | 'other';

function isStartupKind(kind: string) {
  return kind === 'run' || kind === 'startupFolder' || kind === 'uwp';
}

// Minima 自身的启动项受保护，不参与一键推荐优化
function isSelfItem(item: StartupItem) {
  const name = item.name.trim().toLowerCase();
  const cmd = item.command.trim().replace(/^"|"$/g, '').toLowerCase();
  return name === 'minima' || name === 'minima.lnk' || cmd.includes('minima.exe') || cmd.includes('\\minima\\') || cmd.includes('minima.lnk');
}

/** 表格行：仅在条目数据或忙碌状态变化时重渲染 */
const StartupRow = React.memo(function StartupRow({
  item,
  pending,
  onToggle,
}: {
  item: StartupItem;
  pending: boolean;
  onToggle: (item: StartupItem, next: boolean) => void;
}) {
  return (
    <tr className={!item.enabled ? 'row-disabled' : ''}>
      <td>
        <div className="startup-name">{item.name}</div>
        <div className="startup-desc">{item.desc}</div>
      </td>
      <td><Tag tone={item.kind === 'driver' ? 'orange' : item.kind === 'service' ? 'cyan' : item.kind === 'uwp' ? 'violet' : 'muted'}>{kindLabel(item.kind)}</Tag></td>
      <td><div className="startup-cmd" title={item.command}>{item.command || '—'}</div></td>
      <td><div className="startup-loc" title={item.location}>{item.location}</div></td>
      <td>
        <div className="tag-row">
          <Tag tone={riskTone(item.risk)}>{riskLabel(item.risk)}</Tag>
          {item.needsAdmin && <Tag tone="muted" outline>管理员</Tag>}
        </div>
      </td>
      <td className="act-col">
        {item.canToggle ? (
          <div className="toggle-cell">
            {pending && <Spinner size={14} />}
            <Toggle checked={item.enabled} disabled={pending} onChange={(v) => onToggle(item, v)} title={item.enabled ? '禁用' : '启用'} />
          </div>
        ) : (
          <span className="locked-cell" title={item.desc || '受保护的系统组件'}><Lock size={14} /> 受保护</span>
        )}
      </td>
    </tr>
  );
});

export default function Startup({ ctx }: { ctx: AppCtx }) {
  const { toast, confirm, refreshHealth, refreshChanges } = ctx;
  const [items, setItems] = useState<StartupItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<TabKey>('all');
  const [search, setSearch] = useState('');
  const [pendingId, setPendingId] = useState<string | null>(null);

  const load = async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await call<{ items: StartupItem[]; counts: StartupCounts }>('startup.list');
      setItems(res.items);
    } catch (e) {
      ctx.toast('error', '读取启动项失败', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const counts = useMemo<StartupCounts>(() => {
    const startupEnabled = items.filter((i) => i.enabled && isStartupKind(i.kind)).length;
    const autoServices = items.filter((i) => i.kind === 'service' && i.enabled && i.location.includes('自动')).length;
    const drivers = items.filter((i) => i.kind === 'driver').length;
    const others = items.filter((i) => ['winlogon', 'printMonitor', 'explorer'].includes(i.kind)).length;
    return { startupEnabled, autoServices, drivers, others, total: items.length };
  }, [items]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items
      .filter((i) => {
        if (tab === 'startup' && !isStartupKind(i.kind)) return false;
        if (tab === 'service' && i.kind !== 'service') return false;
        if (tab === 'driver' && i.kind !== 'driver') return false;
        if (tab === 'other' && !['winlogon', 'printMonitor', 'explorer'].includes(i.kind)) return false;
        if (!q) return true;
        return i.name.toLowerCase().includes(q) || i.command.toLowerCase().includes(q) || i.location.toLowerCase().includes(q) || i.desc.toLowerCase().includes(q);
      })
      .sort((a, b) => Number(b.enabled) - Number(a.enabled) || a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name));
  }, [items, tab, search]);

  const toggleItem = useCallback(async (item: StartupItem, next: boolean) => {
    if (!next && (item.kind === 'service' || item.kind === 'driver' || item.risk === 'caution')) {
      const ok = await confirm({
        title: item.kind === 'driver' ? '禁用该驱动？' : item.kind === 'service' ? '禁用该服务？' : `禁用「${item.name}」？`,
        eyebrow: item.kind === 'driver' ? 'DISABLE DRIVER' : 'DISABLE ENTRY',
        tone: 'danger',
        message: item.kind === 'driver' ? '禁用驱动可能影响对应硬件或安全功能，请确认你了解其用途。' : '禁用后该程序将不再自动启动，可通过同一开关重新启用。更改会写入备份，可在「设置与还原」中恢复。',
        details: [item.name, item.command || item.desc, item.location],
        confirmLabel: '确认禁用',
        force: item.kind === 'service' || item.kind === 'driver',
      });
      if (!ok) return;
    }
    setPendingId(item.id);
    try {
      const updated = await call<StartupItem>('startup.toggle', { id: item.id, enabled: next });
      setItems((prev) => prev.map((i) => (i.id === item.id ? updated : i)));
      toast('success', next ? '已启用' : '已禁用', `${item.name} · ${kindLabel(item.kind)}`);
      void refreshHealth();
      void refreshChanges();
    } catch (e) {
      toast('error', '操作失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPendingId(null);
    }
  }, [confirm, toast, refreshHealth, refreshChanges]);

  const applyRecommended = async () => {
    const targets = items.filter(
      (i) => i.enabled && i.canToggle && i.risk === 'safe' && (i.kind === 'run' || i.kind === 'startupFolder') && !isSelfItem(i),
    );
    if (targets.length === 0) {
      ctx.toast('info', '没有需要处理的安全启动项', '传统启动项中已没有标记为「安全」的启用项');
      return;
    }
    const ok = await ctx.confirm({
      title: '应用启动项推荐设置？',
      tone: 'lime',
      message: `将禁用 ${targets.length} 个标记为「安全」的传统启动项（注册表 Run / 启动文件夹），不会触碰服务、驱动与 UWP 启动任务。`,
      details: [...targets.slice(0, 8).map((i) => i.name), targets.length > 8 ? `…以及另外 ${targets.length - 8} 项` : ''].filter(Boolean),
      confirmLabel: `禁用 ${targets.length} 项`,
    });
    if (!ok) return;
    setPendingId('__recommend__');
    try {
      const res = await call<{ disabled: number; skipped: number; errors: string[] }>('startup.applyRecommended');
      await load(true);
      void ctx.refreshHealth();
      void ctx.refreshChanges();
      ctx.toast(res.disabled > 0 ? 'success' : 'info', '启动项推荐设置已应用', `已禁用 ${res.disabled} 项安全启动项${res.skipped ? `，跳过 ${res.skipped} 项` : ''}`);
      (res.errors || []).slice(0, 3).forEach((m) => ctx.toast('warn', '部分启动项处理失败', m));
    } catch (e) {
      ctx.toast('error', '应用推荐设置失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPendingId(null);
    }
  };

  const tabCounts: Record<TabKey, number> = {
    all: items.length,
    startup: items.filter((i) => isStartupKind(i.kind)).length,
    service: items.filter((i) => i.kind === 'service').length,
    driver: items.filter((i) => i.kind === 'driver').length,
    other: items.filter((i) => ['winlogon', 'printMonitor', 'explorer'].includes(i.kind)).length,
  };

  return (
    <div className="page">
      <PageHead
        eyebrow="STARTUP & SERVICES // 04"
        title="启动项与服务"
        desc="统一管理注册表 Run / RunOnce / Wow6432Node / Policies、启动文件夹、服务与驱动、UWP 启动任务、Winlogon、打印监视器与资源管理器扩展。优先以禁用方式处理并写入备份。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={loading || pendingId !== null} />
            <button className="btn btn--ghost" onClick={() => void load()} disabled={loading}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 重新扫描
            </button>
          </>
        }
      />

      <div className="stat-strip">
        <div className="stat-card stat-card--lime">
          <div className="stat-icon"><Rocket size={18} /></div>
          <div><div className="stat-label">已启用启动项</div><div className="stat-value">{counts.startupEnabled}<small> 项</small></div></div>
        </div>
        <div className="stat-card stat-card--cyan">
          <div className="stat-icon"><Server size={18} /></div>
          <div><div className="stat-label">自动启动服务</div><div className="stat-value">{counts.autoServices}<small> 项</small></div></div>
        </div>
        <div className="stat-card stat-card--orange">
          <div className="stat-icon"><HardDrive size={18} /></div>
          <div><div className="stat-label">系统驱动</div><div className="stat-value">{counts.drivers}<small> 项</small></div></div>
        </div>
        <div className="stat-card stat-card--green">
          <div className="stat-icon"><ShieldCheck size={18} /></div>
          <div><div className="stat-label">其他入口</div><div className="stat-value">{counts.others}<small> 项</small></div></div>
        </div>
      </div>

      <div className="info-banner">
        <Info size={15} />
        <span>安全组件、输入法、驱动框架与核心服务受白名单保护（<Lock size={12} /> 不可关闭）。禁用服务写入 <code>Start=4</code>，资源管理器扩展写入 <code>Shell Extensions\Blocked</code>，所有更改均可在「设置与还原」中一键恢复。</span>
      </div>

      <Panel
        eyebrow="AUTOSTART ENTRIES"
        title="全部入口"
        right={
          <div className="search-box">
            <Search size={14} />
            <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="搜索名称 / 命令 / 路径" />
            {search && <button className="search-clear" onClick={() => setSearch('')}><X size={13} /></button>}
          </div>
        }
        noPad
      >
        <div className="proc-filter-bar">
          <Segmented<TabKey>
            value={tab}
            onChange={setTab}
            options={[
              { value: 'all', label: `全部 ${tabCounts.all}` },
              { value: 'startup', label: `启动项 ${tabCounts.startup}` },
              { value: 'service', label: `服务 ${tabCounts.service}` },
              { value: 'driver', label: `驱动 ${tabCounts.driver}` },
              { value: 'other', label: `其他 ${tabCounts.other}` },
            ]}
          />
          <span className="muted-note">共 {filtered.length} 条 · 已启用 {filtered.filter((i) => i.enabled).length} 条</span>
        </div>

        {loading ? (
          <div className="loading-block"><Spinner size={18} /> 正在扫描注册表、服务、计划任务与启动文件夹…</div>
        ) : filtered.length === 0 ? (
          <EmptyState icon={<Rocket size={26} />} title="没有匹配的启动项" desc="尝试清空搜索或切换分类。" />
        ) : (
          <div className="table-wrap startup-table-wrap">
            <table className="table startup-table">
              <thead>
                <tr>
                  <th>名称 / 说明</th>
                  <th>来源</th>
                  <th>命令 / 路径</th>
                  <th>位置</th>
                  <th>风险</th>
                  <th className="act-col">启用</th>
                </tr>
              </thead>
              <tbody>
                {filtered.map((item) => (
                  <StartupRow key={item.id} item={item} pending={pendingId === item.id} onToggle={toggleItem} />
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div className="table-foot">
          <span>扫描范围：HKCU / HKLM Run、RunOnce、Wow6432Node、Policies\Explorer\Run、用户与公共启动文件夹、服务与驱动、UWP 启动任务、Winlogon、打印监视器、资源管理器扩展</span>
        </div>
      </Panel>
    </div>
  );
}
