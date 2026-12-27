export function formatBytes(bytes: number, digits = 1): string {
  if (!bytes || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const v = bytes / Math.pow(1024, i);
  return `${v.toFixed(i === 0 ? 0 : digits)} ${units[i]}`;
}

export function formatKbps(kbps: number): { value: string; unit: string } {
  if (kbps >= 1024) return { value: (kbps / 1024).toFixed(1), unit: 'MB/s' };
  return { value: kbps >= 100 ? kbps.toFixed(0) : kbps.toFixed(1), unit: 'KB/s' };
}

export function formatDuration(sec: number): string {
  if (!sec || sec < 0) return '0 秒';
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  if (h > 0) return `${h} 小时 ${m} 分`;
  if (m > 0) return `${m} 分 ${s} 秒`;
  return `${s} 秒`;
}

export function formatAgo(tsSec: number): string {
  if (!tsSec) return '—';
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - tsSec);
  if (diff < 60) return `${diff} 秒前`;
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`;
  return `${Math.floor(diff / 86400)} 天前`;
}

export function formatDateTime(tsSec: number): string {
  if (!tsSec) return '—';
  const d = new Date(tsSec * 1000);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getMonth() + 1}/${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

export function formatUptime(startMs: number, nowMs: number): string {
  const sec = Math.max(0, Math.floor((nowMs - startMs) / 1000));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export function riskLabel(risk: string): string {
  switch (risk) {
    case 'safe':
      return '安全';
    case 'caution':
      return '谨慎';
    case 'critical':
      return '受保护';
    default:
      return risk;
  }
}

export function riskTone(risk: string): 'green' | 'orange' | 'red' | 'muted' {
  switch (risk) {
    case 'safe':
      return 'green';
    case 'caution':
      return 'orange';
    case 'critical':
      return 'red';
    default:
      return 'muted';
  }
}

export function kindLabel(kind: string): string {
  switch (kind) {
    case 'run':
      return '注册表 Run';
    case 'startupFolder':
      return '启动文件夹';
    case 'uwp':
      return 'UWP 启动任务';
    case 'service':
      return 'Windows 服务';
    case 'driver':
      return '驱动';
    case 'winlogon':
      return 'Winlogon';
    case 'printMonitor':
      return '打印监视器';
    case 'explorer':
      return '资源管理器扩展';
    default:
      return kind;
  }
}

export function moduleLabel(module: string): string {
  switch (module) {
    case 'game':
      return '场景';
    case 'process':
      return '进程';
    case 'cleanup':
      return '清理';
    case 'privacy':
      return '隐私';
    case 'network':
      return '网络';
    case 'startup':
      return '启动项';
    case 'gpu':
      return '显卡';
    case 'memory':
      return '内存';
    case 'debloat':
      return '瘦身';
    case 'settings':
      return '设置';
    case 'rules':
      return '规则';
    case 'changes':
      return '还原';
    case 'maintenance':
      return '维护';
    default:
      return '系统';
  }
}

export function pct(v: number): string {
  return `${Math.round(v)}%`;
}
