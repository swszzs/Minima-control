//! 程序入口：窗口、消息循环、IPC 路由、单实例。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleanup;
mod commands;
mod core;
mod db;
mod debloat;
mod endpoints;
mod events;
mod game;
mod gpu;
mod memory;
mod metrics;
mod network;
mod overlay;
mod processes;
mod rules;
mod startup;
mod state;
mod tray;
mod update;
mod util;
mod winreg;
mod winupdate;

use std::borrow::Cow;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use include_dir::{include_dir, Dir};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, Theme, WindowBuilder};
use wry::http::{Request, Response};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

use crate::commands::Emit;
use crate::events::AppEvent;
use crate::state::AppState;

// 前端构建产物（预压缩版，由 ui/vite.config.ts 的 embedCompressed 插件生成）：
// 每个文件在 web-embed/ 中保存为 `<原名>.z`（zlib/DEFLATE），内嵌体积约为原始产物的 1/3；
// 收到请求时在 Rust 侧解压后返回明文（WebView2 不会对自定义协议的响应做 Content-Encoding 解码）。
static ASSETS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/ui/web-embed");

enum WorkerMsg {
    Ipc(String),
    Action(String),
}

fn mime_for(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".woff") {
        "font/woff"
    } else if lower.ends_with(".map") {
        "application/json"
    } else {
        "application/octet-stream"
    }
}

const APP_ORIGIN: &str = "http://app.localhost";
const APP_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'none'; object-src 'none'; frame-src 'none'; media-src 'none'; worker-src 'none'; base-uri 'none'; form-action 'none'";

/// 单文件解压上限（防止异常数据导致超大内存占用）；当前最大产物约 230 KB
const ASSET_MAX_BYTES: usize = 8 * 1024 * 1024;

/// 解压后的前端资源缓存：每个内嵌文件只解压一次，整个进程生命周期复用（资源总量 < 1 MB）
fn decoded_asset(file: &include_dir::File<'static>) -> Option<&'static [u8]> {
    static CACHE: std::sync::OnceLock<Mutex<std::collections::HashMap<String, &'static [u8]>>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let key = file.path().to_string_lossy().to_string();
    if let Ok(map) = cache.lock() {
        if let Some(bytes) = map.get(&key) {
            return Some(*bytes);
        }
    }
    let body = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(file.contents(), ASSET_MAX_BYTES).ok()?;
    let leaked: &'static [u8] = Box::leak(body.into_boxed_slice());
    if let Ok(mut map) = cache.lock() {
        map.insert(key, leaked);
    }
    Some(leaked)
}

fn serve_asset(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    // 产物统一以 `<path>.z` 存储；对无扩展名的前端路由回退到入口页 index.html.z
    let file = ASSETS
        .get_file(format!("{path}.z"))
        .or_else(|| if !path.contains('.') { ASSETS.get_file("index.html.z") } else { None });
    // 带内容哈希的构建产物可长期缓存；index.html 等入口文件保持 no-store
    let cache_control = if path.starts_with("assets/") && path.contains('-') {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    match file {
        Some(f) => match decoded_asset(f) {
            Some(body) => Response::builder()
                .status(200)
                .header("Content-Type", mime_for(path))
                .header("Cache-Control", cache_control)
                .header("Content-Security-Policy", APP_CSP)
                .header("X-Content-Type-Options", "nosniff")
                .header("Referrer-Policy", "no-referrer")
                .body(Cow::Borrowed(body))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b"error"[..]))),
            None => Response::builder()
                .status(500)
                .header("Content-Type", "text/plain; charset=utf-8")
                .header("X-Content-Type-Options", "nosniff")
                .body(Cow::Borrowed(&b"Asset Decode Error"[..]))
                .unwrap(),
        },
        None => Response::builder()
            .status(404)
            .header("Content-Type", "text/plain; charset=utf-8")
            .header("X-Content-Type-Options", "nosniff")
            .body(Cow::Borrowed(&b"Not Found"[..]))
            .unwrap(),
    }
}

/// 写入启动日志并弹出可读错误框（release 无控制台，失败不能静默）
fn show_startup_error(message: &str) {
    let log_dir = util::app_data_dir().join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let path = log_dir.join("startup.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {}", util::now_ms(), message);
    }
    let text = util::wide(&format!("Minima 启动失败：\n\n{message}\n\n日志已写入：\n{}", path.display()));
    let caption = util::wide("Minima 控制台");
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            0x10,
        );
    }
}

const ICON_PLATE_STOPS: [(f32, [f32; 3]); 3] = [
    (0.0, [33.0, 29.0, 85.0]),
    (0.5, [19.0, 16.0, 56.0]),
    (1.0, [11.0, 9.0, 34.0]),
];
const ICON_RIM_STOPS: [(f32, [f32; 3]); 3] = [
    (0.0, [154.0, 140.0, 255.0]),
    (0.55, [183.0, 125.0, 255.0]),
    (1.0, [255.0, 106.0, 217.0]),
];
const ICON_M_POINTS: [(f32, f32); 5] = [
    (15.4, 44.6),
    (15.4, 17.6),
    (32.0, 34.6),
    (48.6, 17.6),
    (48.6, 44.6),
];
const ICON_M_GRAD_STOPS: [(f32, [f32; 3]); 3] = [
    (0.0, [139.0, 123.0, 255.0]),
    (0.55, [184.0, 120.0, 255.0]),
    (1.0, [255.0, 95.0, 210.0]),
];

fn icon_stops(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    for i in 0..stops.len() - 1 {
        let (t0, c0) = stops[i];
        let (t1, c1) = stops[i + 1];
        if t <= t1 {
            let k = (t - t0) / (t1 - t0);
            return [c0[0] + (c1[0] - c0[0]) * k, c0[1] + (c1[1] - c0[1]) * k, c0[2] + (c1[2] - c0[2]) * k];
        }
    }
    stops[stops.len() - 1].1
}

fn icon_sd_round_rect(x: f32, y: f32, hw: f32, r: f32) -> f32 {
    let dx = (x - 0.5).abs() - hw + r;
    let dy = (y - 0.5).abs() - hw + r;
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

fn icon_sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let l2 = vx * vx + vy * vy;
    let t = if l2 <= 1e-9 { 0.0 } else { ((wx * vx + wy * vy) / l2).clamp(0.0, 1.0) };
    ((px - (ax + t * vx)).powi(2) + (py - (ay + t * vy)).powi(2)).sqrt()
}

fn icon_m_dist(gx: f32, gy: f32) -> f32 {
    let mut md = f32::MAX;
    for i in 0..ICON_M_POINTS.len() - 1 {
        let a = ICON_M_POINTS[i];
        let b = ICON_M_POINTS[i + 1];
        md = md.min(icon_sd_segment(gx, gy, a.0, a.1, b.0, b.1));
    }
    md
}

fn icon_glyph_pixel(gx: f32, gy: f32) -> Option<[f32; 3]> {
    if icon_m_dist(gx, gy) <= 4.2 {
        let (vx, vy) = (33.2f32, 28.0f32);
        let t = ((gx - 15.4) * vx + (gy - 16.0) * vy) / (vx * vx + vy * vy);
        return Some(icon_stops(&ICON_M_GRAD_STOPS, t));
    }
    if ((gx - 32.0).powi(2) + (gy - 51.6).powi(2)).sqrt() <= 3.0 {
        return Some([94.0, 234.0, 212.0]);
    }
    None
}

// 与 ui/src/components/Logo.tsx、scripts/gen_icon.py 同源的窗口图标采样：
// 暗色圆角玻璃底板（靛紫渐变 + 紫色柔光 + 紫→品红细描边）+ 圆头渐变 "M" + 薄荷色圆点
fn icon_sample(x: f32, y: f32) -> [f32; 4] {
    let sd = icon_sd_round_rect(x, y, 28.5 / 64.0, 19.0 / 64.0) * 64.0;
    if sd > 0.0 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let (px, py) = (x * 64.0, y * 64.0);
    // 底板渐变
    let mut c = icon_stops(&ICON_PLATE_STOPS, (((px - 3.5) / 57.0) * 0.4 + (py - 3.5) / 57.0) / 1.16);
    // 字标后方的紫色柔光
    let hd = ((px - 32.0).powi(2) + (py - 31.0).powi(2)).sqrt() / 23.0;
    if hd < 1.0 {
        let ha = if hd <= 0.6 { 0.42 + (0.12 - 0.42) * (hd / 0.6) } else { 0.12 * (1.0 - (hd - 0.6) / 0.4) };
        let h = [124.0, 107.0, 255.0];
        for i in 0..3 {
            c[i] += (h[i] - c[i]) * ha;
        }
    }
    // 细描边（紫 → 品红）
    if (sd + 0.8).abs() <= 0.65 {
        let rc = icon_stops(&ICON_RIM_STOPS, (px + py - 8.6) / 110.8);
        for i in 0..3 {
            c[i] += (rc[i] - c[i]) * 0.8;
        }
    }
    // 字标（缩放入底板）
    let gx = (px - 6.4) / 0.8;
    let gy = (py - 4.9) / 0.8;
    if let Some(g) = icon_glyph_pixel(gx, gy) {
        c = g;
    }
    [c[0], c[1], c[2], 255.0]
}

fn make_icon() -> Option<Icon> {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let ss = 3u32;
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss as f32) / size as f32;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss as f32) / size as f32;
                    let c = icon_sample(px, py);
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            let i = ((y * size + x) * 4) as usize;
            if a > 0.0 {
                rgba[i] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                rgba[i + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                rgba[i + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                rgba[i + 3] = a.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Icon::from_rgba(rgba, size, size).ok()
}

/// 窗口隐藏到托盘/最小化后回收本进程与所属 WebView2 子进程的工作集，降低托盘常驻内存占用（页面按需换回）
fn trim_own_working_set() {
    unsafe {
        let handle = windows_sys::Win32::System::Threading::GetCurrentProcess();
        let _ = windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(handle, usize::MAX, usize::MAX);
    }
    trim_webview_children();
}

/// 仅回收本程序直接/间接派生的 msedgewebview2.exe 工作集，不触碰其他应用或本程序拉起的临时工具进程
fn trim_webview_children() {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    fn is_webview_exe(buf: &[u16]) -> bool {
        const TARGET: &[u8] = b"msedgewebview2.exe";
        let mut len = 0usize;
        while len < buf.len() && len < TARGET.len() && buf[len] != 0 {
            len += 1;
        }
        if len != TARGET.len() {
            return false;
        }
        buf[..len].iter().zip(TARGET).all(|(c, b)| *c < 128 && ((*c as u8) | 0x20) == *b)
    }

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entries: Vec<(u32, u32, bool)> = Vec::new();
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            entries.push((entry.th32ProcessID, entry.th32ParentProcessID, is_webview_exe(&entry.szExeFile)));
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);

        let mut queue: Vec<u32> = vec![std::process::id()];
        let mut targets: Vec<u32> = Vec::new();
        let mut visited = 0usize;
        while let Some(parent) = queue.pop() {
            if visited > 512 {
                break;
            }
            for (pid, ppid, is_wv) in &entries {
                if *ppid == parent && *pid != parent {
                    visited += 1;
                    if *is_wv && !targets.contains(pid) {
                        targets.push(*pid);
                    }
                    if !queue.contains(pid) {
                        queue.push(*pid);
                    }
                }
            }
        }
        for pid in targets {
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !h.is_null() {
                let _ = SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
                CloseHandle(h);
            }
        }
    }
}

fn dark_titlebar(window: &tao::window::Window) {    let hwnd = window.hwnd() as windows_sys::Win32::Foundation::HWND;
    let enabled: i32 = 1;
    unsafe {
        let _ = windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            20, // DWMWA_USE_IMMERSIVE_DARK_MODE
            &enabled as *const i32 as *const std::ffi::c_void,
            4,
        );
    }
}

/// 单实例检查：已有实例运行时，唤醒已有主窗口（包括隐藏到托盘的情况）并让当前进程退出
fn activate_existing_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    unsafe {
        let name: Vec<u16> = "Local\\MinimaControlSingleInstance"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let err = GetLastError();
        if handle.is_null() && err != 5 {
            return false;
        }
        // ERROR_ALREADY_EXISTS(183) 或 ERROR_ACCESS_DENIED(5)：说明已有实例持有互斥量
        if err == ERROR_ALREADY_EXISTS || err == 5 {
            let title: Vec<u16> = "Minima 控制台"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            for _ in 0..20 {
                // 优先广播注册消息唤醒已有窗口，不依赖硬编码窗口标题
                crate::tray::broadcast_activate();
                let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
                if !hwnd.is_null() {
                    ShowWindow(hwnd, SW_SHOW);
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            return true;
        }
        false
    }
}

fn install_panic_hook() {
    static SHOWN: AtomicBool = AtomicBool::new(false);
    static MAIN_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();
    let _ = MAIN_THREAD.set(std::thread::current().id());
    std::panic::set_hook(Box::new(|info| {
        let location = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "未知错误".to_string()
        };
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let msg = format!("[{}] 线程 {} 在 {} 发生崩溃：{}\n", util::now_ms(), thread, location, payload);
        let path = util::app_data_dir().join("crash.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(msg.as_bytes());
        }
        // 仅在主线程崩溃时弹窗，避免后台线程 panic 阻塞在非 UI 线程的消息框上
        let is_main = MAIN_THREAD.get().map(|id| *id == std::thread::current().id()).unwrap_or(false);
        if is_main && !SHOWN.swap(true, Ordering::SeqCst) {
            let text = util::wide(&format!("Minima 遇到未处理的错误，即将退出。\n\n{payload}\n\n详情已写入：\n{}", path.display()));
            let caption = util::wide("Minima 控制台");
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    caption.as_ptr(),
                    0x10,
                );
            }
        }
    }));
}

struct HeavyJob {
    id: u64,
    cmd: String,
    args: serde_json::Value,
    state: Arc<AppState>,
    emit: Emit,
}

/// 会阻塞 I/O 或启动外部进程的命令，放到独立线程池执行，避免冻结主 Worker（tick / 前台检测 / 界面操作）
fn is_heavy_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "bootstrap"
            | "health.get"
            | "processes.list"
            | "processes.reconcile"
            | "process.watch"
            | "rules.reload"
            | "rules.checkUpdate"
            | "rules.sync"
            | "startup.list"
            | "startup.toggle"
            | "startup.applyRecommended"
            | "cleanup.scan"
            | "cleanup.run"
            | "debloat.list"
            | "debloat.apply"
            | "privacy.list"
            | "privacy.set"
            | "gpu.info"
            | "gpu.setHags"
            | "gpu.setPreference"
            | "gpu.setFso"
            | "memory.info"
            | "memory.boost"
            | "network.info"
            | "network.setDns"
            | "network.testDns"
            | "network.setTweak"
            | "update.check"
            | "update.install"
            | "changes.list"
            | "changes.restore"
            | "changes.restoreAll"
            | "settings.applyRecommended"
            | "settings.update"
            | "game.enter"
            | "game.exit"
            | "game.addCustom"
            | "game.removeCustom"
            | "winupdate.pause"
            | "winupdate.resume"
    )
}

/// 会修改系统状态的命令串行执行，只读命令可并行
fn is_mutating_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "startup.toggle"
            | "startup.applyRecommended"
            | "cleanup.run"
            | "debloat.apply"
            | "privacy.set"
            | "gpu.setHags"
            | "gpu.setPreference"
            | "gpu.setFso"
            | "memory.boost"
            | "network.setDns"
            | "network.setTweak"
            | "update.install"
            | "changes.restore"
            | "changes.restoreAll"
            | "settings.applyRecommended"
            | "settings.update"
            | "game.enter"
            | "game.exit"
            | "winupdate.pause"
            | "winupdate.resume"
    )
}

#[cfg(debug_assertions)]
fn run_self_test(out_path: &str) {
    use serde_json::{json, Value};
    use crate::winreg::RegRoot;

    let mut results: Vec<Value> = Vec::new();
    let mut push = |name: &str, ok: bool, detail: String| results.push(json!({ "name": name, "ok": ok, "detail": detail }));
    let state = match AppState::new() {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::write(out_path, serde_json::to_string_pretty(&json!({ "fatal": e })).unwrap_or_default());
            return;
        }
    };
    let emit: commands::Emit = Arc::new(|_| {});
    let call = |cmd: &str, args: Value| commands::handle_command(&state, &emit, cmd, &args);
    let latest_id = || state.db.list_changes(1).first().map(|c| c.id).unwrap_or(0);

    // 1. 系统能力
    push(
        "capabilities",
        state.caps.total_ram_gb > 1.0 && state.caps.os_build > 0,
        format!("ram={:.1}GB build={} admin={} thermal={} nvidia={}", state.caps.total_ram_gb, state.caps.os_build, crate::util::is_admin(), state.caps.supports_thermal, state.caps.supports_nvidia_smi),
    );

    // 2. 进程列表（先触发一次缓存刷新，与真实启动流程一致）
    let _ = call("processes.reconcile", json!({}));
    match call("processes.list", json!({})) {
        Ok(v) => {
            let n = v["items"].as_array().map(|a| a.len()).unwrap_or(0);
            push("processes.list", n > 10, format!("processes={n}"));
        }
        Err(e) => push("processes.list", false, e),
    }

    // 3. 启动项列表 + 禁用/启用测试项
    let run_key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let _ = crate::winreg::delete_value(RegRoot::HKCU, run_key, "MinimaSmokeTest");
    let _ = crate::winreg::delete_value(RegRoot::HKCU, run_key, "MinimaDisabled__MinimaSmokeTest");
    let set_res = crate::winreg::set_string(RegRoot::HKCU, run_key, "MinimaSmokeTest", "notepad.exe");
    let read_back = crate::winreg::get_string(RegRoot::HKCU, run_key, "MinimaSmokeTest");
    match call("startup.list", json!({})) {
        Ok(v) => {
            let items = v["items"].as_array().cloned().unwrap_or_default();
            let test_item = items.iter().find(|i| i["name"].as_str() == Some("MinimaSmokeTest")).cloned();
            let similar: Vec<String> = items.iter().filter(|i| i["name"].as_str().unwrap_or("").contains("Minima") || i["id"].as_str().unwrap_or("").contains("MinimaSmoke")).map(|i| format!("{}|{}|{}", i["name"], i["kind"], i["id"])).collect();
            let run_names: Vec<String> = crate::winreg::enum_values(RegRoot::HKCU, run_key).into_iter().map(|(n, _)| n).collect();
            let run_items: Vec<String> = items.iter().filter(|i| i["kind"].as_str() == Some("run")).take(8).map(|i| i["name"].as_str().unwrap_or("").to_string()).collect();
            push("startup.list", items.len() > 20, format!("items={} testFound={} set={:?} read={:?} similar={:?} runNames={:?} runItems={:?}", items.len(), test_item.is_some(), set_res, read_back, similar, run_names, run_items));
            if let Some(item) = test_item {
                let id = item["id"].as_str().unwrap_or("").to_string();
                let r1 = call("startup.toggle", json!({ "id": id, "enabled": false }));
                let disabled_ok = crate::winreg::get_string(RegRoot::HKCU, run_key, "MinimaDisabled__MinimaSmokeTest").is_some();
                let r2 = call("startup.toggle", json!({ "id": id, "enabled": true }));
                let enabled_ok = crate::winreg::get_string(RegRoot::HKCU, run_key, "MinimaSmokeTest").is_some();
                push("startup.toggle", r1.is_ok() && disabled_ok && r2.is_ok() && enabled_ok, format!("disable={:?} disabledValue={disabled_ok} enable={:?} enabledValue={enabled_ok}", r1.err(), r2.err()));
            } else {
                push("startup.toggle", false, "未找到 MinimaSmokeTest".into());
            }
        }
        Err(e) => push("startup.list", false, e),
    }
    let _ = crate::winreg::delete_value(RegRoot::HKCU, run_key, "MinimaSmokeTest");
    let _ = crate::winreg::delete_value(RegRoot::HKCU, run_key, "MinimaDisabled__MinimaSmokeTest");

    // 4. 隐私项：选一个当前未启用的项开启，再通过更改还原恢复原状
    match call("privacy.list", json!({})) {
        Ok(v) => {
            let items = v["items"].as_array().cloned().unwrap_or_default();
            let target = items.iter().find(|i| i["supported"].as_bool() == Some(true) && i["active"].as_bool() == Some(false)).cloned();
            push("privacy.list", items.len() >= 5, format!("items={} inactiveFound={}", items.len(), target.is_some()));
            if let Some(item) = target {
                let id = item["id"].as_str().unwrap_or("").to_string();
                let was_active = item["active"].as_bool().unwrap_or(false);
                let before = latest_id();
                let r = call("privacy.set", json!({ "id": id, "active": true }));
                let mid = call("privacy.list", json!({})).ok().and_then(|x| x["items"].as_array().cloned()).and_then(|arr| arr.into_iter().find(|i| i["id"].as_str() == Some(id.as_str()))).and_then(|i| i["active"].as_bool());
                let new_changes: Vec<i64> = state.db.list_changes(200).into_iter().filter(|c| c.id > before).map(|c| c.id).collect();
                let mut restore_ok = true;
                let mut errs = Vec::new();
                for cid in &new_changes {
                    if let Err(e) = call("changes.restore", json!({ "id": *cid })) {
                        restore_ok = false;
                        errs.push(e);
                    }
                }
                let after = call("privacy.list", json!({})).ok().and_then(|x| x["items"].as_array().cloned()).and_then(|arr| arr.into_iter().find(|i| i["id"].as_str() == Some(id.as_str()))).and_then(|i| i["active"].as_bool());
                push("privacy.set+restore", r.is_ok() && mid == Some(true) && restore_ok && after == Some(was_active), format!("id={id} set={:?} mid={mid:?} restored={after:?} changes={} errs={errs:?}", r.err(), new_changes.len()));
            }
        }
        Err(e) => push("privacy.list", false, e),
    }

    // 5. 预装应用列表 + 后台禁用/恢复（选择非关键且当前未禁用的应用）
    match call("debloat.list", json!({ "force": false })) {
        Ok(v) => {
            let apps = v["apps"].as_array().cloned().unwrap_or_default();
            let app = apps.iter().find(|a| {
                a["critical"].as_bool() == Some(false)
                    && a["backgroundDisabled"].as_bool().unwrap_or_else(|| a["background_disabled"].as_bool().unwrap_or(false)) == false
            }).cloned();
            push("debloat.list", apps.len() > 5, format!("apps={} candidate={}", apps.len(), app.as_ref().map(|a| a["name"].as_str().unwrap_or("").to_string()).unwrap_or_default()));
            if let Some(a) = app {
                let payload = |act: &str| json!({ "actions": [{ "fullName": a["fullName"], "name": a["name"], "family": a["family"], "action": act }] });
                let r1 = call("debloat.apply", payload("disable"));
                let ok1 = r1.as_ref().ok().and_then(|x| x["results"][0]["ok"].as_bool()).unwrap_or(false);
                let r2 = call("debloat.apply", payload("enable"));
                let ok2 = r2.as_ref().ok().and_then(|x| x["results"][0]["ok"].as_bool()).unwrap_or(false);
                push("debloat.apply disable+enable", ok1 && ok2, format!("app={} disableOk={ok1} enableOk={ok2} r1={:?} r2={:?}", a["name"], r1.err(), r2.err()));
            }
        }
        Err(e) => push("debloat.list", false, e),
    }

    // 6. DNS：写入腾讯预设后核对结果，再按备份记录还原并比对原 DNS
    match call("network.info", json!({})) {
        Ok(before_info) => {
            let orig4 = before_info["dns"].clone();
            let orig6 = before_info["dns6"].clone();
            let before = latest_id();
            let r = call("network.setDns", json!({ "preset": "dnspod" }));
            let mid = call("network.info", json!({})).unwrap_or(Value::Null);
            let changed = mid["dns"] != orig4 || mid["dns6"] != orig6;
            let ids: Vec<i64> = state.db.list_changes(50).into_iter().filter(|c| c.id > before && c.kind == "dns").map(|c| c.id).collect();
            let mut restore_ok = true;
            let mut errs = Vec::new();
            for cid in &ids {
                if let Err(e) = call("changes.restore", json!({ "id": cid })) {
                    restore_ok = false;
                    errs.push(e);
                }
            }
            let after_info = call("network.info", json!({})).unwrap_or(Value::Null);
            let restored = after_info["dns"] == orig4 && after_info["dns6"] == orig6;
            push("network.setDns+restore", r.is_ok() && changed && restore_ok && restored, format!("set={:?} changed={changed} orig4={orig4} mid4={} after4={} changes={} restored={restored} errs={errs:?}", r.err(), mid["dns"], after_info["dns"], ids.len()));
        }
        Err(e) => push("network.info", false, e),
    }

    // 7. DNS 测速
    match call("network.testDns", json!({})) {
        Ok(v) => {
            let n = v["results"].as_array().map(|a| a.len()).unwrap_or(0);
            push("network.testDns", n > 0, format!("results={n}"));
        }
        Err(e) => push("network.testDns", false, e),
    }

    // 8. 清理：扫描 + 缩略图缓存清理
    match call("cleanup.scan", json!({})) {
        Ok(v) => {
            let n = v["categories"].as_array().map(|a| a.len()).unwrap_or(0);
            let r = call("cleanup.run", json!({ "ids": ["thumbCache"] }));
            let ok = r.as_ref().map(|x| x["deletedFiles"].is_number() || x["deleted_files"].is_number()).unwrap_or(false);
            push("cleanup.scan+run", n >= 5 && ok, format!("categories={n} run={:?}", r));
        }
        Err(e) => push("cleanup.scan", false, e),
    }

    // 9. 内存信息与工作集回收
    match call("memory.info", json!({})) {
        Ok(v) => {
            let total = v["totalGb"].as_f64().unwrap_or(0.0);
            let r = call("memory.boost", json!({ "trimWorkingSets": true, "purgeStandby": false }));
            let boost_ok = match &r {
                Ok(_) => true,
                Err(e) => e.contains("没有可优化"),
            };
            push("memory.info+boost", total > 0.0 && boost_ok, format!("totalGb={total} boost={:?}", r));
        }
        Err(e) => push("memory.info", false, e),
    }

    // 10. 悬浮窗：开启后检测窗口句柄，再恢复原开关状态
    let orig_overlay = state.settings_snapshot().overlay.enabled;
    let r_on = call("overlay.set", json!({ "enabled": true }));
    std::thread::sleep(Duration::from_millis(800));
    let hwnd = unsafe {
        let cls = util::wide("MinimaOverlayWindow");
        windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(cls.as_ptr(), std::ptr::null())
    };
    let r_off = call("overlay.set", json!({ "enabled": orig_overlay }));
    state.overlay.stop();
    std::thread::sleep(Duration::from_millis(300));
    push("overlay.set", r_on.is_ok() && r_off.is_ok() && !hwnd.is_null(), format!("enabled={} hwnd={:?} r_on={:?} r_off={:?}", orig_overlay, hwnd, r_on.err(), r_off.err()));

    // 11. GPU 信息 + GPU 偏好 / 全屏优化合并与还原
    match call("gpu.info", json!({})) {
        Ok(v) => {
            let n = v["adapters"].as_array().map(|a| a.len()).unwrap_or(0);
            push("gpu.info", n > 0, format!("adapters={n}"));
        }
        Err(e) => push("gpu.info", false, e),
    }
    let fake_exe = "C:\\MinimaSmoke\\demo.exe";
    let gpu_key = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
    let layers_key = "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers";
    let _ = crate::winreg::delete_value(RegRoot::HKCU, gpu_key, fake_exe);
    let _ = crate::winreg::delete_value(RegRoot::HKCU, layers_key, fake_exe);
    let before = latest_id();
    let r1 = call("gpu.setPreference", json!({ "exe": fake_exe, "mode": "high" }));
    let v1 = crate::winreg::get_string(RegRoot::HKCU, gpu_key, fake_exe).unwrap_or_default();
    let r2 = call("gpu.setPreference", json!({ "exe": fake_exe, "mode": "power" }));
    let v2 = crate::winreg::get_string(RegRoot::HKCU, gpu_key, fake_exe).unwrap_or_default();
    let r3 = call("gpu.setFso", json!({ "exe": fake_exe, "disabled": true }));
    let v3 = crate::winreg::get_string(RegRoot::HKCU, layers_key, fake_exe).unwrap_or_default();
    let ids: Vec<i64> = state.db.list_changes(50).into_iter().filter(|c| c.id > before).map(|c| c.id).collect();
    let mut restore_ok = true;
    for cid in ids {
        if call("changes.restore", json!({ "id": cid })).is_err() {
            restore_ok = false;
        }
    }
    let _ = crate::winreg::delete_value(RegRoot::HKCU, gpu_key, fake_exe);
    let _ = crate::winreg::delete_value(RegRoot::HKCU, layers_key, fake_exe);
    push("gpu.pref+fso+restore", r1.is_ok() && r2.is_ok() && r3.is_ok() && v1.contains("GpuPreference=2;") && v2.contains("GpuPreference=1;") && v3.contains("DISABLEDXMAXIMIZEDWINDOWEDMODE") && restore_ok, format!("high={v1:?} power={v2:?} fso={v3:?} restore_ok={restore_ok}"));

    // 12. 游戏模式进入/退出并核对电源方案与 GPU 偏好恢复
    let plan_before = crate::game::get_active_power_plan().guid;
    let notepad_exe = "C:\\Windows\\System32\\notepad.exe";
    let np_gpu_before = crate::winreg::get_string(RegRoot::HKCU, gpu_key, notepad_exe);
    let r_enter = call("game.enter", json!({ "exe": notepad_exe, "name": "MinimaSmokeNotepad" }));
    std::thread::sleep(Duration::from_millis(500));
    let r_exit = call("game.exit", json!({}));
    std::thread::sleep(Duration::from_millis(600));
    let plan_after = crate::game::get_active_power_plan().guid;
    let np_gpu_after = crate::winreg::get_string(RegRoot::HKCU, gpu_key, notepad_exe);
    push("game.enter+exit", r_enter.is_ok() && r_exit.is_ok() && plan_before == plan_after && np_gpu_before == np_gpu_after, format!("enter={:?} exit={:?} plan_before={} plan_after={} gpu_before={:?} gpu_after={:?}", r_enter.err(), r_exit.err(), plan_before, plan_after, np_gpu_before, np_gpu_after));

    // 13. 更新检查（仅检查不下载）
    match call("update.check", json!({})) {
        Ok(v) => push("update.check", true, format!("current={} latest={} hasUpdate={}", v["currentVersion"], v["latest"]["version"], v["hasUpdate"])),
        Err(e) => push("update.check", false, e),
    }

    let report = json!({ "timestamp": util::now_ms(), "admin": crate::util::is_admin(), "results": results });
    let _ = std::fs::write(out_path, serde_json::to_string_pretty(&report).unwrap_or_default());
}

fn main() {
    // 从 DLL 搜索路径中移除当前工作目录，收紧依赖加载
    unsafe {
        let empty = util::wide("");
        windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW(empty.as_ptr());
    }
    install_panic_hook();
    let health_file = std::env::args().find_map(|a| a.strip_prefix("--update-health=").map(|s| s.trim_matches('"').to_string()));
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::args().skip(1).find_map(|a| a.strip_prefix("--self-test=").map(|s| s.to_string())) {
        run_self_test(&path);
        return;
    }
    if activate_existing_instance() {
        return;
    }

    let state = match AppState::new() {
        Ok(s) => s,
        Err(e) => {
            show_startup_error(&format!("初始化应用数据失败（可能数据目录被占用或损坏）：\n{e}"));
            return;
        }
    };

    let mut el_builder = EventLoopBuilder::<AppEvent>::with_user_event();
    let event_loop = el_builder.build();
    let proxy = event_loop.create_proxy();

    // 按主屏尺寸与 DPI 动态计算默认/最小窗口尺寸，兼容 1366×768 与高缩放小屏
    let (mut init_w, mut init_h, mut min_w, mut min_h) = (1440.0f64, 900.0f64, 1180.0f64, 740.0f64);
    if let Some(monitor) = event_loop.primary_monitor() {
        let sf = monitor.scale_factor().max(1.0);
        let lw = monitor.size().width as f64 / sf;
        let lh = monitor.size().height as f64 / sf;
        if lw > 0.0 {
            if lw < init_w + 40.0 {
                init_w = (lw * 0.92).max(960.0);
            }
            min_w = min_w.min((lw * 0.82).max(900.0));
        }
        if lh > 0.0 {
            if lh < init_h + 80.0 {
                init_h = (lh * 0.88).max(620.0);
            }
            min_h = min_h.min((lh * 0.78).max(600.0));
        }
    }

    let mut wb = WindowBuilder::new()
        .with_title("Minima 控制台")
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_min_inner_size(LogicalSize::new(min_w, min_h))
        .with_theme(Some(Theme::Dark))
        .with_resizable(true);
    if let Some(icon) = make_icon() {
        wb = wb.with_window_icon(Some(icon));
    }
    let window = match wb.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            show_startup_error(&format!("无法创建主窗口：{e}"));
            return;
        }
    };
    dark_titlebar(&window);
    if let Some(monitor) = window.primary_monitor() {
        let ms = monitor.size();
        let ws = window.outer_size();
        if ms.width > ws.width && ms.height > ws.height {
            window.set_outer_position(tao::dpi::PhysicalPosition::new(((ms.width - ws.width) / 2) as i32, ((ms.height - ws.height) / 2) as i32));
        }
    }

    // 主线程事件代理 -> Worker 通道
    let (worker_tx, worker_rx): (Sender<WorkerMsg>, Receiver<WorkerMsg>) = mpsc::channel();

    // 统一的事件发送器（Worker 与 I/O 线程池共用）
    let emit: Emit = {
        let p = proxy.clone();
        Arc::new(move |ev: AppEvent| {
            let _ = p.send_event(ev);
        })
    };

    // 轻量命令与场景评估在 Worker 串行处理；重 I/O 命令进入独立线程池，避免阻塞 tick 与界面操作
    let (heavy_tx, heavy_rx) = mpsc::channel::<HeavyJob>();
    let heavy_rx = Arc::new(Mutex::new(heavy_rx));
    let io_lock = Arc::new(Mutex::new(()));
    for i in 0..4 {
        let rx = heavy_rx.clone();
        let lock = io_lock.clone();
        std::thread::Builder::new()
            .name(format!("minima-io-{i}"))
            .spawn(move || loop {
                let job = {
                    let guard = match rx.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    match guard.recv() {
                        Ok(j) => j,
                        Err(_) => break,
                    }
                };
                let _serial = if is_mutating_command(&job.cmd) {
                    Some(lock.lock().unwrap_or_else(|e| e.into_inner()))
                } else {
                    None
                };
                // 单条命令 panic 不应带走整个进程，转为错误返回给前端
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    commands::handle_command(&job.state, &job.emit, &job.cmd, &job.args)
                }));
                match outcome {
                    Ok(Ok(data)) => (job.emit)(AppEvent::Eval(events::js_resolve(job.id, true, &data))),
                    Ok(Err(e)) => (job.emit)(AppEvent::Eval(events::js_resolve(job.id, false, &serde_json::json!({ "message": e })))),
                    Err(_) => (job.emit)(AppEvent::Eval(events::js_resolve(job.id, false, &serde_json::json!({ "message": "后台任务发生内部异常，已中止该操作" })))),
                }
            })
            .ok();
    }

    {
        let state = state.clone();
        let emit = emit.clone();
        let heavy_tx = heavy_tx.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("minima-worker".into())
            .spawn(move || {
                commands::on_startup(&state, &emit);
                while let Ok(msg) = worker_rx.recv() {
                    match msg {
                        WorkerMsg::Action(action) => {
                            commands::on_action(&state, &emit, &action);
                        }
                        WorkerMsg::Ipc(body) => {
                            let parsed: serde_json::Value = match serde_json::from_str(&body) {
                                Ok(v) => v,
                                Err(_) => continue,
                            };
                            let id = parsed.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                            let cmd = parsed.get("cmd").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let args = parsed.get("args").cloned().unwrap_or_else(|| serde_json::json!({}));
                            if is_heavy_command(&cmd) {
                                let _ = heavy_tx.send(HeavyJob { id, cmd, args, state: state.clone(), emit: emit.clone() });
                                continue;
                            }
                            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                commands::handle_command(&state, &emit, &cmd, &args)
                            }));
                            match outcome {
                                Ok(Ok(data)) => emit(AppEvent::Eval(events::js_resolve(id, true, &data))),
                                Ok(Err(e)) => emit(AppEvent::Eval(events::js_resolve(id, false, &serde_json::json!({ "message": e })))),
                                Err(_) => emit(AppEvent::Eval(events::js_resolve(id, false, &serde_json::json!({ "message": "命令执行发生内部异常" })))),
                            }
                        }
                    }
                    if state.is_shutting_down() {
                        break;
                    }
                }
            })
        {
            show_startup_error(&format!("无法启动后台工作线程：{e}"));
            return;
        }
    }

    // 指标线程（1 秒采样，不扫描进程列表）
    {
        let state = state.clone();
        let proxy = proxy.clone();
        let send = Arc::new(move |ev: AppEvent| {
            let _ = proxy.send_event(ev);
        });
        metrics::start_metrics_thread(state, send);
    }
    // 前台窗口事件监听
    {
        let state = state.clone();
        let proxy = proxy.clone();
        let send = Arc::new(move |ev: AppEvent| {
            let _ = proxy.send_event(ev);
        });
        processes::start_foreground_watcher(state, send);
    }
    // 1 秒调度器：仅发送 tick，实际检查全部基于到期时间
    {
        let state = state.clone();
        let proxy = proxy.clone();
        std::thread::Builder::new()
            .name("minima-scheduler".into())
            .spawn(move || {
                let mut hidden_ticks = 0u32;
                loop {
                    std::thread::sleep(Duration::from_millis(1000));
                    if state.shutting_down.load(Ordering::Relaxed) {
                        break;
                    }
                    if crate::tray::is_main_visible() {
                        hidden_ticks = 0;
                    } else {
                        hidden_ticks = hidden_ticks.saturating_add(1);
                        // 隐藏约 2 秒后回收自身工作集，之后每 5 分钟复检一次
                        if hidden_ticks == 2 || (hidden_ticks > 2 && hidden_ticks % 300 == 0) {
                            trim_own_working_set();
                        }
                    }
                    let _ = proxy.send_event(AppEvent::Action("tick".into()));
                }
            })
            .ok();
    }

    // WebView2
    let mut web_context = WebContext::new(Some(util::app_data_dir().join("webview")));
    let ipc_proxy = proxy.clone();
    let webview = match WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url("http://app.localhost/index.html")
        .with_custom_protocol("app".into(), move |_id, req| serve_asset(req))
        // 仅允许导航到内置应用源，阻止被导航到外部页面
        .with_navigation_handler(|url| url == APP_ORIGIN || url.starts_with("http://app.localhost/"))
        .with_ipc_handler(move |req: Request<String>| {
            // 校验 IPC 来源必须是内置页面源，丢弃来自其他源或异常大小的消息
            let uri = req.uri();
            let from_app = uri.scheme_str() == Some("http") && uri.host() == Some("app.localhost") && uri.port().is_none();
            if from_app && req.body().len() <= 2 * 1024 * 1024 {
                let _ = ipc_proxy.send_event(AppEvent::Ipc(req.body().clone()));
            }
        })
        .with_theme(wry::Theme::Dark)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(cfg!(debug_assertions))
        .with_background_color((9, 7, 16, 255))
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
    {
        Ok(w) => w,
        Err(e) => {
            show_startup_error(&format!(
                "无法创建 WebView2 界面：{e}\n\n请确认系统已安装 Microsoft Edge WebView2 Runtime，且安装目录下存在 WebView2Loader.dll。"
            ));
            return;
        }
    };
    // 通知更新脚本：新版本界面已成功初始化；若长时间未写入，脚本会自动回滚到上一版本
    if let Some(path) = &health_file {
        let _ = std::fs::write(path, "ok");
    }

    let state_for_loop = state.clone();
    let worker_tx_for_loop = worker_tx.clone();
    tray::init(window.hwnd() as isize);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(AppEvent::Eval(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(AppEvent::Ipc(body)) => {
                let _ = worker_tx_for_loop.send(WorkerMsg::Ipc(body));
            }
            Event::UserEvent(AppEvent::Action(action)) => {
                let _ = worker_tx_for_loop.send(WorkerMsg::Action(action));
            }
            Event::UserEvent(AppEvent::Quit) => {
                state_for_loop.shutting_down.store(true, Ordering::SeqCst);
                crate::game::restore_power_plan_on_shutdown(&state_for_loop);
                state_for_loop.overlay.stop();
                tray::destroy();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if tray::exit_requested() {
                    state_for_loop.shutting_down.store(true, Ordering::SeqCst);
                    crate::game::restore_power_plan_on_shutdown(&state_for_loop);
                    state_for_loop.overlay.stop();
                    tray::destroy();
                    *control_flow = ControlFlow::Exit;
                } else {
                    // 点击窗口关闭按钮：静默隐藏到系统托盘，后台继续运行
                    // 直接使用 Win32 ShowWindow，避免 tao 内部可见状态与托盘唤醒不同步导致无法再次隐藏
                    tray::hide_main();
                }
            }
            _ => {}
        }
    });
}
