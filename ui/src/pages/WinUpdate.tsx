import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  Calendar,
  CheckCircle2,
  Clock,
  ExternalLink,
  Info,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
} from '../components/icons';
import { call, onEvent } from '../api';
import type { AppCtx } from '../ctx';
import { Panel, PageHead, Spinner, Tag, Toggle } from '../components/ui';
import type { WinUpdateInfo } from '../types';

function shortDate(v: string | null): string {
  if (!v) return '未设置';
  return v.replace('T', ' ').replace('Z', ' UTC');
}

export default function WinUpdate({ ctx }: { ctx: AppCtx }) {
  const [info, setInfo] = useState<WinUpdateInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  const load = async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await call<WinUpdateInfo>('winupdate.info');
      setInfo(res);
    } catch (e) {
      ctx.toast('error', '读取 Windows 更新状态失败', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    const off = onEvent('winupdate', (next: WinUpdateInfo) => setInfo(next));
    return () => off();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const pauseUpdate = async () => {
    if (!info) return;
    const legacyPolicy = info.legacy && !info.isHome;
    const ok = await ctx.confirm({
      title: '暂停 Windows 更新至 9999 年？',
      eyebrow: 'WINDOWS UPDATE // PAUSE',
      message: '将把系统暂停更新到期时间直接设置为 9999-12-31，并启用自动续期。',
      details: [
        `暂停到期时间：${info.targetDate}`,
        '同步写入功能更新 / 质量更新的暂停起止时间，并扩展最大暂停天数',
        legacyPolicy
          ? '当前为 Windows 10 / 旧版 Windows 11：额外写入 NoAutoUpdate 组策略（专业版 / 企业版 / 教育版有效）'
          : info.legacy
            ? '当前为家庭版：不识别组策略，使用暂停日期 + 自动续期'
            : '当前为 Windows 11 新版：采用系统原生暂停更新日期，不修改系统服务',
        '开启后 Minima 会在启动时与每小时自动检查，系统若重置日期会自动写回 9999-12-31',
        '首次写入的原值会记录到「设置与还原」，也可在更新管理页随时恢复更新',
      ],
      ackText: '我了解暂停更新期间不会自动安装 Windows 安全补丁',
      confirmLabel: '暂停更新',
    });
    if (!ok) return;
    setBusy(true);
    try {
      const res = await call<WinUpdateInfo>('winupdate.pause');
      setInfo(res);
      ctx.toast('success', 'Windows 更新已暂停至 9999-12-31', '自动续期已开启：启动时与每小时检查一次');
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '暂停 Windows 更新失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const resumeUpdate = async () => {
    if (!info) return;
    const ok = await ctx.confirm({
      title: '恢复 Windows 更新？',
      eyebrow: 'WINDOWS UPDATE // RESUME',
      message: '将清除 Minima 写入的暂停日期、最大暂停天数与兼容策略，恢复系统默认更新行为。',
      details: [
        '删除暂停更新到期时间与功能 / 质量更新暂停起止时间',
        '删除 FlightSettingsMaxPauseDays 与 NoAutoUpdate 策略（若存在）',
        '恢复后 Windows 会按系统设置重新检查并安装更新',
        '此操作不会还原启用前的旧暂停日期',
      ],
      confirmLabel: '恢复更新',
      tone: 'lime',
    });
    if (!ok) return;
    setBusy(true);
    try {
      const res = await call<WinUpdateInfo>('winupdate.resume');
      setInfo(res);
      ctx.toast('success', '已恢复 Windows 更新', '暂停日期与兼容策略已清除');
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '恢复 Windows 更新失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const openWindowsUpdate = async () => {
    try {
      await call('system.open', { target: 'ms-settings:windowsupdate' });
    } catch (e) {
      ctx.toast('error', '打开 Windows 更新设置失败', e instanceof Error ? e.message : String(e));
    }
  };

  const statusOn = !!info && info.autoRenew && info.farFuture;
  const registry = info?.registry;
  const regRows: { name: string; value: string; ok?: boolean }[] = info
    ? [
        { name: 'PauseUpdatesStartTime', value: registry?.pauseUpdatesStartTime || '未设置' },
        { name: 'PauseUpdatesExpiryTime', value: registry?.pauseUpdatesExpiryTime || '未设置', ok: !!registry?.pauseUpdatesExpiryTime?.startsWith('9999-12-31') },
        { name: 'PauseFeatureUpdatesStartTime', value: registry?.pauseFeatureUpdatesStartTime || '未设置' },
        { name: 'PauseFeatureUpdatesEndTime', value: registry?.pauseFeatureUpdatesEndTime || '未设置', ok: !!registry?.pauseFeatureUpdatesEndTime?.startsWith('9999-12-31') },
        { name: 'PauseQualityUpdatesStartTime', value: registry?.pauseQualityUpdatesStartTime || '未设置' },
        { name: 'PauseQualityUpdatesEndTime', value: registry?.pauseQualityUpdatesEndTime || '未设置', ok: !!registry?.pauseQualityUpdatesEndTime?.startsWith('9999-12-31') },
        {
          name: 'FlightSettingsMaxPauseDays',
          value: registry?.flightSettingsMaxPauseDays == null ? '未设置' : `${registry.flightSettingsMaxPauseDays} 天`,
          ok: registry?.flightSettingsMaxPauseDays === 36500,
        },
        { name: 'NoAutoUpdate（兼容策略）', value: registry?.policyNoAutoUpdate ? '1（已启用）' : '未设置', ok: !!registry?.policyNoAutoUpdate },
      ]
    : [];

  return (
    <div className="page">
      <PageHead
        eyebrow="WINDOWS UPDATE // 10"
        title="更新管理"
        desc="按系统版本智能暂停 Windows 更新：Windows 11 新版使用原生暂停日期并直接延长到 9999 年，Win10 / 旧版自动追加兼容策略，启动时与每小时自动续期。"
        actions={
          <>
            <button className="btn btn--ghost" onClick={() => void openWindowsUpdate()}>
              <ExternalLink size={15} /> 打开 Windows 更新设置
            </button>
            <button className="btn btn--ghost" onClick={() => void load()} disabled={loading || busy}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 刷新
            </button>
          </>
        }
      />

      {loading && !info ? (
        <div className="loading-block"><Spinner size={18} /> 正在读取 Windows 更新注册表与系统版本…</div>
      ) : info ? (
        <>
          {!info.supported && (
            <div className="warn-banner">
              <AlertTriangle size={16} />
              <span>当前系统版本过低，不支持 Windows 更新暂停注册表机制。</span>
            </div>
          )}
          {info.supported && !info.isAdmin && (
            <div className="warn-banner">
              <AlertTriangle size={16} />
              <span>暂停或恢复 Windows 更新需要管理员权限，请以管理员身份运行 Minima。</span>
            </div>
          )}

          {info.supported && (
            <div className={`winupdate-banner ${statusOn ? 'is-on' : info.autoRenew || info.paused || info.policyNoAutoUpdate ? 'is-warn' : ''}`}>
              {statusOn ? <CheckCircle2 size={16} /> : info.paused || info.policyNoAutoUpdate ? <ShieldAlert size={16} /> : <Info size={16} />}
              <div>
                {statusOn ? (
                  <>
                    <b>Windows 更新已暂停至 9999-12-31</b>
                    <span>自动续期已启用：Minima 启动时与每小时检查，系统若重置暂停日期会自动写回。</span>
                  </>
                ) : info.autoRenew ? (
                  <>
                    <b>自动续期已开启，但暂停日期尚未到 9999-12-31</b>
                    <span>下次检查会自动写回，也可点击右上角「刷新」或重新开关一次立即修复。</span>
                  </>
                ) : info.paused ? (
                  <>
                    <b>系统当前已暂停更新至 {shortDate(info.pauseExpiry)}</b>
                    <span>这不是由 Minima 自动续期管理的暂停；可开启下方开关直接延长到 9999 年，或点击「恢复 Windows 更新」清除暂停。</span>
                  </>
                ) : info.policyNoAutoUpdate ? (
                  <>
                    <b>检测到 NoAutoUpdate 兼容策略已启用</b>
                    <span>可开启下方开关补充暂停日期与自动续期，或点击「恢复 Windows 更新」清除策略。</span>
                  </>
                ) : (
                  <>
                    <b>Windows 更新当前未暂停</b>
                    <span>开启下方开关后将暂停更新到 9999-12-31，并自动续期；恢复更新只需关闭开关。</span>
                  </>
                )}
              </div>
            </div>
          )}

          <div className="gpu-main-grid">
            <Panel eyebrow="PAUSE CONTROL" title="暂停 Windows 更新" tone={statusOn ? 'lime' : undefined}>
              <div className="hags-box">
                <div className="hags-left">
                  <div className={`hags-orb ${statusOn ? 'is-on' : ''}`}><Calendar size={26} /></div>
                  <div>
                    <div className="hags-status">
                      {statusOn ? '已暂停至 9999-12-31' : info.autoRenew ? '自动续期待修复' : info.paused ? '系统已暂停' : '未暂停'}
                      {info.autoRenew && <Tag tone="lime">自动续期</Tag>}
                      {info.paused && !info.farFuture && <Tag tone="orange">非 9999 年</Tag>}
                      {!info.isAdmin && <Tag tone="red">需要管理员</Tag>}
                    </div>
                    <div className="hags-desc">
                      {statusOn
                        ? '暂停更新到期时间已设为 9999-12-31；系统重置或缩短日期时，Minima 会自动写回。'
                        : '开启后将暂停更新到期时间设为 9999-12-31，并启用启动时与每小时自动续期。'}
                    </div>
                    <div className="hags-reg">
                      <code>{info.uxKey}</code> → <code>PauseUpdatesExpiryTime</code> = {info.pauseExpiry || '未设置'}
                    </div>
                  </div>
                </div>
                <div className="hags-right">
                  <div className="toggle-cell">
                    {busy && <Spinner size={16} />}
                    <Toggle
                      checked={info.autoRenew}
                      disabled={!info.supported || !info.isAdmin || busy}
                      onChange={(v) => void (v ? pauseUpdate() : resumeUpdate())}
                      title={info.autoRenew ? '关闭将恢复 Windows 更新' : '开启暂停并自动续期到 9999 年'}
                    />
                  </div>
                  <div className="hags-reboot">
                    <Clock size={13} /> {info.autoRenew ? '启动时 + 每小时自动续期' : '开启后自动续期到 9999 年'}
                  </div>
                </div>
              </div>
              {(info.autoRenew || info.paused || info.policyNoAutoUpdate) && (
                <div className="winupdate-actions">
                  <button className="btn btn--ghost btn--sm" onClick={() => void resumeUpdate()} disabled={busy || !info.isAdmin}>
                    <RotateCcw size={14} /> 恢复 Windows 更新
                  </button>
                  <span>恢复后清除暂停日期与兼容策略，系统将重新检查更新</span>
                </div>
              )}
            </Panel>

            <Panel eyebrow="STRATEGY" title="当前系统与策略">
              <div className="winupdate-meta">
                <div className="winupdate-row">
                  <span>系统版本</span>
                  <b>{info.osName} {info.osDisplayVersion || ''} · Build {info.osBuild}</b>
                </div>
                <div className="winupdate-row">
                  <span>版本类型</span>
                  <b>{info.osEdition}{info.isHome ? '（家庭版）' : ''}</b>
                </div>
                <div className="winupdate-row">
                  <span>采用策略</span>
                  <b>{info.strategyLabel}</b>
                </div>
                <div className="winupdate-row">
                  <span>NoAutoUpdate 组策略</span>
                  <b>
                    {!info.policyApplicable
                      ? '家庭版不支持，使用暂停日期 + 自动续期'
                      : info.policyNoAutoUpdate
                        ? '已写入（1）'
                        : info.legacy
                          ? '开启暂停时写入'
                          : '新版系统不需要，仅用暂停日期'}
                  </b>
                </div>
                <div className="winupdate-row">
                  <span>自动续期</span>
                  <b>{info.autoRenew ? '已开启（启动时 + 每小时）' : '未开启'}</b>
                </div>
                <div className="winupdate-row">
                  <span>目标暂停到期</span>
                  <b className="mono">{info.targetDate}</b>
                </div>
              </div>
              <div className="info-banner">
                <ShieldCheck size={15} />
                <div>
                  不修改 <b>Windows Update 服务</b>、计划任务或系统组件，避免破坏 Microsoft Store 与系统修复能力；
                  通过系统原生暂停日期（及旧版兼容策略）实现可逆暂停。
                </div>
              </div>
            </Panel>
          </div>

          <Panel eyebrow="REGISTRY STATE" title="暂停更新注册表状态" right={<span className="muted-note">HKLM · 需管理员写入</span>}>
            <div className="winupdate-reg-list">
              {regRows.map((r) => (
                <div className="winupdate-reg-row" key={r.name}>
                  <code>{r.name}</code>
                  <span className={r.ok ? 'is-ok' : ''}>{r.value}</span>
                  {r.ok && <CheckCircle2 size={14} />}
                </div>
              ))}
            </div>
            <div className="winupdate-reg-foot">
              <code>{info.uxKey}</code>
              {info.legacy && info.policyApplicable && <> · <code>{info.policyKey}\NoAutoUpdate</code></>}
            </div>
          </Panel>

          <Panel eyebrow="HOW IT WORKS" title="方案说明与注意事项">
            <ul className="winupdate-notes">
              <li><b>Windows 11 新版（22H2 / Build 22621 及以上）：</b>使用系统原生「暂停更新」日期，直接写入 9999-12-31，并设置最大暂停天数；不写组策略、不改服务，设置页仍可看到暂停状态。</li>
              <li><b>Windows 10 与旧版 Windows 11：</b>除暂停日期外，专业版 / 企业版 / 教育版会额外写入 <code>NoAutoUpdate=1</code> 组策略作为兼容兜底；家庭版不识别组策略，依靠暂停日期 + 自动续期。</li>
              <li><b>自动续期：</b>开启后 Minima 在每次启动和每小时检查一次，若 Windows 把暂停日期重置或缩短，会自动写回 9999-12-31。</li>
              <li><b>安全提醒：</b>暂停期间不会自动安装 Windows 安全补丁与功能更新。建议遇到重要安全更新时先点击「恢复 Windows 更新」，更新完成后再重新暂停。</li>
              <li><b>可逆：</b>首次写入的原值会记录到「设置与还原」；本页「恢复 Windows 更新」会清除暂停日期与兼容策略，不会还原启用前的旧暂停日期。</li>
            </ul>
          </Panel>
        </>
      ) : (
        <div className="warn-banner">
          <AlertTriangle size={16} />
          <span>无法读取 Windows 更新状态，请点击右上角刷新重试。</span>
        </div>
      )}
    </div>
  );
}
