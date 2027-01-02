import React, { useEffect, useMemo, useState } from 'react';
import {
  Check,
  Gauge,
  Globe,
  Info,
  Network as NetworkIcon,
  RefreshCw,
  Rocket,
  Server,
  Sparkles,
  Wifi,
  Zap,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { Panel, PageHead, RecommendButton, Spinner, Tag, Toggle } from '../components/ui';
import type { DnsPreset, NetworkInfo } from '../types';

function isIpv4(s: string): boolean {
  const parts = s.trim().split('.');
  if (parts.length !== 4) return false;
  return parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) >= 0 && Number(p) <= 255);
}

function isIpv6(s: string): boolean {
  const v = s.trim();
  if (!v.includes(':')) return false;
  try {
    new URL(`http://[${v}]/`);
    return true;
  } catch {
    return false;
  }
}

function regionLabel(r: string): string {
  if (r === 'cn') return '国内';
  if (r === 'global') return '海外';
  return '自动';
}

interface DnsLatency {
  id: string;
  latencyMs: number | null;
  avgMs?: number | null;
  jitterMs?: number | null;
  successRate?: number;
  samples?: number;
  rounds?: number;
  v4Ms: number | null;
  v6Ms: number | null;
  score?: number | null;
  ok: boolean;
  verdict?: string;
  verdictLabel?: string;
}

interface DnsTestResult {
  results: DnsLatency[];
  recommendedId?: string | null;
  recommendedName?: string | null;
  reason?: string;
  keptCurrent?: boolean;
  rounds?: number;
  ts: number;
}

export default function Network({ ctx }: { ctx: AppCtx }) {
  const { caps } = ctx;
  const [info, setInfo] = useState<NetworkInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [dns1, setDns1] = useState('');
  const [dns2, setDns2] = useState('');
  const [dns61, setDns61] = useState('');
  const [dns62, setDns62] = useState('');
  const [testing, setTesting] = useState(false);
  const [latency, setLatency] = useState<Record<string, DnsLatency>>({});
  const [dnsAdvice, setDnsAdvice] = useState<{ recommendedId: string | null; reason: string; keptCurrent: boolean } | null>(null);
  const [recommending, setRecommending] = useState(false);

  const load = async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await call<NetworkInfo>('network.info');
      setInfo(res);
    } catch (e) {
      ctx.toast('error', '读取网络信息失败', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const activePresetId = useMemo(() => {
    if (!info || !info.ok) return '';
    if (info.dhcp && info.dhcp6) return 'dhcp';
    const norm4 = [...info.dns].sort().join(',');
    const norm6 = [...(info.dns6 || [])].sort().join(',');
    const hit = info.presets.find((p) => {
      if (p.id === 'dhcp') return false;
      const p4 = [...p.servers].sort().join(',');
      const p6 = [...(p.serversV6 || [])].sort().join(',');
      return p4 === norm4 && p6 === norm6;
    });
    return hit ? hit.id : 'custom';
  }, [info]);

  const fastest = useMemo(() => {
    const recId = dnsAdvice?.recommendedId;
    if (recId && latency[recId]?.ok) return latency[recId];
    const list = Object.values(latency).filter((r) => r.ok && r.latencyMs != null);
    list.sort((a, b) => (a.score ?? a.latencyMs ?? 0) - (b.score ?? b.latencyMs ?? 0));
    return list[0] || null;
  }, [latency, dnsAdvice]);

  const applyTestResult = (res: DnsTestResult) => {
    const map: Record<string, DnsLatency> = {};
    res.results.forEach((r) => {
      map[r.id] = r;
    });
    setLatency(map);
    setDnsAdvice({
      recommendedId: res.recommendedId ?? null,
      reason: res.reason || '',
      keptCurrent: !!res.keptCurrent,
    });
  };

  const applyDns = async (preset: DnsPreset | 'custom', custom4?: string[], custom6?: string[]) => {
    if (!info) return;
    if (!info.ok) {
      ctx.toast('error', '未检测到活动网卡', info.error || '请检查网络连接后重试');
      return;
    }
    let label = '自定义 DNS';
    let details: string[] = [];
    let payload: Record<string, any> = {};
    if (preset === 'custom') {
      const list4 = (custom4 || [dns1, dns2]).map((s) => s.trim()).filter(Boolean);
      const list6 = (custom6 || [dns61, dns62]).map((s) => s.trim()).filter(Boolean);
      if (list4.length === 0 && list6.length === 0) {
        ctx.toast('warn', '请至少填写一个 DNS 地址', '可填写 IPv4 或 IPv6，或两者都填');
        return;
      }
      if (list4.length > 2 || list6.length > 2) {
        ctx.toast('warn', '每种协议最多填写 2 个 DNS 地址');
        return;
      }
      if (list4.some((s) => !isIpv4(s))) {
        ctx.toast('warn', 'IPv4 DNS 地址格式无效', '例如 223.5.5.5');
        return;
      }
      if (list6.some((s) => !isIpv6(s))) {
        ctx.toast('warn', 'IPv6 DNS 地址格式无效', '例如 2400:3200::1');
        return;
      }
      details = [
        list4.length ? `IPv4：${list4.join(' / ')}` : 'IPv4：保持当前设置不变',
        list6.length ? `IPv6：${list6.join(' / ')}` : 'IPv6：保持当前设置不变',
      ];
      payload = { preset: 'custom', custom: list4, custom6: list6 };
    } else {
      label = preset.name;
      details =
        preset.id === 'dhcp'
          ? ['IPv4 与 IPv6 DNS 均恢复为自动获取 (DHCP)']
          : [
              preset.servers.length ? `IPv4：${preset.servers.join(' / ')}` : 'IPv4：保持当前设置不变',
              (preset.serversV6 || []).length ? `IPv6：${(preset.serversV6 || []).join(' / ')}` : 'IPv6：保持当前设置不变（该预设未提供 IPv6 地址）',
            ];
      payload = { preset: preset.id };
    }
    const ok = await ctx.confirm({
      title: `切换 DNS：${label}？`,
      tone: 'lime',
      message: `将修改活动网卡「${info.alias}」的 DNS 设置，切换瞬间可能有短暂解析波动。原 IPv4 / IPv6 DNS 配置都会写入备份，可随时单独或一键还原。`,
      details,
      confirmLabel: '应用 DNS',
    });
    if (!ok) return;
    setBusy(preset === 'custom' ? 'custom' : preset.id);
    try {
      const res = await call<NetworkInfo>('network.setDns', payload);
      setInfo(res);
      ctx.toast('success', 'DNS 已更新', `${label} 已应用到 ${res.alias}`);
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '设置 DNS 失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  };

  const testDns = async (silent = false) => {
    if (!info?.ok) return null;
    setTesting(true);
    try {
      const res = await call<DnsTestResult>('network.testDns');
      applyTestResult(res);
      const rec = res.recommendedId ? res.results.find((r) => r.id === res.recommendedId) : null;
      if (!silent) {
        if (rec) {
          const name = res.recommendedName || info.presets.find((p) => p.id === rec.id)?.name || rec.id;
          const metric = rec.avgMs != null ? `平均 ${rec.avgMs.toFixed(1)} ms` : '';
          const jitter = rec.jitterMs != null ? `抖动 ${rec.jitterMs.toFixed(1)} ms` : '';
          ctx.toast('success', res.keptCurrent ? 'DNS 测速完成 · 建议保持当前' : 'DNS 测速完成 · 推荐方案已确定', `${name}${metric ? ` · ${metric}` : ''}${jitter ? ` · ${jitter}` : ''}`);
        } else {
          ctx.toast('warn', 'DNS 测速未获得响应', '请检查网络连接，或确认防火墙未拦截 UDP 53 端口');
        }
      }
      return res;
    } catch (e) {
      ctx.toast('error', 'DNS 测速失败', e instanceof Error ? e.message : String(e));
      return null;
    } finally {
      setTesting(false);
    }
  };

  const applyFastest = async () => {
    if (!fastest || !info) return;
    const preset = info.presets.find((p) => p.id === fastest.id);
    if (!preset) return;
    await applyDns(preset);
  };

  const applyRecommended = async () => {
    if (!info?.ok) {
      ctx.toast('error', '未检测到活动网卡');
      return;
    }
    const ok = await ctx.confirm({
      title: '应用网络推荐设置？',
      tone: 'lime',
      message: '将对全部 DNS 预设进行多轮测速（取平均值并统计抖动与成功率），综合速度与稳定性选出最合适的一组；若当前 DNS 与最优成绩接近会保持当前设置，避免频繁切换。',
      details: [
        'DNS：多轮测速取平均，兼顾延迟与稳定性，选择综合评分最高的预设',
        '当前 DNS 与最优成绩接近时保持当前设置，避免每次测速结果来回跳',
        '调优：禁用 Nagle 算法（降低小包延迟）',
        '调优：关闭网络节流并优化多媒体调度',
        '所有更改均写入备份库，可在「设置与还原」逐项或一键还原',
      ],
      confirmLabel: '开始测速并应用',
    });
    if (!ok) return;
    setRecommending(true);
    try {
      const res = await call<DnsTestResult>('network.testDns');
      applyTestResult(res);
      const recId = res.recommendedId;
      const best = recId ? res.results.find((r) => r.id === recId) : null;
      let applied = '';
      if (best) {
        const preset = info.presets.find((p) => p.id === best.id);
        if (preset) {
          // 若推荐的就是当前已生效的 DNS，则不重复写入
          if (activePresetId !== preset.id) {
            await call('network.setDns', { preset: preset.id });
          }
          applied = preset.name;
        }
      }
      let tweakOk = 0;
      const tweakFails: string[] = [];
      for (const t of info.tweaks) {
        if (t.active) {
          tweakOk++;
          continue;
        }
        try {
          await call('network.setTweak', { id: t.id, enabled: true });
          tweakOk++;
        } catch (e) {
          tweakFails.push(`${t.name}：${e instanceof Error ? e.message : String(e)}`);
        }
      }
      await load(true);
      void ctx.refreshChanges();
      if (applied) {
        const metric = best?.avgMs != null ? `（平均 ${best.avgMs.toFixed(1)} ms${best.jitterMs != null ? `，抖动 ${best.jitterMs.toFixed(1)} ms` : ''}）` : '';
        const action = res.keptCurrent ? `保持 ${applied}` : `已切换到 ${applied}`;
        ctx.toast('success', '网络推荐设置已应用', `${action}${metric}，${tweakOk} 项调优已启用`);
      } else {
        ctx.toast('warn', 'DNS 测速未获得响应', `已启用 ${tweakOk} 项调优；DNS 保持当前设置`);
      }
      tweakFails.slice(0, 2).forEach((m) => ctx.toast('warn', '部分调优未生效', m));
    } catch (e) {
      ctx.toast('error', '应用网络推荐设置失败', e instanceof Error ? e.message : String(e));
    } finally {
      setRecommending(false);
    }
  };

  const toggleTweak = async (id: string, name: string, next: boolean) => {
    if (!info) return;
    if (next) {
      const ok = await ctx.confirm({
        title: `启用「${name}」？`,
        tone: 'danger',
        message: id === 'nagle' ? '将关闭活动网卡的 Nagle 算法并启用 TCP 立即确认，可降低网游延迟，但可能略微增加小包流量与 CPU 占用。' : '将关闭系统网络节流并调整多媒体系统响应，让前台游戏获得更多网络与调度资源，可能影响后台大流量传输。',
        details: id === 'nagle' ? ['TcpAckFrequency = 1', 'TCPNoDelay = 1', 'TcpDelAckTicks = 0', '写入活动网卡 GUID 对应的 Tcpip\\Parameters\\Interfaces 键'] : ['NetworkThrottlingIndex = 0xFFFFFFFF（关闭节流）', 'SystemResponsiveness = 10', '写入 HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile'],
        confirmLabel: '启用并写入',
      });
      if (!ok) return;
    }
    setBusy(id);
    try {
      const res = await call<NetworkInfo>('network.setTweak', { id, enabled: next });
      setInfo(res);
      ctx.toast('success', next ? '调优已启用' : '调优已关闭', name);
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '设置失败', e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  };

  const latencyText = (r: DnsLatency) => {
    if (!r.ok || r.latencyMs == null) return '超时';
    return `${r.latencyMs.toFixed(0)} ms`;
  };

  const verdictTone = (v?: string): 'lime' | 'green' | 'cyan' | 'orange' | 'red' | 'muted' => {
    if (v === 'recommended') return 'lime';
    if (v === 'good') return 'cyan';
    if (v === 'fair') return 'muted';
    if (v === 'unstable') return 'orange';
    return 'red';
  };

  return (
    <div className="page">
      <PageHead
        eyebrow="网络优化"
        title="网络优化"
        desc="管理活动网卡的 IPv4 / IPv6 DNS、公共 DNS 测速优选、Nagle 算法与网络节流。所有修改都会备份原值，可单独或一键还原。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={recommending || busy !== null || loading || !info?.ok} label={recommending ? '正在测速…' : '一键推荐设置'} />
            <button className="btn btn--ghost" onClick={() => void load()} disabled={loading}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 刷新网络状态
            </button>
          </>
        }
      />

      {loading && !info ? (
        <div className="loading-block"><Spinner size={18} /> 正在读取活动网卡与 DNS 配置…</div>
      ) : info ? (
        <>
          <div className="adapter-banner">
            <div className="adapter-banner-left">
              <div className="adapter-banner-icon"><Wifi size={24} /></div>
              <div>
                <div className="adapter-banner-title">
                  {info.alias}
                  <Tag tone={info.ok ? 'green' : 'red'}>{info.ok ? info.status || '已连接' : '未连接'}</Tag>
                  <Tag tone={info.dhcp ? 'cyan' : 'lime'}>{info.dhcp ? 'DNS 自动获取' : 'DNS 手动配置'}</Tag>
                  {info.ok && <Tag tone={info.dhcp6 ? 'muted' : 'lime'}>{info.dhcp6 ? 'IPv6 DNS 自动' : 'IPv6 DNS 手动'}</Tag>}
                </div>
                <div className="adapter-banner-sub">
                  {info.ok ? (
                    <>
                      {info.linkSpeed || '未知速率'} · IPv4 {info.ip || '—'} · IPv6 {info.ip6 || '未分配'}
                      <br />
                      DNS：{info.dns.length ? info.dns.join(' / ') : '自动（未检测到）'}
                      {(info.dns6 || []).length ? ` · IPv6 ${(info.dns6 || []).join(' / ')}` : ' · IPv6 自动'}
                    </>
                  ) : (
                    info.error || '未检测到活动网卡'
                  )}
                </div>
              </div>
            </div>
            <div className="adapter-banner-meta">
              <span>接口索引 <b>{info.index || '—'}</b></span>
              <span>GUID <code>{info.guid ? info.guid.slice(0, 18) + '…' : '—'}</code></span>
            </div>
          </div>

          <Panel
            eyebrow="DNS PRESETS"
            title="DNS 服务器"
            right={
              <div className="proc-toolbar">
                <span className="muted-note">当前：{activePresetId === 'custom' ? '自定义 DNS' : info.presets.find((p) => p.id === activePresetId)?.name || '未知'}</span>
                <button className="btn btn--primary btn--sm" onClick={() => void applyFastest()} disabled={!fastest || busy !== null || !info.ok || activePresetId === fastest?.id}>
                  <Sparkles size={14} /> 应用推荐{fastest ? `（${latencyText(fastest)}）` : ''}
                </button>
                <button className="btn btn--ghost btn--sm" onClick={() => void testDns()} disabled={testing || busy !== null || !info.ok}>
                  {testing ? <Spinner size={13} /> : <Gauge size={14} />} {testing ? '测速中…' : 'DNS 测速'}
                </button>
              </div>
            }
          >
            {dnsAdvice?.recommendedId && (
              <div className="info-banner" style={{ marginBottom: 12 }}>
                <Info size={15} />
                <span>
                  <b>{dnsAdvice.keptCurrent ? '建议保持当前 DNS：' : '推荐：'}</b>
                  {info.presets.find((p) => p.id === dnsAdvice.recommendedId)?.name || dnsAdvice.recommendedId}
                  {dnsAdvice.reason ? ` — ${dnsAdvice.reason}` : ''}
                </span>
              </div>
            )}
            <div className="dns-grid">
              {info.presets.map((p) => {
                const active = activePresetId === p.id;
                const lat = latency[p.id];
                const recommended = dnsAdvice?.recommendedId === p.id;
                return (
                  <button
                    key={p.id}
                    className={`dns-card ${active ? 'is-active' : ''} ${recommended ? 'is-recommended' : ''} ${lat ? (lat.ok ? 'has-latency' : 'is-timeout') : ''}`}
                    disabled={busy !== null || testing || !info.ok}
                    onClick={() => void applyDns(p)}
                  >
                    <div className="dns-card-top">
                      <div className={`dns-icon dns-icon--${p.region}`}><Globe size={18} /></div>
                      <Tag tone={p.region === 'cn' ? 'lime' : p.region === 'global' ? 'cyan' : 'muted'}>{regionLabel(p.region)}</Tag>
                      {lat?.verdictLabel && <Tag tone={verdictTone(lat.verdict)} outline>{lat.verdictLabel}</Tag>}
                      {lat && (
                        <span
                          className={`dns-latency ${lat.ok ? (lat.latencyMs != null && lat.latencyMs < 60 ? 'is-fast' : '') : 'is-bad'}`}
                          title={`平均：${lat.avgMs != null ? `${lat.avgMs.toFixed(1)} ms` : '无响应'} · 抖动：${lat.jitterMs != null ? `${lat.jitterMs.toFixed(1)} ms` : '—'} · 成功率：${lat.successRate != null ? `${Math.round(lat.successRate * 100)}%` : '0%'} · IPv4：${lat.v4Ms != null ? `${lat.v4Ms.toFixed(1)} ms` : '无响应'} · IPv6：${lat.v6Ms != null ? `${lat.v6Ms.toFixed(1)} ms` : '无响应'}`}
                        >
                          {latencyText(lat)}
                        </span>
                      )}
                      {active && <span className="dns-active-mark"><Check size={13} /> 使用中</span>}
                    </div>
                    <div className="dns-name">{p.name}</div>
                    <div className="dns-servers mono">{p.servers.length ? p.servers.join('  ·  ') : '由 DHCP 自动分配'}</div>
                    {(p.serversV6 || []).length > 0 && <div className="dns-servers dns-servers--v6 mono">IPv6 {(p.serversV6 || []).join('  ·  ')}</div>}
                    <div className="dns-desc">{p.desc}</div>
                    {lat?.ok && lat.jitterMs != null && (
                      <div className="dns-desc">抖动 ±{lat.jitterMs.toFixed(1)} ms · 成功率 {Math.round((lat.successRate ?? 1) * 100)}%</div>
                    )}
                    {busy === p.id && <div className="dns-busy"><Spinner size={14} /> 正在应用…</div>}
                  </button>
                );
              })}
            </div>

            <div className="dns-custom">
              <div className="dns-custom-head">
                <Server size={15} />
                <span>自定义 DNS（IPv4 / IPv6）</span>
                {activePresetId === 'custom' && <Tag tone="lime">使用中</Tag>}
              </div>
              <div className="dns-custom-row">
                <input className="input mono" value={dns1} onChange={(e) => setDns1(e.target.value)} placeholder="IPv4 首选，例如 223.5.5.5" />
                <input className="input mono" value={dns2} onChange={(e) => setDns2(e.target.value)} placeholder="IPv4 备用（可选）" />
              </div>
              <div className="dns-custom-row">
                <input className="input mono" value={dns61} onChange={(e) => setDns61(e.target.value)} placeholder="IPv6 首选，例如 2400:3200::1（可选）" />
                <input className="input mono" value={dns62} onChange={(e) => setDns62(e.target.value)} placeholder="IPv6 备用（可选）" />
                <button
                  className="btn btn--primary btn--sm"
                  onClick={() => void applyDns('custom', [dns1, dns2].map((s) => s.trim()).filter(Boolean), [dns61, dns62].map((s) => s.trim()).filter(Boolean))}
                  disabled={busy !== null || !info.ok || (!dns1.trim() && !dns61.trim())}
                >
                  {busy === 'custom' ? <Spinner size={13} /> : <Zap size={14} />} 应用自定义 DNS
                </button>
              </div>
              <div className="dns-custom-note">支持 IPv4 与 IPv6 地址；只填写其中一种协议时，另一种协议会恢复自动获取。点击「自动获取 (DHCP)」可一键恢复默认。DNS 测速通过 UDP 53 端口对每个预设连续探测多轮，取平均值并统计抖动与成功率，综合评分给出推荐（当前 DNS 与最优接近时保持当前，避免反复切换）；结果仍会受本地网络与代理环境影响。</div>
            </div>
          </Panel>

          <Panel
            eyebrow="TCP & SCHEDULER TWEAKS"
            title="延迟与网络节流调优"
            right={<span className="muted-note">可选 · 全部可还原</span>}
          >
            <div className="tweak-list">
              {info.tweaks.map((t) => (
                <div key={t.id} className={`tweak-row ${t.active ? 'is-on' : ''}`}>
                  <div className="tweak-icon">{t.id === 'nagle' ? <Rocket size={18} /> : <NetworkIcon size={18} />}</div>
                  <div className="tweak-info">
                    <div className="tweak-title">
                      {t.name}
                      <Tag tone={t.risk === 'caution' ? 'orange' : 'lime'} outline>{t.risk === 'caution' ? '谨慎' : '可选'}</Tag>
                      {t.needsAdmin && <Tag tone="muted" outline>需管理员</Tag>}
                      {t.active && <Tag tone="lime">已启用</Tag>}
                    </div>
                    <div className="tweak-desc">{t.desc}</div>
                    {t.note && <div className="tweak-note"><Info size={12} /> {t.note}</div>}
                  </div>
                  <div className="toggle-cell">
                    {busy === t.id && <Spinner size={15} />}
                    <Toggle
                      checked={t.active}
                      disabled={busy === t.id}
                      onChange={(v) => void toggleTweak(t.id, t.name, v)}
                      title={t.active ? '关闭并还原' : '启用调优'}
                    />
                  </div>
                </div>
              ))}
            </div>
            <div className="info-banner">
              <Info size={15} />
              <span>Nagle 调优写入活动网卡 GUID 下的 <code>TcpAckFrequency</code> / <code>TCPNoDelay</code> / <code>TcpDelAckTicks</code>；网络节流写入 <code>NetworkThrottlingIndex</code> 与 <code>SystemResponsiveness</code>。关闭开关会优先还原原值，没有备份时删除写入值。</span>
            </div>
          </Panel>
        </>
      ) : null}
    </div>
  );
}
