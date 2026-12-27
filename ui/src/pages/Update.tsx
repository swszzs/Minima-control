import React, { useEffect, useState } from 'react';
import {
  ArrowRight,
  CheckCircle2,
  Clock,
  Download,
  FileCheck2,
  Info,
  RefreshCw,
  Rocket,
  ShieldCheck,
  Sparkles,
} from 'lucide-react';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { Panel, PageHead, Spinner, Tag, Toggle } from '../components/ui';
import { LogoMark } from '../components/Logo';
import { formatBytes, formatDateTime } from '../format';

const CURRENT_NOTES: string[] = [
  '安全加固：内置页面启用严格 CSP、导航白名单与 IPC 来源校验，修复系统调用相对路径与提权临时脚本问题',
  '更新链路：后端重新读取 HTTPS 同域清单并校验收包大小与 SHA-256，不再信任界面传入的地址与哈希；新增启动探活失败自动回滚',
  '修复清理目录联接（Junction）可能越界删除数据、注册表删除失败被误报成功、游戏模式优先级还原错误等问题',
  '修复多屏不同缩放比下悬浮窗错位、进程扫描长时间持锁、自动维护阻塞 Worker、规则文件半写入解析失败等问题',
  '修复窗口小于 1180×740 时界面最小尺寸溢出、启动失败无提示、单实例唤醒依赖窗口标题等问题',
  '优化前端动效性能与可访问性：移除大面积背景模糊、减少整页重绘动画、支持系统减少动态效果、正文文本可选中，新增页面级错误边界',
  '修复游戏模式退出后高性能电源方案未还原的问题：原方案持久化保存，关闭策略、退出程序、重启程序或异常退出后都会自动恢复为原电源方案',
  '修复自建高性能电源方案副本在重复进入游戏时被记录为原方案导致无法恢复的问题；修正拔插电源时强制切回高性能的逻辑',
  '修复自动更新脚本因缺少 UTF-8 BOM 导致中文解析失败、程序退出但未完成更新的问题（不再陷入更新死循环）',
  '自动更新成功后会同步更新卸载信息中的版本号，确保安装程序的版本校验准确',
  '关闭窗口最小化到托盘时不再弹出「已最小化到托盘」提示，静默后台运行',
  '安装程序覆盖安装前自动结束正在运行的 Minima 进程，避免提示进程正在运行或文件被占用',
  '安装程序新增版本校验：已安装更高版本时禁止低版本覆盖安装',
  'DNS 测速与一键推荐改为多轮探测取平均值，综合延迟、抖动与成功率评分，给出明确推荐并标注可用/一般/较慢/不稳定/不可用',
  '当前 DNS 综合评分与最优接近时保持当前设置，避免每次测速推荐来回跳',
  '无 IPv6 地址时跳过 IPv6 DNS 探测，不可用服务器提前结束重试，减少测速等待时间',
  '开机自启动改为最高权限的登录计划任务，重启后自动以管理员权限启动且不再出现 UAC 拦截或降权',
  '修复启动项与服务「一键推荐设置」可能误禁用 Minima 自身自启动的问题，自身启动项已加入保护',
  '旧版本写入的当前用户 Run 自启动项会在启动时自动清理并迁移到计划任务，卸载时一并移除',
  '软件默认开启开机自启动，启动时自动同步当前程序路径到当前用户 Run 键，可在设置页随时关闭',
  '修复退出游戏模式后 GPU 高性能偏好 / 全屏优化未还原的问题',
  '修复注册表值枚举失效导致启动项 Run、UWP 任务等列表缺失的问题',
  '修复设置页物理内存显示 0.0 GB 与注册表含路径值名解析错误',
  '修复注册表多级子键备份无法还原的问题，一键还原不再漏掉超过 500 条的记录',
  '性能监控模块关闭后彻底停止采样、FPS 与 nvidia-smi 采集，并隐藏悬浮窗',
  '网卡识别与 DNS 还原改用系统 IP Helper API，DNS 备份按网卡 GUID 定位并保留未填写的 IPv6 设置',
  '修复卸载残留（开机自启、用户数据）、自动更新失败无提示与旧更新包堆积',
  '修复托盘消息在管理员权限下可能被 UIPI 拦截、悬浮窗重绘频繁创建 GDI 对象的问题',
  '游戏模式默认不再自动写入 GPU 高性能偏好，卡顿统计改用 PresentMon 帧时间判定',
  '危险操作二次确认开关现已生效；清空待机列表改为默认关闭的高级选项',
  '新增崩溃日志与更新失败记录，修复并补充多项单元测试',
];

export default function Update({ ctx }: { ctx: AppCtx }) {
  const [installing, setInstalling] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    if (!ctx.updateInfo && !ctx.updateChecking) {
      void ctx.checkUpdate(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const info = ctx.updateInfo;
  const hasUpdate = !!info?.hasUpdate;
  const latest = info?.latest;
  const notes = latest?.notes && latest.notes.length > 0 ? latest.notes : null;
  const autoInstalling = ctx.updateInstalling;
  const busyInstalling = installing || autoInstalling;

  const installUpdate = async () => {
    if (!info || !latest) return;
    const ok = await ctx.confirm({
      title: `下载并安装 v${latest.version}？`,
      tone: 'lime',
      message: '将下载更新包并校验大小与 SHA-256，校验通过后自动替换当前程序并重启。',
      details: [
        `版本：v${latest.version}（${latest.versionCode}）`,
        `大小：${latest.size ? formatBytes(latest.size) : '未知'}`,
        `SHA-256：${latest.sha256.slice(0, 20)}…`,
        '下载与校验由后端重新读取更新清单并完成，不接受界面传入的地址或哈希',
        '更新过程中请勿关闭程序，完成后会自动重启；若新版本启动失败会自动回滚到上一版本',
      ],
      confirmLabel: '下载并安装',
    });
    if (!ok) return;
    setInstalling(true);
    setInstallError(null);
    try {
      await call('update.install');
      ctx.toast('success', '更新包已下载并校验', '即将重启并应用新版本，若启动失败会自动回滚…');
      window.setTimeout(() => {
        void call('app.quit').catch(() => undefined);
      }, 1000);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setInstallError(msg);
      ctx.toast('error', '安装更新失败', msg);
      setInstalling(false);
    }
  };

  const currentVersion = info?.currentVersion || ctx.caps.appVersion;
  const currentCode = info?.currentVersionCode ?? 20315;

  return (
    <div className="page update-page">
      <PageHead
        eyebrow="软件更新"
        title="软件更新"
        desc="启动时自动检查新版本；开启自动更新后会在发现新版本时自动下载、校验并重启完成更新，所有更新包都会核对大小与 SHA-256。"
        actions={
          <button className="btn btn--primary" onClick={() => void ctx.checkUpdate(false)} disabled={ctx.updateChecking || busyInstalling}>
            {ctx.updateChecking ? <Spinner size={14} /> : <RefreshCw size={15} />}
            {ctx.updateChecking ? '正在检查…' : '检查更新'}
          </button>
        }
      />

      <section className="update-hero">
        <div className="update-hero-art" aria-hidden="true" />
        <div className="update-hero-content">
          <div className="update-hero-brand">
            <LogoMark size={40} />
            <div>
              <div className="update-hero-name">Minima 控制台</div>
              <div className="update-hero-sub">Windows 11 优化控制台</div>
            </div>
          </div>
          <div className="update-version-row">
            <div className="update-version-block">
              <span className="update-version-label">当前版本</span>
              <span className="update-version-value">v{currentVersion}</span>
              <span className="update-version-code">build {currentCode}</span>
            </div>
            {hasUpdate && latest && (
              <>
                <ArrowRight size={22} className="update-version-arrow" />
                <div className="update-version-block is-new">
                  <span className="update-version-label">最新版本</span>
                  <span className="update-version-value">v{latest.version}</span>
                  <span className="update-version-code">build {latest.versionCode}</span>
                </div>
              </>
            )}
          </div>
          <div className="update-hero-status">
            {autoInstalling ? (
              <><Spinner size={14} /> 正在自动下载并校验更新包，完成后会自动重启…</>
            ) : ctx.updateChecking ? (
              <><Spinner size={14} /> 正在连接更新服务并检查版本…</>
            ) : hasUpdate && latest ? (
              <><Sparkles size={15} /> 发现新版本 v{latest.version}，建议更新以获得最新功能与修复</>
            ) : info ? (
              <><CheckCircle2 size={15} /> 当前已是最新版本，无需更新</>
            ) : (
              <><Info size={15} /> 尚未完成检查，可点击右上角「检查更新」</>
            )}
          </div>
          {hasUpdate && latest && (
            <button className="btn btn--primary btn--lg update-hero-btn" onClick={() => void installUpdate()} disabled={busyInstalling || ctx.updateChecking}>
              {busyInstalling ? <Spinner size={16} /> : <Download size={16} />}
              {autoInstalling ? '正在自动更新…' : installing ? '正在下载并校验更新包…' : `立即更新到 v${latest.version}`}
            </button>
          )}
        </div>
      </section>

      {ctx.updateError && (
        <div className="warn-banner">
          <Info size={15} />
          <span>检查更新失败：{ctx.updateError}</span>
          <button className="btn btn--ghost btn--sm" onClick={() => void ctx.checkUpdate(false)}>重试</button>
        </div>
      )}

      {installError && (
        <div className="warn-banner">
          <Info size={15} />
          <span>安装更新失败：{installError}</span>
        </div>
      )}

      {hasUpdate && latest && (
        <Panel
          eyebrow="WHAT'S NEW"
          title={`新版本 v${latest.version} 更新内容`}
          tone="lime"
          right={<Tag tone="lime">可更新</Tag>}
        >
          <div className="update-release-meta">
            <span><Clock size={13} /> 发布时间：{latest.releaseTime ? formatDateTime(new Date(latest.releaseTime).getTime() / 1000) : '—'}</span>
            <span><Download size={13} /> 更新包大小：{latest.size ? formatBytes(latest.size) : '—'}</span>
            <span title={latest.sha256}><ShieldCheck size={13} /> SHA-256：<code>{latest.sha256.slice(0, 16)}…</code></span>
          </div>
          {notes ? (
            <ul className="update-notes">
              {notes.map((n, i) => (
                <li key={i}><Sparkles size={14} /> <span>{n}</span></li>
              ))}
            </ul>
          ) : (
            <div className="update-notes-empty">本次更新包含性能优化、界面改进与问题修复。</div>
          )}
          <div className="update-install-row">
            <button className="btn btn--primary" onClick={() => void installUpdate()} disabled={busyInstalling}>
              {busyInstalling ? <Spinner size={14} /> : <Download size={15} />}
              {autoInstalling ? '正在自动更新…' : installing ? '正在下载并校验…' : '下载并安装'}
            </button>
            <span className="muted-note">
              {busyInstalling ? '正在下载更新包并校验 SHA-256，请勿关闭程序…' : '下载完成后会自动校验并重启应用'}
            </span>
          </div>
        </Panel>
      )}

      <div className="update-grid">
        <Panel eyebrow="CURRENT FEATURES" title={`当前版本 v${currentVersion} 功能亮点`}>
          <ul className="update-notes update-notes--current">
            {CURRENT_NOTES.map((n, i) => (
              <li key={i}><CheckCircle2 size={14} /> <span>{n}</span></li>
            ))}
          </ul>
        </Panel>

        <Panel eyebrow="UPDATE POLICY" title="更新说明">
          <div className="update-policy">
            <div className="update-policy-item">
              <div className="update-policy-icon"><Rocket size={17} /></div>
              <div style={{ flex: 1 }}>
                <b>检测到新版本自动更新</b>
                <span>开启后，启动检查或手动检查发现新版本时会自动下载、校验 SHA-256 并重启完成更新；关闭后仅提醒，由你手动确认。</span>
              </div>
              <Toggle checked={ctx.settings.autoUpdate} onChange={(v) => void ctx.updateSettings({ autoUpdate: v })} />
            </div>
            <div className="update-policy-item">
              <div className="update-policy-icon"><RefreshCw size={17} /></div>
              <div>
                <b>自动检查与提醒</b>
                <span>每次启动会在后台静默检查更新；即使关闭自动更新，发现新版本时也会通过弹窗提示、侧栏红点和顶部入口提醒你。</span>
              </div>
            </div>
            <div className="update-policy-item">
              <div className="update-policy-icon"><FileCheck2 size={17} /></div>
              <div>
                <b>完整性校验</b>
                <span>更新清单与更新包仅通过 HTTPS 获取且必须同域；后端重新读取清单并核对文件大小与 SHA-256，任一不匹配都会中止更新。</span>
              </div>
            </div>
            <div className="update-policy-item">
              <div className="update-policy-icon"><ShieldCheck size={17} /></div>
              <div>
                <b>启动探活与自动回滚</b>
                <span>替换前自动备份上一版本；新版本启动后需通过界面初始化健康检查，失败会自动回滚到上一版本并提示原因。</span>
              </div>
            </div>
          </div>
        </Panel>
      </div>
    </div>
  );
}
