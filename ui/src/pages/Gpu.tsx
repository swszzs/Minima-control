import React, { useEffect, useState } from 'react';
import {
  ExternalLink,
  Gauge,
  Info,
  Monitor,
  Plus,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Trash2,
  Zap,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { EmptyState, Panel, PageHead, RecommendButton, Select, Spinner, Tag, Toggle } from '../components/ui';
import type { GpuInfo } from '../types';

const PREF_MODES: { value: string; label: string }[] = [
  { value: 'high', label: '高性能（独显）' },
  { value: 'system', label: '系统默认' },
  { value: 'power', label: '节能（核显）' },
];

export default function Gpu({ ctx }: { ctx: AppCtx }) {
  const [info, setInfo] = useState<GpuInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [hagsBusy, setHagsBusy] = useState(false);
  const [panelBusy, setPanelBusy] = useState<string | null>(null);
  const [prefBusy, setPrefBusy] = useState<string | null>(null);
  const [newExe, setNewExe] = useState('');
  const [newMode, setNewMode] = useState('high');
  const [addingPref, setAddingPref] = useState(false);

  const load = async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await call<GpuInfo>('gpu.info');
      setInfo(res);
    } catch (e) {
      ctx.toast('error', '读取显卡信息失败', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const toggleHags = async (next: boolean) => {
    if (!info) return;
    const ok = await ctx.confirm({
      title: next ? '开启硬件加速 GPU 计划（HAGS）？' : '关闭硬件加速 GPU 计划（HAGS）？',
      eyebrow: 'HAGS // HW SCHEDULING',
      tone: next ? 'lime' : 'default',
      message: '修改将写入 HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers\\HwSchMode，需要重启系统后生效。',
      details: [
        next ? 'HwSchMode = 2（开启）' : 'HwSchMode = 1（关闭）',
        '重启后可降低部分游戏的渲染延迟',
        '原值已备份，可随时还原或再次切换',
      ],
      confirmLabel: next ? '开启并写入' : '关闭并写入',
    });
    if (!ok) return;
    setHagsBusy(true);
    try {
      const hags = await call<GpuInfo['hags']>('gpu.setHags', { enabled: next });
      setInfo((prev) => (prev ? { ...prev, hags } : prev));
      ctx.toast('success', next ? 'HAGS 已开启' : 'HAGS 已关闭', '需要重启系统后生效；原值已写入备份');
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '设置 HAGS 失败', e instanceof Error ? e.message : String(e));
    } finally {
      setHagsBusy(false);
    }
  };

  const applyRecommended = async () => {
    if (!info) return;
    if (!info.hags.supported) {
      ctx.toast('info', '当前系统不支持 HAGS', '无需调整，显卡偏好与全屏优化可按需手动设置');
      return;
    }
    if (info.hags.enabled) {
      ctx.toast('info', '推荐设置已生效', '硬件加速 GPU 计划（HAGS）已处于开启状态');
      return;
    }
    const ok = await ctx.confirm({
      title: '应用显卡推荐设置？',
      tone: 'lime',
      message: '将开启硬件加速 GPU 计划（HAGS），可降低部分游戏的渲染延迟。修改写入注册表并备份原值，需要重启系统后生效。',
      details: ['HwSchMode = 2（开启 HAGS）', '重启系统后生效', '原值已写入备份，可随时还原'],
      confirmLabel: '开启 HAGS',
    });
    if (!ok) return;
    setHagsBusy(true);
    try {
      const hags = await call<GpuInfo['hags']>('gpu.setHags', { enabled: true });
      setInfo((prev) => (prev ? { ...prev, hags } : prev));
      ctx.toast('success', '显卡推荐设置已应用', 'HAGS 已开启，重启系统后生效；原值已写入备份');
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '应用推荐设置失败', e instanceof Error ? e.message : String(e));
    } finally {
      setHagsBusy(false);
    }
  };

  const openPanel = async (vendor: string, label: string) => {
    setPanelBusy(vendor);
    try {
      const res = await call<{ opened: string; fallback: boolean }>('gpu.openPanel', { vendor });
      if (res.fallback) ctx.toast('info', `未检测到 ${label} 控制面板`, `已打开 Windows 图形设置（${res.opened}）`);
      else ctx.toast('success', `已打开 ${label}`, res.opened);
    } catch (e) {
      ctx.toast('error', '打开失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPanelBusy(null);
    }
  };

  const changePref = async (exe: string, mode: string) => {
    setPrefBusy(exe);
    try {
      const next = await call<GpuInfo>('gpu.setPreference', { exe, mode });
      setInfo(next);
      ctx.toast('success', mode === 'remove' ? '已移除 GPU 偏好' : 'GPU 偏好已更新', mode === 'remove' ? exe : `${exe} → ${PREF_MODES.find((m) => m.value === mode)?.label || mode}`);
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '设置 GPU 偏好失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPrefBusy(null);
    }
  };

  const addPref = async () => {
    const exe = newExe.trim();
    if (!exe.toLowerCase().endsWith('.exe')) {
      ctx.toast('warn', '请输入有效的 exe 路径', '例如 C:\\Games\\MyGame\\game.exe');
      return;
    }
    setAddingPref(true);
    try {
      const next = await call<GpuInfo>('gpu.setPreference', { exe, mode: newMode });
      setInfo(next);
      setNewExe('');
      ctx.toast('success', '已添加 GPU 偏好', `${exe} → ${PREF_MODES.find((m) => m.value === newMode)?.label}`);
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '添加失败', e instanceof Error ? e.message : String(e));
    } finally {
      setAddingPref(false);
    }
  };

  const restoreFso = async (exe: string) => {
    setPrefBusy(exe);
    try {
      const next = await call<GpuInfo>('gpu.setFso', { exe, disabled: false });
      setInfo(next);
      ctx.toast('success', '已恢复全屏优化', exe);
      void ctx.refreshChanges();
    } catch (e) {
      ctx.toast('error', '恢复失败', e instanceof Error ? e.message : String(e));
    } finally {
      setPrefBusy(null);
    }
  };

  return (
    <div className="page">
      <PageHead
        eyebrow="GRAPHICS CONTROL // 07"
        title="显卡管理"
        desc="查看显卡适配器与驱动，管理硬件加速 GPU 计划（HAGS）、独立显卡高性能偏好与全屏优化，并快速跳转到显卡厂商控制面板。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={loading || hagsBusy || !info} />
            <button className="btn btn--ghost" onClick={() => void load()} disabled={loading}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 刷新
            </button>
          </>
        }
      />

      {loading && !info ? (
        <div className="loading-block"><Spinner size={18} /> 正在读取显卡适配器与注册表配置…</div>
      ) : info ? (
        <>
          <div className="gpu-adapters">
            {info.adapters.length === 0 && <EmptyState icon={<Monitor size={26} />} title="未检测到显卡适配器" />}
            {info.adapters.map((a) => (
              <div className="adapter-card" key={a.deviceId + a.name}>
                <div className="adapter-top">
                  <div className={`adapter-icon adapter-icon--${a.vendor}`}><Monitor size={22} /></div>
                  <div className="adapter-title-wrap">
                    <div className="adapter-name">{a.name}</div>
                    <div className="adapter-vendor">{a.vendorLabel} · {a.deviceId}</div>
                  </div>
                  <Tag tone={a.vendor === 'nvidia' ? 'lime' : a.vendor === 'amd' ? 'red' : 'cyan'}>{a.vendorLabel}</Tag>
                </div>
                <div className="adapter-stats">
                  <div><span>驱动版本</span><b>{a.driverVersion || '—'}</b></div>
                  <div><span>显存</span><b>{a.vramGb > 0 ? `${a.vramGb.toFixed(1)} GB` : '—'}</b></div>
                  <div><span>设备 ID</span><b className="mono">{a.deviceId || '—'}</b></div>
                </div>
              </div>
            ))}
          </div>

          <div className="gpu-main-grid">
            <Panel eyebrow="HARDWARE SCHEDULING" title="硬件加速 GPU 计划（HAGS）" tone={info.hags.enabled ? 'lime' : undefined}>
              <div className="hags-box">
                <div className="hags-left">
                  <div className={`hags-orb ${info.hags.enabled ? 'is-on' : ''}`}><Zap size={26} /></div>
                  <div>
                    <div className="hags-status">
                      {info.hags.enabled ? '已开启' : info.hags.value == null ? '未配置（跟随系统默认）' : '已关闭'}
                      {info.hags.enabled && <Tag tone="lime">生效中</Tag>}
                      {!info.hags.supported && <Tag tone="orange">当前系统不支持</Tag>}
                    </div>
                    <div className="hags-desc">{info.hags.desc}</div>
                    <div className="hags-reg">
                      <code>{info.graphicsKey}</code> → <code>HwSchMode</code> = {info.hags.value == null ? '未设置' : info.hags.value}
                    </div>
                  </div>
                </div>
                <div className="hags-right">
                  <div className="toggle-cell">
                    {hagsBusy && <Spinner size={16} />}
                    <Toggle
                      checked={info.hags.enabled}
                      disabled={!info.hags.supported || hagsBusy}
                      onChange={(v) => void toggleHags(v)}
                      title={!info.hags.supported ? '当前系统不支持 HAGS' : '切换 HAGS（需重启）'}
                    />
                  </div>
                  <div className="hags-reboot"><Info size={13} /> 修改后需要重启系统生效</div>
                </div>
              </div>
            </Panel>

            <Panel eyebrow="VENDOR CONTROL PANEL" title="厂商控制面板">
              <div className="vendor-panels">
                {info.vendorPanels.map((p) => (
                  <div className="vendor-panel-row" key={p.id}>
                    <div className={`adapter-icon adapter-icon--${p.id}`}><Sparkles size={18} /></div>
                    <div className="vendor-panel-info">
                      <div className="vendor-panel-name">{p.label} 控制面板</div>
                      <div className="vendor-panel-sub">{p.available ? '已检测到本机控制面板程序' : '未检测到控制面板，将打开 Windows 图形设置'}</div>
                    </div>
                    <button className="btn btn--ghost btn--sm" onClick={() => void openPanel(p.id, p.label)} disabled={panelBusy === p.id}>
                      {panelBusy === p.id ? <Spinner size={13} /> : <ExternalLink size={14} />} 打开
                    </button>
                  </div>
                ))}
              </div>
              <div className="info-banner">
                <Info size={15} />
                <span>可在厂商面板中进一步设置独显直连、DLSS / FSR、低延迟模式与超频；本工具只负责写入 Windows 层的 GPU 偏好并快速跳转。</span>
              </div>
            </Panel>
          </div>

          <Panel
            eyebrow="USER GPU PREFERENCES"
            title={`应用 GPU 偏好（${info.preferences.length}）`}
            right={<span className="muted-note">HKCU\Software\Microsoft\DirectX\UserGpuPreferences</span>}
          >
            <div className="pref-add-row">
              <input
                className="input mono"
                value={newExe}
                onChange={(e) => setNewExe(e.target.value)}
                placeholder="C:\Games\MyGame\game.exe"
                onKeyDown={(e) => { if (e.key === 'Enter') void addPref(); }}
              />
              <Select value={newMode} options={PREF_MODES} onChange={setNewMode} />
              <button className="btn btn--primary btn--sm" onClick={() => void addPref()} disabled={addingPref || !newExe.trim()}>
                {addingPref ? <Spinner size={13} /> : <Plus size={14} />} 添加偏好
              </button>
            </div>
            {info.preferences.length === 0 ? (
              <EmptyState icon={<Gauge size={26} />} title="尚未配置任何应用的 GPU 偏好" desc="添加游戏 exe 并选择「高性能（独显）」，可让笔记本双显卡优先使用独立显卡运行。" />
            ) : (
              <div className="table-wrap">
                <table className="table">
                  <thead>
                    <tr>
                      <th>程序路径</th>
                      <th>当前模式</th>
                      <th>注册表值</th>
                      <th className="act-col">操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    {info.preferences.map((p) => (
                      <tr key={p.exe}>
                        <td><span className="mono path-cell" title={p.exe}>{p.exe}</span></td>
                        <td>
                          <Select
                            value={p.mode}
                            options={PREF_MODES}
                            disabled={prefBusy === p.exe}
                            onChange={(v) => void changePref(p.exe, v)}
                          />
                        </td>
                        <td><code className="inline-code">{p.value}</code></td>
                        <td className="act-col">
                          <div className="row-actions">
                            <button className="row-act row-act--danger" title="移除偏好" disabled={prefBusy === p.exe} onClick={() => void changePref(p.exe, 'remove')}>
                              {prefBusy === p.exe ? <Spinner size={14} /> : <Trash2 size={14} />}
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </Panel>

          <Panel
            eyebrow="FULLSCREEN OPTIMIZATIONS"
            title={`已关闭全屏优化的应用（${info.fsoEntries.length}）`}
            right={<span className="muted-note">HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers</span>}
          >
            {info.fsoEntries.length === 0 ? (
              <EmptyState icon={<Monitor size={26} />} title="暂无关闭全屏优化的应用" desc="在「游戏模式 → 游戏策略」中开启「关闭全屏优化」，进入游戏时会自动写入并可在此恢复。" />
            ) : (
              <div className="fso-list">
                {info.fsoEntries.map((f) => (
                  <div className="fso-row" key={f.exe}>
                    <div className="fso-info">
                      <div className="mono path-cell" title={f.exe}>{f.exe}</div>
                      <code className="inline-code">{f.value}</code>
                    </div>
                    <button className="btn btn--ghost btn--sm" onClick={() => void restoreFso(f.exe)} disabled={prefBusy === f.exe}>
                      {prefBusy === f.exe ? <Spinner size={13} /> : <RotateCcw size={14} />} 恢复全屏优化
                    </button>
                  </div>
                ))}
              </div>
            )}
          </Panel>
        </>
      ) : (
        <EmptyState icon={<Monitor size={26} />} title="无法读取显卡信息" desc="点击右上角刷新重试。" />
      )}
    </div>
  );
}
