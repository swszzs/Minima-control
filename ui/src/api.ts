type Listener = (payload: any) => void;
type MockModule = typeof import('./mock');
let mockReady: Promise<MockModule> | null = null;

// 仅在浏览器预览（无 IPC 桥）时按需加载 mock，生产包不预加载、不执行 mock 代码
function ensureMock(): Promise<MockModule> {
  if (!mockReady) {
    mockReady = import('./mock').then((m) => {
      m.registerMockEmitter(dispatch);
      m.startMockEvents();
      return m;
    });
  }
  return mockReady;
}
type Pending = { resolve: (v: any) => void; reject: (e: Error) => void };

const pending = new Map<number, Pending>();
const listeners = new Map<string, Set<Listener>>();
let seq = 0;
let bridgeReady = false;
let mockMode = false;

declare global {
  interface Window {
    ipc?: { postMessage: (msg: string) => void };
    __nexusResolve?: (id: number, ok: boolean, data: any) => void;
    __nexusEvent?: (name: string, payload: any) => void;
    __nexusBridgeReady?: boolean;
    __NEXUS_MOCK__?: boolean;
  }
}

function dispatch(name: string, payload: any) {
  const set = listeners.get(name);
  if (!set) return;
  set.forEach((fn) => {
    try {
      fn(payload);
    } catch (e) {
      console.error('[nexus] listener error', name, e);
    }
  });
}

export function initBridge() {
  if (bridgeReady) return;
  bridgeReady = true;
  mockMode = !(typeof window !== 'undefined' && window.ipc && typeof window.ipc.postMessage === 'function');
  window.__nexusBridgeReady = true;
  window.__NEXUS_MOCK__ = mockMode;
  window.__nexusResolve = (id: number, ok: boolean, data: any) => {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    if (ok) p.resolve(data);
    else p.reject(new Error(data?.message || '操作失败'));
  };
  window.__nexusEvent = (name: string, payload: any) => dispatch(name, payload);
}

export function onEvent(name: string, cb: Listener): () => void {
  let set = listeners.get(name);
  if (!set) {
    set = new Set();
    listeners.set(name, set);
  }
  set.add(cb);
  return () => {
    set?.delete(cb);
  };
}

export async function call<T = any>(cmd: string, args: Record<string, any> = {}): Promise<T> {
  if (!bridgeReady) initBridge();
  if (mockMode || !window.ipc) {
    const m = await ensureMock();
    return m.mockCall(cmd, args) as Promise<T>;
  }
  return new Promise<T>((resolve, reject) => {
    const id = ++seq;
    // 兜底超时：避免后台极端无响应时 pending 条目永久驻留
    const timer = window.setTimeout(() => {
      if (pending.delete(id)) reject(new Error('后台响应超时，请稍后重试'));
    }, 600_000);
    pending.set(id, {
      resolve: (v) => {
        window.clearTimeout(timer);
        resolve(v);
      },
      reject: (e) => {
        window.clearTimeout(timer);
        reject(e);
      },
    });
    try {
      window.ipc!.postMessage(JSON.stringify({ id, cmd, args }));
    } catch (e) {
      window.clearTimeout(timer);
      pending.delete(id);
      reject(e instanceof Error ? e : new Error(String(e)));
    }
  });
}

export function isMockMode() {
  return mockMode;
}
