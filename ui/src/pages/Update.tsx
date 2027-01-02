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
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { Panel, PageHead, Spinner, Tag, Toggle } from '../components/ui';
import { LogoMark } from '../components/Logo';
import { formatBytes, formatDateTime } from '../format';

/// 各版本内置更新说明：仅展示当前版本自身的内容，不混入历史版本
const VERSION_NOTES: Record<string, string[]> = {
  '0.1.18': [
    '优化了软件性能，软件本身占用',
    '修复了部分已知bug',
    '修复系统总览与性能监控的 CPU 频率长期显示 0.00 GHz 的问题，改为实时读取当前主频',
    '修复微信小程序容器 WeChatAppEx 等聊天组件被游戏启发式规则误判为游戏的问题，避免错误触发游戏模式与帧率采集',
  ],
  '0.1.17': [
    '新增「更新管理」页面：支持将 Windows 更新暂停至 9999 年并自动续期，Windows 10 / 旧版 Windows 11 额外写入兼容策略，可一键恢复更新并还原原设置',
    '「设置还原 → 功能模块」新增「更新管理」开关，默认开启，一键推荐设置同步开启',
    '规则库改为从云端按文件名下载，安装包不再内置规则；首次启动自动下载 game.json、apps.json、services.json，之后定时检查更新，也支持手动下载单个或全部规则',
    '「设置还原 → 规则库与本地数据」展示各规则文件的版本、条目数量、更新日期与下载状态，并支持重新加载与打开规则目录',
    '兼容云端规则新的包装格式与空字段，旧版本地 games.json 自动迁移为 game.json 并保留自定义游戏规则',
    '首次安装默认开启功能模块、开机自启动与危险操作二次确认，其余开关默认关闭；旧版本用户已保存的开关状态保持不变',
    '点击「一键推荐设置」后按推荐开启对应开关，未推荐项保持关闭需手动开启',
  ],
  '0.1.16': [
    '首次安装时功能模块、开机自启动与危险操作二次确认默认开启，其余设置开关默认关闭；点击「一键推荐设置」后按推荐开启，未推荐项保持关闭需手动开启',
    '修复自动清理面板下方空白，使物理内存与自动清理面板高度对齐',
    '修复性能悬浮窗 FPS 不显示：游戏启动器与前台程序也会被 PresentMon 采集，并修正微信被误判为游戏导致游戏模式卡住的问题',
    '内存管理新增 Mem Reduct 风格清理：支持工作集、系统文件缓存、低优先级 / 全部待机列表、已修改页面列表，并加入阈值与定时间隔自动清理',
    '统一侧边栏菜单字数与分组标题，所有入口保持四字显示',
    '游戏模式页将游戏会话记录压缩并移入「等待游戏启动」下方空白区域，无数据时显示紧凑图标与提示',
    '内存管理页将自动清理面板移入物理内存下方，消除页面大片空白',
    '性能监控页将性能悬浮窗与进程能效管理上下互换',
    '统一软件更新入口与下载链接，移除重复安装按钮，规范更新包地址并支持清单地址回退，修复更新下载 404',
    'SQLite 日志按数量与天数自动清理：日志保留最近 7 天且最多 300 条，游戏会话保留最近 90 天且最多 100 条',
  ],
  '0.1.15': [
    '修复悬浮窗 FPS 不显示：支持游戏启动器与前台应用帧率采集，并修正微信误判为游戏的问题',
    '内存管理页面升级为 Mem Reduct 风格，新增 6 种原生清理方式与自动清理',
  ],
  '0.1.14': [
    '移除界面、文档与日志中的私有地址明文展示，内置端点统一编码管理',
    '游戏识别规则继续从云端自动同步更新，并保留用户自定义规则',
    '加载旧配置时自动清理可能残留的明文更新源地址',
    '源码、注释与示例不再出现私有下载或更新地址',
  ],
};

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
  const currentCode = info?.currentVersionCode ?? 20322;
  // 更新源返回的 notes 仅对最新版本有效：仅当最新版本就是当前版本时直接使用，否则回退到内置的当前版本说明
  const currentNotes = latest && latest.version === currentVersion && latest.notes && latest.notes.length > 0
    ? latest.notes
    : VERSION_NOTES[currentVersion] || [];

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
            <span className="muted-note">
              {busyInstalling
                ? '正在下载更新包并校验 SHA-256，请勿关闭程序…'
                : `点击上方「立即更新到 v${latest.version}」即可下载并安装，所有更新入口使用同一规范下载地址`}
            </span>
          </div>
        </Panel>
      )}

      <div className="update-grid">
        <Panel eyebrow="CURRENT VERSION" title={`当前版本 v${currentVersion} 更新内容`}>
          {currentNotes.length > 0 ? (
            <ul className="update-notes update-notes--current">
              {currentNotes.map((n, i) => (
                <li key={i}><CheckCircle2 size={14} /> <span>{n}</span></li>
              ))}
            </ul>
          ) : (
            <div className="update-notes-empty">当前版本暂无更新说明。</div>
          )}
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
