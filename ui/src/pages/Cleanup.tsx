import React, { useEffect, useMemo, useState } from 'react';
import {
  Bug,
  CheckCircle2,
  Download,
  FolderOpen,
  Globe,
  HardDrive,
  Image as ImageIcon,
  Info,
  Recycle,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Timer,
  Trash2,
  Wrench,
} from '../components/icons';
import { call } from '../api';
import type { AppCtx } from '../ctx';
import { Panel, PageHead, RecommendButton, Select, Spinner, Tag, Toggle } from '../components/ui';
import { formatBytes } from '../format';
import type { CleanupCategory, CleanupResult } from '../types';

const CAT_ICON: Record<string, React.ReactNode> = {
  userTemp: <Trash2 size={18} />,
  winTemp: <HardDrive size={18} />,
  updateCache: <Download size={18} />,
  deliveryOpt: <FolderOpen size={18} />,
  crashDumps: <Bug size={18} />,
  thumbCache: <ImageIcon size={18} />,
  inetCache: <Globe size={18} />,
  recycleBin: <Recycle size={18} />,
};

export default function Cleanup({ ctx }: { ctx: AppCtx }) {
  const { settings, scene, caps } = ctx;
  const [cats, setCats] = useState<CleanupCategory[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [cleaning, setCleaning] = useState(false);
  const [result, setResult] = useState<CleanupResult | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);

  const scan = async (keepSelection = false) => {
    setLoading(true);
    setScanError(null);
    try {
      const res = await call<{ categories: CleanupCategory[] }>('cleanup.scan');
      setCats(res.categories);
      if (keepSelection) {
        setSelected((prev) => prev.filter((id) => res.categories.some((c) => c.id === id && c.exists)));
      } else {
        setSelected(res.categories.filter((c) => c.recommended && c.exists).map((c) => c.id));
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setScanError(msg);
      ctx.toast('error', '扫描失败', msg);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void scan();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const totalBytes = useMemo(() => cats.reduce((s, c) => s + c.bytes, 0), [cats]);
  const totalFiles = useMemo(() => cats.reduce((s, c) => s + c.files, 0), [cats]);
  const selectedCats = useMemo(() => cats.filter((c) => selected.includes(c.id)), [cats, selected]);
  const selectedBytes = useMemo(() => selectedCats.reduce((s, c) => s + c.bytes, 0), [selectedCats]);
  const selectedFiles = useMemo(() => selectedCats.reduce((s, c) => s + c.files, 0), [selectedCats]);

  const toggleCat = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const runClean = async () => {
    if (selected.length === 0) return;
    const ok = await ctx.confirm({
      title: '清理选中的系统垃圾？',
      eyebrow: 'CLEANUP CONFIRM',
      tone: 'danger',
      message: `将清理 ${selectedCats.length} 个类别，预计释放 ${formatBytes(selectedBytes)}（${selectedFiles} 个文件）。清理会跳过正在被占用的文件与符号链接。`,
      details: [...selectedCats.map((c) => `${c.name} · ${formatBytes(c.bytes)} · ${c.files} 个文件`), '注意：临时文件清理属于永久删除，不会写入还原备份'],
      confirmLabel: '开始清理',
      force: true,
    });
    if (!ok) return;
    setCleaning(true);
    try {
      const res = await call<CleanupResult>('cleanup.run', { ids: selected });
      setResult(res);
      ctx.toast('success', '清理完成', `释放 ${formatBytes(res.freedBytes)}，删除 ${res.deletedFiles} 个文件，跳过 ${res.skippedFiles} 个占用文件`);
      void scan(true);
    } catch (e) {
      ctx.toast('error', '清理失败', e instanceof Error ? e.message : String(e));
    } finally {
      setCleaning(false);
    }
  };

  const applyRecommended = async () => {
    const recIds = cats.filter((c) => c.recommended && c.exists).map((c) => c.id);
    const ok = await ctx.confirm({
      title: '应用清理推荐设置？',
      tone: 'lime',
      message: '将开启自动维护（每 60 分钟清理推荐类别），并把清理勾选恢复为推荐项；不会立即删除任何文件。',
      details: [
        `自动维护：开启，间隔 60 分钟，游戏模式下自动暂停`,
        `勾选推荐类别 ${recIds.length} 项（安全临时文件与缓存）`,
        '临时文件清理为永久删除，不写入还原备份；系统调校类更改仍可还原',
      ],
      confirmLabel: '应用推荐设置',
    });
    if (!ok) return;
    const saved = await ctx.updateSettings({ autoMaintenance: true, maintenanceIntervalMin: 60, cleanupCategories: recIds });
    setSelected(recIds);
    if (saved) ctx.toast('success', '清理推荐设置已应用', `自动维护已开启，已勾选 ${recIds.length} 个推荐类别`);
  };

  const allChecked = cats.length > 0 && cats.every((c) => !c.exists || selected.includes(c.id));
  const toggleAll = () => {
    if (allChecked) setSelected([]);
    else setSelected(cats.filter((c) => c.exists).map((c) => c.id));
  };

  return (
    <div className="page">
      <PageHead
        eyebrow="STORAGE CLEANUP // 05"
        title="系统清理"
        desc="扫描临时文件、更新缓存、崩溃转储、缩略图与浏览器缓存、传递优化缓存与回收站。清理在独立线程执行，不阻塞仪表盘。"
        actions={
          <>
            <RecommendButton onClick={() => void applyRecommended()} disabled={loading || cleaning} />
            <button className="btn btn--primary" onClick={() => void runClean()} disabled={selected.length === 0 || cleaning || scene.gameMode || selectedBytes === 0}>
              {cleaning ? <Spinner size={14} /> : <Sparkles size={15} />} 清理所选（{formatBytes(selectedBytes)}）
            </button>
            <button className="btn btn--ghost" onClick={() => void scan(true)} disabled={loading || cleaning}>
              {loading ? <Spinner size={14} /> : <RefreshCw size={15} />} 重新扫描
            </button>
          </>
        }
      />

      {scene.gameMode && (
        <div className="warn-banner">
          <ShieldAlert size={16} />
          <span>游戏模式进行中：已暂停清理、更新扫描、索引与备份任务，退出游戏后恢复。</span>
          <button className="btn btn--danger btn--sm" onClick={() => void ctx.toggleGameMode()}>退出游戏模式</button>
        </div>
      )}

      {scanError && (
        <div className="warn-banner">
          <Info size={16} />
          <span>扫描失败：{scanError}。可点击「重新扫描」重试。</span>
        </div>
      )}

      <div className="cleanup-hero">
        <div className="cleanup-total">
          <div className="cleanup-kicker">可清理空间</div>
          <div className="cleanup-total-value">{loading ? '—' : formatBytes(totalBytes)}</div>
          <div className="cleanup-total-sub">
            {loading ? '正在扫描系统垃圾…' : `共 ${totalFiles} 个文件 · 已选 ${selectedCats.length} 类 / ${formatBytes(selectedBytes)}`}
          </div>
          <div className="cleanup-total-actions">
            <button className="btn btn--ghost btn--sm" onClick={toggleAll} disabled={loading}>
              {allChecked ? '取消全选' : '全选可清理项'}
            </button>
          </div>
        </div>
        <div className="cleanup-auto-card">
          <div className="cleanup-auto-head">
            <div className="quick-icon quick-icon--orange"><Wrench size={18} /></div>
            <div>
              <div className="quick-title">自动维护</div>
              <div className="quick-desc">按固定间隔自动清理「推荐」类别，游戏模式下自动暂停</div>
            </div>
            <Toggle checked={settings.autoMaintenance} onChange={(v) => void ctx.updateSettings({ autoMaintenance: v })} />
          </div>
          <div className="cleanup-auto-row">
            <span><Timer size={14} /> 维护间隔</span>
            <Select
              value={settings.maintenanceIntervalMin}
              options={[15, 30, 60, 120, 240].map((m) => ({ value: String(m), label: `每 ${m} 分钟` }))}
              onChange={(v) => void ctx.updateSettings({ maintenanceIntervalMin: Number(v) })}
            />
          </div>
          <div className="cleanup-auto-note">
            上次自动维护：{settings.lastMaintenance ? new Date(settings.lastMaintenance * 1000).toLocaleString() : '尚未执行'}
          </div>
        </div>
      </div>

      {result && (
        <Panel eyebrow="LAST CLEANUP // 上次清理结果" title="清理完成" tone="lime" className="result-panel">
          <div className="result-strip">
            <div><span>释放空间</span><b className="lime">{formatBytes(result.freedBytes)}</b></div>
            <div><span>删除文件</span><b>{result.deletedFiles}</b></div>
            <div><span>跳过占用</span><b>{result.skippedFiles}</b></div>
            <div><span>耗时</span><b>{result.durationMs < 1000 ? `${result.durationMs} ms` : `${(result.durationMs / 1000).toFixed(1)} s`}</b></div>
          </div>
          <div className="result-cats">
            {result.perCategory.map((c) => (
              <div className="result-cat" key={c.id}>
                <CheckCircle2 size={14} />
                <span>{c.name}</span>
                <b>{formatBytes(c.bytes)}</b>
                <em>{c.files} 个文件</em>
              </div>
            ))}
          </div>
        </Panel>
      )}

      <div className="cleanup-grid">
        {loading && cats.length === 0 && (
          <div className="loading-block loading-block--wide"><Spinner size={18} /> 正在扫描磁盘与缓存目录…</div>
        )}
        {cats.map((c) => {
          const checked = selected.includes(c.id);
          return (
            <div
              key={c.id}
              className={`cleanup-card ${checked ? 'is-checked' : ''} ${!c.exists || c.bytes === 0 ? 'is-empty' : ''}`}
              onClick={() => c.exists && toggleCat(c.id)}
            >
              <div className="cleanup-card-top">
                <div className={`cleanup-icon ${checked ? 'is-on' : ''}`}>{CAT_ICON[c.id] || <Trash2 size={18} />}</div>
                <div className="cleanup-check">{checked && <span>✓</span>}</div>
              </div>
              <div className="cleanup-name">{c.name}</div>
              <div className="cleanup-desc">{c.desc}</div>
              <div className="cleanup-size-row">
                <div>
                  <div className="cleanup-size">{formatBytes(c.bytes)}</div>
                  <div className="cleanup-files">{c.exists ? `${c.files} 个文件` : '目录不存在'}</div>
                </div>
                <div className="cleanup-tags">
                  {c.recommended && <Tag tone="lime">推荐</Tag>}
                  {c.risk === 'caution' && <Tag tone="orange">谨慎</Tag>}
                  {c.needsAdmin && <Tag tone="muted" outline>需管理员</Tag>}
                </div>
              </div>
            </div>
          );
        })}
      </div>

      <div className="info-banner">
        <Info size={15} />
        <span>清理会跳过符号链接、正在占用的文件以及本工具自身的数据目录；「回收站」会永久清空回收站内容；「Windows 更新缓存」清理后不影响已安装更新，但下次更新需重新下载缓存。清理临时文件属于永久删除，不写入还原备份；其他系统调校更改均可在「设置与还原」中逐项或一键恢复。</span>
      </div>
    </div>
  );
}
