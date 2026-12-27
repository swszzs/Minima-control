import React, { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  Ban,
  Check,
  EyeOff,
  Info,
  Lock,
  PackageX,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { EmptyState, Panel, PageHead, RecommendButton, Segmented, Spinner, Tag, Toggle } from '../components/ui';
import type { DebloatApp, DebloatData, PrivacyItem } from '../types';

type SubTab = 'apps' | 'privacy';
type Decision = 'keep' | 'disable' | 'uninstall' | 'enable';
type AppFilter = 'all' | 'recommended' | 'removable' | 'critical';

const RECOMMEND_LABEL: Record<string, { label: string; tone: 'red' | 'orange' | 'lime' | 'muted' }> = {
  uninstall: { label: '推荐卸载', tone: 'red' },
  disable: { label: '推荐禁用', tone: 'orange' },
  keep: { label: '建议保留', tone: 'muted' },
};

export default function Debloat({ ctx }: { ctx: AppCtx }) {
  const [sub, setSub] = useState<SubTab>('apps');
  // apps
  const [apps, setApps] = useState<DebloatApp[]>([]);
  const [summary, setSummary] = useState<DebloatData['summary']>({ installed: 0, removable: 0, recommended: 0, disabled: 0, critical: 0 });
  const [appsLoading, setAppsLoading] = useState(true);
  const [appsError, setAppsError] = useState<string | null>(null);
  const [search, setSearch] = useState('');
  const [filter, setFilter] = useState<AppFilter>('all');
  const [decisions, setDecisions] = useState<Record<string, Decision>>({});
  const [applying, setApplying] = useState(false);
  // privacy
  const [privacy, setPrivacy] = useState<PrivacyItem[]>([]);
  const [privacyLoading, setPrivacyLoading] = useState(true);
  const [privacyBusy, setPrivacyBusy] = useState<string | null>(null);
  const [privacyBatch, setPrivacyBatch] = useState(false);

  const initDecisions = (list: DebloatApp[]) => {
    const map: Record<string, Decision> = {};
    list.forEach((a) => {
      map[a.fullName] = a.backgroundDisabled ? 'disable' : 'keep';
    });
    setDecisions(map);
  };

  const loadApps = async (force = false) => {
    setAppsLoading(true);
    setAppsError(null);
    try {
      const data = await call<DebloatData>('debloat.list', { force });
      setApps(data.apps);
      setSummary(data.summary);
      initDecisions(data.apps);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setAppsError(msg);
      ctx.toast('error', '读取预装应用失败', msg);
    } finally {
      setAppsLoading(false);
    }
  };

  const loadPrivacy = async () => {
    setPrivacyLoading(true);
    try {
      const res = await call<{ items: PrivacyItem[] }>('privacy.list');
      setPrivacy(res.items);
    } catch (e) {
      ctx.toast('error', '读取隐私项失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPrivacyLoading(false);
    }
  };

  useEffect(() => {
    void loadApps(false);
    void loadPrivacy();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const decisionOf = (a: DebloatApp): Decision => decisions[a.fullName] ?? (a.backgroundDisabled ? 'disable' : 'keep');

  const pendingActions = useMemo(() => {
    return apps
      .map((a) => {
        const d = decisionOf(a);
        if (a.critical) return null;
        if (d === 'uninstall') return { app: a, action: 'uninstall' as const };
        if (d === 'disable' && !a.backgroundDisabled) return { app: a, action: 'disable' as const };
        if (d === 'enable' && a.backgroundDisabled) return { app: a, action: 'enable' as const };
        return null;
      })
      .filter((x): x is { app: DebloatApp; action: 'uninstall' | 'disable' | 'enable' } => x !== null);
  }, [apps, decisions]);

  const filteredApps = useMemo(() => {
    const q = search.trim().toLowerCase();
    const rank: Record<string, number> = { uninstall: 0, disable: 1, keep: 2 };
    return apps
      .filter((a) => {
        if (filter === 'recommended' && !(a.recommend === 'uninstall' || a.recommend === 'disable')) return false;
        if (filter === 'removable' && a.critical) return false;
        if (filter === 'critical' && !a.critical) return false;
        if (!q) return true;
        return a.displayName.toLowerCase().includes(q) || a.name.toLowerCase().includes(q) || a.category.toLowerCase().includes(q) || a.desc.toLowerCase().includes(q);
      })
      .sort((a, b) => {
        if (a.critical !== b.critical) return a.critical ? 1 : -1;
        const ra = rank[a.recommend] ?? 2;
        const rb = rank[b.recommend] ?? 2;
        if (ra !== rb) return ra - rb;
        return a.displayName.localeCompare(b.displayName, 'zh-CN');
      });
  }, [apps, search, filter]);

  const setDecision = (fullName: string, d: Decision) => {
    setDecisions((prev) => ({ ...prev, [fullName]: d }));
  };

  const applyRecommendedPlan = () => {
    const next: Record<string, Decision> = {};
    let count = 0;
    apps.forEach((a) => {
      if (a.critical) {
        next[a.fullName] = 'keep';
        return;
      }
      if (a.recommend === 'uninstall') {
        next[a.fullName] = 'uninstall';
        count++;
      } else if (a.recommend === 'disable') {
        next[a.fullName] = 'disable';
        if (!a.backgroundDisabled) count++;
      } else {
        next[a.fullName] = a.backgroundDisabled ? 'disable' : 'keep';
      }
    });
    setDecisions(next);
    ctx.toast('info', '已套用推荐方案', `${count} 个应用待处理，请检查后点击「执行更改」`);
  };

  const applyRecommended = async () => {
    if (sub === 'apps') {
      const ok = await ctx.confirm({
        title: '套用推荐瘦身方案？',
        tone: 'lime',
        message: '将按推荐标记为「推荐卸载 / 推荐禁用」的应用生成待执行清单，不会立即执行；你可以在列表中逐项检查后再点击「执行更改」。',
        details: [
          '系统关键组件保持受保护，不会进入清单',
          '禁用后台权限与 UWP 启动任务可随时恢复',
          '卸载操作无法由本工具还原，之后可从 Microsoft Store 重新安装',
        ],
        confirmLabel: '套用推荐方案',
      });
      if (ok) applyRecommendedPlan();
      return;
    }
    const targets = recommendedPrivacy.filter((p) => !p.active);
    if (targets.length === 0) {
      ctx.toast('info', '推荐隐私保护已全部开启', `${activeRecommended} / ${recommendedPrivacy.length} 项处于开启状态`);
      return;
    }
    const ok = await ctx.confirm({
      title: '一键开启推荐隐私保护？',
      tone: 'lime',
      message: `将开启 ${targets.length} 项推荐隐私保护。每项写入前都会备份原值，关闭开关时可还原。`,
      details: targets.slice(0, 8).map((p) => p.name),
      confirmLabel: '开启推荐保护',
    });
    if (ok) void applyRecommendedPrivacy();
  };

  const execute = async () => {
    if (pendingActions.length === 0) {
      ctx.toast('info', '没有待执行的更改', '请先为应用选择「禁用」或「卸载」');
      return;
    }
    const uninstallCount = pendingActions.filter((p) => p.action === 'uninstall').length;
    const disableCount = pendingActions.filter((p) => p.action === 'disable').length;
    const enableCount = pendingActions.filter((p) => p.action === 'enable').length;
    const ok = await ctx.confirm({
      title: '执行预装应用更改？',
      eyebrow: 'DEBLOAT APPLY',
      tone: 'danger',
      message: `将处理 ${pendingActions.length} 个预装应用。关键系统组件已由黑名单强制保护，后端会再次校验。`,
      details: [
        uninstallCount > 0 ? `卸载 ${uninstallCount} 个应用（之后可从 Microsoft Store 重新安装）` : '',
        disableCount > 0 ? `禁用 ${disableCount} 个应用的后台权限与 UWP 启动任务` : '',
        enableCount > 0 ? `恢复 ${enableCount} 个应用的后台权限` : '',
      ].filter(Boolean),
      confirmLabel: '执行更改',
      ackText: uninstallCount > 0 ? '我了解卸载后的应用需要从 Microsoft Store 手动重新安装' : undefined,
      force: uninstallCount > 0,
    });
    if (!ok) return;
    setApplying(true);
    try {
      const payload = pendingActions.map((p) => ({
        fullName: p.app.fullName,
        name: p.app.name,
        family: p.app.family,
        action: p.action,
      }));
      const res = await call<{ results: { fullName: string; name: string; action: string; ok: boolean; message: string }[] }>('debloat.apply', { actions: payload });
      const okCount = res.results.filter((r) => r.ok).length;
      const fails = res.results.filter((r) => !r.ok);
      ctx.toast(fails.length === 0 ? 'success' : 'warn', '批量处理完成', `成功 ${okCount} 项${fails.length ? `，失败 ${fails.length} 项` : ''}`);
      fails.slice(0, 3).forEach((f) => ctx.toast('error', `处理失败：${f.name}`, f.message));
      void ctx.refreshHealth();
      void ctx.refreshChanges();
      await loadApps(false);
      await loadPrivacy();
    } catch (e) {
      ctx.toast('error', '执行失败', e instanceof Error ? e.message : String(e));
    } finally {
      setApplying(false);
    }
  };

  const togglePrivacy = async (item: PrivacyItem, active: boolean) => {
    if (!item.supported) return;
    setPrivacyBusy(item.id);
    try {
      const updated = await call<PrivacyItem>('privacy.set', { id: item.id, active });
      setPrivacy((prev) => prev.map((p) => (p.id === item.id ? updated : p)));
      ctx.toast('success', active ? '隐私保护已开启' : '隐私保护已关闭', item.name);
      void ctx.refreshHealth();
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '操作失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPrivacyBusy(null);
    }
  };

  const recommendedPrivacy = useMemo(() => privacy.filter((p) => p.recommended && p.supported), [privacy]);
  const activeRecommended = recommendedPrivacy.filter((p) => p.active).length;

  const applyRecommendedPrivacy = async () => {
    const targets = recommendedPrivacy.filter((p) => !p.active);
    if (targets.length === 0) {
      ctx.toast('info', '推荐隐私保护已全部开启', `${activeRecommended} / ${recommendedPrivacy.length} 项处于开启状态`);
      return;
    }
    setPrivacyBatch(true);
    let okCount = 0;
    const fails: string[] = [];
    for (const item of targets) {
      try {
        await call('privacy.set', { id: item.id, active: true });
        okCount++;
      } catch (e) {
        fails.push(`${item.name}：${e instanceof Error ? e.message : String(e)}`);
      }
    }
    try {
      const res = await call<{ items: PrivacyItem[] }>('privacy.list');
      setPrivacy(res.items);
    } catch {
      /* ignore */
    }
    ctx.toast(fails.length === 0 ? 'success' : 'warn', '推荐隐私保护已应用', `成功 ${okCount} 项${fails.length ? `，${fails.length} 项失败` : ''}`);
    fails.slice(0, 3).forEach((f) => ctx.toast('warn', '部分项目需要管理员权限', f));
    void ctx.refreshHealth();
    void ctx.refreshChanges();
    setPrivacyBatch(false);
  };

  return (
    <div className="page">
      <PageHead
        eyebrow="DEBLOAT & PRIVACY // 06"
        title="瘦身与隐私"
        desc="批量卸载或禁用预装应用，关闭遥测、广告 ID、活动历史、位置、相机、麦克风、开始菜单推荐、锁屏广告与传递优化 P2P。关键系统组件受黑名单保护。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={appsLoading || privacyBatch} label={sub === 'apps' ? '一键推荐设置' : '一键推荐设置'} />
            <Segmented<SubTab>
              value={sub}
              onChange={setSub}
              options={[
                { value: 'apps', label: `预装应用 ${summary.installed || ''}`.trim() },
                { value: 'privacy', label: `隐私与遥测 ${privacy.length ? `${activeRecommended}/${recommendedPrivacy.length}` : ''}`.trim() },
              ]}
            />
          </>
        }
      />

      {sub === 'apps' && (
        <>
          <div className="stat-strip stat-strip--5">
            <div className="stat-card stat-card--lime"><div><div className="stat-label">已安装应用</div><div className="stat-value">{summary.installed}<small> 个</small></div></div></div>
            <div className="stat-card stat-card--cyan"><div><div className="stat-label">可处理</div><div className="stat-value">{summary.removable}<small> 个</small></div></div></div>
            <div className="stat-card stat-card--orange"><div><div className="stat-label">推荐处理</div><div className="stat-value">{summary.recommended}<small> 个</small></div></div></div>
            <div className="stat-card stat-card--green"><div><div className="stat-label">已禁用后台</div><div className="stat-value">{summary.disabled}<small> 个</small></div></div></div>
            <div className="stat-card"><div><div className="stat-label">黑名单保护</div><div className="stat-value">{summary.critical}<small> 个</small></div></div></div>
          </div>

          <div className="info-banner">
            <Shield size={15} />
            <span><b>关键组件黑名单：</b>Microsoft Store、Windows 安全中心、输入法、驱动、运行库与系统框架（VCLibs、UI.Xaml、WindowsAppRuntime、ShellExperienceHost、StartMenuExperienceHost 等）即使手动选择也会被后端强制拦截。卸载前会先尝试关闭应用的后台权限与 UWP 启动任务。<b>注意：</b>卸载后无法由本工具还原，需从 Microsoft Store 重新安装；禁用后台可随时恢复。</span>
          </div>

          {appsError && (
            <div className="warn-banner">
              <AlertTriangle size={16} />
              <span>读取失败：{appsError}（PowerShell 获取 Appx 列表可能被杀毒软件拦截，可重试）</span>
              <button className="btn btn--primary btn--sm" onClick={() => void loadApps(true)}>重试</button>
            </div>
          )}

          <Panel
            eyebrow="PREINSTALLED APPS"
            title="预装应用管理"
            right={
              <div className="proc-toolbar">
                <div className="search-box">
                  <Search size={14} />
                  <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="搜索应用名 / 包名 / 分类" />
                  {search && <button className="search-clear" onClick={() => setSearch('')}><X size={13} /></button>}
                </div>
                <button className="btn btn--ghost btn--sm" onClick={() => void loadApps(true)} disabled={appsLoading || applying}>
                  {appsLoading ? <Spinner size={13} /> : <RefreshCw size={14} />} 刷新列表
                </button>
              </div>
            }
            noPad
          >
            <div className="proc-filter-bar">
              <Segmented<AppFilter>
                value={filter}
                onChange={setFilter}
                options={[
                  { value: 'all', label: `全部 ${apps.length}` },
                  { value: 'recommended', label: `推荐处理 ${apps.filter((a) => !a.critical && (a.recommend === 'uninstall' || a.recommend === 'disable')).length}` },
                  { value: 'removable', label: `可卸载 ${summary.removable}` },
                  { value: 'critical', label: `受保护 ${summary.critical}` },
                ]}
              />
              <div className="proc-toolbar">
                <button className="btn btn--primary btn--sm" onClick={() => void execute()} disabled={appsLoading || applying || pendingActions.length === 0}>
                  {applying ? <Spinner size={13} /> : <Check size={14} />} 执行更改{pendingActions.length > 0 ? `（${pendingActions.length}）` : ''}
                </button>
              </div>
            </div>

            {appsLoading && apps.length === 0 ? (
              <div className="loading-block"><Spinner size={18} /> 正在通过 PowerShell 读取 Appx 应用列表（首次约需数秒）…</div>
            ) : filteredApps.length === 0 ? (
              <EmptyState icon={<PackageX size={26} />} title="没有匹配的预装应用" desc="尝试切换筛选条件或清空搜索。" />
            ) : (
              <div className="debloat-list">
                {filteredApps.map((a) => {
                  const d = decisionOf(a);
                  const rec = RECOMMEND_LABEL[a.recommend] || RECOMMEND_LABEL.keep;
                  return (
                    <div key={a.fullName} className={`debloat-row ${a.critical ? 'is-critical' : ''} ${d === 'uninstall' ? 'is-uninstall' : d === 'disable' && !a.backgroundDisabled ? 'is-disable' : ''}`}>
                      <div className="debloat-avatar">
                        {a.icon ? <img src={a.icon} alt="" draggable={false} loading="lazy" /> : a.displayName.slice(0, 1).toUpperCase()}
                      </div>
                      <div className="debloat-info">
                        <div className="debloat-name-row">
                          <span className="debloat-name">{a.displayName}</span>
                          <Tag tone={rec.tone}>{rec.label}</Tag>
                          {a.critical && <Tag tone="red"><Lock size={10} /> 系统关键</Tag>}
                          {a.backgroundDisabled && <Tag tone="muted"><Ban size={10} /> 后台已禁用</Tag>}
                          <span className="debloat-cat">{a.category}</span>
                        </div>
                        <div className="debloat-pkg">{a.name} · v{a.version}</div>
                        <div className="debloat-desc">{a.desc}</div>
                      </div>
                      <div className="debloat-action">
                        {a.critical ? (
                          <span className="locked-cell"><ShieldCheck size={14} /> 受保护</span>
                        ) : (
                          <Segmented<Decision>
                            size="sm"
                            value={d}
                            onChange={(v) => setDecision(a.fullName, v)}
                            options={[
                              { value: 'keep', label: '保留' },
                              { value: 'disable', label: '禁用' },
                              { value: 'uninstall', label: '卸载' },
                              ...(a.backgroundDisabled ? [{ value: 'enable' as Decision, label: '恢复' }] : []),
                            ]}
                          />
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
            <div className="table-foot">
              <span>显示 {filteredApps.length} / {apps.length} 个应用 · 待执行更改 {pendingActions.length} 项</span>
              <span>「禁用」仅关闭后台权限与 UWP 启动任务，应用仍可手动打开；「卸载」移除当前用户安装</span>
            </div>
          </Panel>
        </>
      )}

      {sub === 'privacy' && (
        <>
          <div className="privacy-hero">
            <div className="privacy-score">
              <div className="privacy-kicker">推荐隐私保护进度</div>
              <div className="privacy-score-value">{activeRecommended}<small> / {recommendedPrivacy.length}</small></div>
              <div className="privacy-score-sub">所有写入前均备份原值，关闭时优先还原。可使用右上角「一键推荐设置」快速开启全部推荐项。</div>
            </div>
            <div className="privacy-actions">
              <button className="btn btn--ghost" onClick={() => void loadPrivacy()} disabled={privacyBatch || privacyLoading}>
                {privacyBatch ? <Spinner size={14} /> : <RefreshCw size={15} />} 刷新状态
              </button>
            </div>
          </div>

          <div className="privacy-grid">
            {privacyLoading && privacy.length === 0 && <div className="loading-block loading-block--wide"><Spinner size={18} /> 正在读取隐私策略状态…</div>}
            {privacy.map((p) => (
              <div key={p.id} className={`privacy-card ${p.active ? 'is-on' : ''} ${!p.supported ? 'is-unsupported' : ''}`}>
                <div className="privacy-card-head">
                  <div className={`privacy-icon ${p.active ? 'is-on' : ''}`}>{p.active ? <EyeOff size={18} /> : <Shield size={18} />}</div>
                  <div className="privacy-title-wrap">
                    <div className="privacy-name">
                      {p.name}
                      {p.recommended && <Tag tone="lime">推荐</Tag>}
                      {p.needsAdmin && <Tag tone="muted" outline>需管理员</Tag>}
                    </div>
                    <div className="privacy-desc">{p.desc}</div>
                  </div>
                  <div className="toggle-cell">
                    {privacyBusy === p.id && <Spinner size={14} />}
                    <Toggle
                      checked={p.active}
                      disabled={!p.supported || privacyBusy === p.id}
                      onChange={(v) => void togglePrivacy(p, v)}
                      title={!p.supported ? p.note || '当前系统不支持' : p.active ? '关闭并还原' : '开启保护'}
                    />
                  </div>
                </div>
                <div className="privacy-note">
                  {!p.supported ? <><Info size={13} /> {p.note || '当前 Windows 版本不支持该项'}</> : p.note ? <><Info size={13} /> {p.note}</> : p.active ? <><Check size={13} /> 已开启 · 更改可还原</> : <><Info size={13} /> 当前为系统默认状态</>}
                </div>
              </div>
            ))}
          </div>
          <div className="info-banner">
            <RotateCcw size={15} />
            <span>所有隐私策略均以注册表值形式写入 <code>HKCU</code> / <code>HKLM</code> 并记录在备份库中；关闭开关时优先恢复写入前的原值，没有备份时删除本工具写入的策略值。</span>
          </div>
        </>
      )}
    </div>
  );
}
