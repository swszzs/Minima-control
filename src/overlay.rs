//! 桌面悬浮窗。
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW, GetStockObject,
    InvalidateRect, MonitorFromWindow, Rectangle, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, UpdateWindow,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_SEMIBOLD, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, MSG, SPI_GETWORKAREA, WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, LWA_ALPHA,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM};

use crate::core::OverlayConfig;
use crate::metrics::MetricsSnapshot;
use crate::util::wide;

const WM_APP_REFRESH: u32 = WM_APP + 1;
const WM_APP_APPLY: u32 = WM_APP + 2;
const WM_APP_STOP: u32 = WM_APP + 3;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;

/// 悬浮窗 GDI 对象缓存：字体/画笔/画刷按 DPI 创建一次并复用，避免每次重绘都创建与销毁
struct GdiCache {
    scale: f32,
    label_font: HGDIOBJ,
    value_font: HGDIOBJ,
    unit_font: HGDIOBJ,
    pen: HGDIOBJ,
    brushes: std::collections::HashMap<u32, HGDIOBJ>,
}

// GDI 句柄只在悬浮窗线程内使用，通过互斥锁保护，跨线程持有是安全的
unsafe impl Send for GdiCache {}

impl GdiCache {
    fn new(scale: f32) -> Self {
        unsafe {
            let label_font = CreateFontW(
                -(10.0 * scale) as i32, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, FF_DONTCARE as u32, wide("Microsoft YaHei UI").as_ptr(),
            ) as HGDIOBJ;
            let value_font = CreateFontW(
                -(18.0 * scale) as i32, 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, FF_DONTCARE as u32, wide("Bahnschrift").as_ptr(),
            ) as HGDIOBJ;
            let unit_font = CreateFontW(
                -(10.0 * scale) as i32, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, FF_DONTCARE as u32, wide("Bahnschrift").as_ptr(),
            ) as HGDIOBJ;
            let pen = CreatePen(0, 1, hex(0x2a2f5a)) as HGDIOBJ;
            GdiCache { scale, label_font, value_font, unit_font, pen, brushes: std::collections::HashMap::new() }
        }
    }

    fn brush(&mut self, rgb: u32) -> HGDIOBJ {
        if let Some(h) = self.brushes.get(&rgb) {
            return *h;
        }
        let h = unsafe { CreateSolidBrush(hex(rgb)) as HGDIOBJ };
        self.brushes.insert(rgb, h);
        h
    }
}

impl Drop for GdiCache {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.label_font);
            DeleteObject(self.value_font);
            DeleteObject(self.unit_font);
            DeleteObject(self.pen);
            for (_, h) in self.brushes.drain() {
                DeleteObject(h);
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct OverlayData {
    cpu: f32,
    gpu: f32,
    ram: f32,
    temp: Option<f32>,
    gpu_power: Option<f32>,
    cpu_power: Option<f32>,
    net_down: f32,
    net_up: f32,
    net_loss: Option<f32>,
    net_ping: Option<f32>,
    disk_r: f32,
    disk_w: f32,
    fps: Option<f32>,
    battery: Option<f32>,
    ac: bool,
    ts: u64,
}

pub struct OverlayShared {
    hwnd: AtomicIsize,
    started: AtomicBool,
    data: Mutex<OverlayData>,
    config: Mutex<OverlayConfig>,
    gdi: Mutex<Option<GdiCache>>,
}

static OVERLAY: OnceLock<Arc<OverlayShared>> = OnceLock::new();

fn hex(rgb: u32) -> u32 {
    // COLORREF 为 0x00BBGGRR
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    (b << 16) | (g << 8) | r
}

impl OverlayShared {
    pub fn new(cfg: &OverlayConfig) -> Arc<OverlayShared> {
        let shared = Arc::new(OverlayShared {
            hwnd: AtomicIsize::new(0),
            started: AtomicBool::new(false),
            data: Mutex::new(OverlayData::default()),
            config: Mutex::new(cfg.clone()),
            gdi: Mutex::new(None),
        });
        let _ = OVERLAY.set(shared.clone());
        shared
    }

    pub fn update(&self, m: &MetricsSnapshot, cfg: &OverlayConfig) {
        if let Ok(mut d) = self.data.lock() {
            d.cpu = m.cpu_usage;
            d.gpu = m.gpu_usage;
            d.ram = m.mem_percent;
            d.temp = m.temp_c;
            d.gpu_power = m.gpu_power_w;
            d.cpu_power = m.cpu_power_w;
            d.net_down = m.net_down_kbps;
            d.net_up = m.net_up_kbps;
            d.net_loss = m.net_loss_pct;
            d.net_ping = m.net_ping_ms;
            d.disk_r = m.disk_read_mbps;
            d.disk_w = m.disk_write_mbps;
            d.fps = m.fps;
            d.battery = m.battery_percent;
            d.ac = m.ac_online;
            d.ts = m.ts;
        }
        if let Ok(mut c) = self.config.lock() {
            *c = cfg.clone();
        }
        if !cfg.enabled {
            return;
        }
        self.ensure_started();
        let h = self.hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                PostMessageW(h as HWND, WM_APP_REFRESH, 0, 0);
            }
        }
    }

    pub fn apply(&self, cfg: &OverlayConfig) {
        if let Ok(mut c) = self.config.lock() {
            *c = cfg.clone();
        }
        if cfg.enabled {
            self.ensure_started();
        }
        let h = self.hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                PostMessageW(h as HWND, WM_APP_APPLY, 0, 0);
            }
        }
    }

    pub fn stop(&self) {
        let h = self.hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                // 发送专用停止消息销毁窗口并退出消息循环，而不是仅隐藏窗口
                PostMessageW(h as HWND, WM_APP_STOP, 0, 0);
            }
        }
    }

    fn ensure_started(&self) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        if std::thread::Builder::new()
            .name("minima-overlay".into())
            .spawn(|| unsafe { overlay_loop() })
            .is_err()
        {
            self.started.store(false, Ordering::SeqCst);
        }
    }
}

/// 按前台窗口所在显示器动态获取 DPI，支持多屏不同缩放比
fn target_dpi(hwnd: HWND) -> i32 {
    unsafe {
        let fg = GetForegroundWindow();
        let dpi = if !fg.is_null() { GetDpiForWindow(fg) } else { GetDpiForWindow(hwnd) };
        if dpi > 0 {
            dpi as i32
        } else {
            96
        }
    }
}

struct Layout {
    w: i32,
    h: i32,
    scale: f32,
    metrics: Vec<String>,
}

fn compute_layout(cfg: &OverlayConfig, dpi: i32) -> Layout {
    let scale = dpi as f32 / 96.0;
    let metrics = if cfg.metrics.is_empty() { vec!["cpu".into(), "gpu".into(), "ram".into()] } else { cfg.metrics.clone() };
    let w = ((8.0 + metrics.len() as f32 * 64.0 + 4.0) * scale).round() as i32;
    let h = (46.0 * scale).round() as i32;
    Layout { w: w.max((90.0 * scale) as i32), h, scale, metrics }
}

unsafe fn place_window(hwnd: HWND, layout: &Layout, position: &str) {
    // 优先跟随前台窗口所在显示器的可用工作区，避免多屏/主副屏切换时贴在错误的屏幕或任务栏下
    let fg = GetForegroundWindow();
    let anchor = if !fg.is_null() { fg } else { hwnd };
    let mon = MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST);
    let mut work: RECT = std::mem::zeroed();
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let got_monitor = !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0;
    if got_monitor {
        work = mi.rcWork;
    } else {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
    }
    let margin = (12.0 * layout.scale) as i32;
    let x = if position.contains("left") { work.left + margin } else { work.right - layout.w - margin };
    let y = if position.contains("bottom") { work.bottom - layout.h - margin } else { work.top + margin };
    let hwnd_topmost = -1isize as HWND;
    SetWindowPos(hwnd, hwnd_topmost, x, y, layout.w, layout.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let rgn = CreateRoundRectRgn(0, 0, layout.w + 1, layout.h + 1, (9.0 * layout.scale) as i32, (9.0 * layout.scale) as i32);
    SetWindowRgn(hwnd, rgn, 1);
}

unsafe fn apply_overlay_config(hwnd: HWND, shared: &OverlayShared, dpi: Option<i32>) {
    let cfg = shared.config.lock().map(|c| c.clone()).unwrap_or_default();
    if !cfg.enabled {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }
    let dpi = dpi.unwrap_or_else(|| target_dpi(hwnd));
    let layout = compute_layout(&cfg, dpi);
    place_window(hwnd, &layout, &cfg.position);
    let alpha = (cfg.opacity.clamp(0.3, 1.0) * 255.0) as u8;
    SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = InvalidateRect(hwnd, std::ptr::null(), 0);
}

fn draw_metric(hdc: HDC, rect: &RECT, label: &str, value: &str, unit: &str, frac: Option<f32>, accent: u32, scale: f32, g: &mut GdiCache) {
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        // 标签
        let old = SelectObject(hdc, g.label_font);
        SetTextColor(hdc, hex(0xa7a0c4));
        let mut r_label = *rect;
        r_label.top += (3.0 * scale) as i32;
        r_label.bottom = r_label.top + (11.0 * scale) as i32;
        DrawTextW(hdc, wide(label).as_ptr(), -1, &mut r_label, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        // 数值（先用数值字体精确测量宽度，避免单位与数字重叠）
        SelectObject(hdc, g.value_font);
        let value_w = if unit.is_empty() { 0 } else { measure_text(hdc, value, 18.0 * scale) };
        SetTextColor(hdc, hex(0xf7f5ff));
        let mut r_val = *rect;
        r_val.top += (10.0 * scale) as i32;
        r_val.bottom -= (6.0 * scale) as i32;
        DrawTextW(hdc, wide(value).as_ptr(), -1, &mut r_val, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        // 单位
        if !unit.is_empty() {
            SelectObject(hdc, g.unit_font);
            SetTextColor(hdc, hex(0xb3abd0));
            let mut r_unit = *rect;
            r_unit.top += (16.0 * scale) as i32;
            r_unit.bottom -= (7.0 * scale) as i32;
            r_unit.left += value_w + (2.0 * scale) as i32;
            DrawTextW(hdc, wide(unit).as_ptr(), -1, &mut r_unit, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        // 进度条
        if let Some(f) = frac {
            let bar = RECT {
                left: rect.left,
                top: rect.bottom - (4.0 * scale) as i32,
                right: rect.right,
                bottom: rect.bottom - (2.0 * scale) as i32,
            };
            let bg = g.brush(0x1d2244);
            FillRect(hdc, &bar, bg);
            let fill = RECT { right: bar.left + ((bar.right - bar.left) as f32 * f.clamp(0.0, 1.0)) as i32, ..bar };
            if fill.right > fill.left {
                let br = g.brush(accent);
                FillRect(hdc, &fill, br);
            }
        }
        SelectObject(hdc, old);
    }
}

unsafe fn measure_text(hdc: HDC, text: &str, _px: f32) -> i32 {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    DrawTextW(hdc, wide(text).as_ptr(), -1, &mut r, DT_LEFT | DT_SINGLELINE | DT_NOPREFIX | 0x00000400 /* DT_CALCRECT */);
    r.right
}

fn paint(hwnd: HWND, shared: &OverlayShared) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let cfg = shared.config.lock().map(|c| c.clone()).unwrap_or_default();
        let dpi = target_dpi(hwnd);
        let layout = compute_layout(&cfg, dpi);
        let data = shared.data.lock().map(|d| d.clone()).unwrap_or_default();
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, layout.w, layout.h);
        let old_bmp = SelectObject(mem, bmp as HGDIOBJ);

        // 复用按 DPI 缓存的 GDI 对象，DPI 变化时重建并释放旧对象
        let mut gdi_guard = shared.gdi.lock().unwrap_or_else(|e| e.into_inner());
        let need_new = gdi_guard.as_ref().map_or(true, |g| (g.scale - layout.scale).abs() > 0.01);
        if need_new {
            *gdi_guard = Some(GdiCache::new(layout.scale));
        }
        let g = gdi_guard.as_mut().expect("GDI cache");

        let full = RECT { left: 0, top: 0, right: layout.w, bottom: layout.h };
        FillRect(mem, &full, g.brush(0x0a0d1c));

        // 左侧渐变强调条（电光紫 -> 霓虹粉）
        let bar_top = RECT { left: 0, top: 0, right: (3.0 * layout.scale) as i32, bottom: (layout.h as f32 * 0.55) as i32 };
        FillRect(mem, &bar_top, g.brush(0x8b7bff));
        let bar_bot = RECT { left: 0, top: bar_top.bottom, right: (3.0 * layout.scale) as i32, bottom: layout.h };
        FillRect(mem, &bar_bot, g.brush(0xff4fd8));

        // 边框
        let old_pen = SelectObject(mem, g.pen);
        let old_brush = SelectObject(mem, GetStockObject(5 /* NULL_BRUSH */) as HGDIOBJ);
        Rectangle(mem, 0, 0, layout.w, layout.h);
        SelectObject(mem, old_pen);
        SelectObject(mem, old_brush);

        // 指标列（无标题文字，保持悬浮窗紧凑）
        let left0 = (8.0 * layout.scale) as i32;
        let top0 = (3.0 * layout.scale) as i32;
        let col_w = ((layout.w - left0 - (3.0 * layout.scale) as i32) as f32 / layout.metrics.len() as f32).round() as i32;
        let mut local_time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut local_time);
        for (i, m) in layout.metrics.iter().enumerate() {
            let x = left0 + i as i32 * col_w;
            let rect = RECT { left: x, top: top0, right: x + col_w - (4.0 * layout.scale) as i32, bottom: layout.h - (3.0 * layout.scale) as i32 };
            match m.as_str() {
                "cpu" => draw_metric(mem, &rect, "CPU", &format!("{:.0}", data.cpu), "%", Some(data.cpu / 100.0), 0x8b7bff, layout.scale, g),
                "gpu" => draw_metric(mem, &rect, "GPU", &format!("{:.0}", data.gpu), "%", Some(data.gpu / 100.0), 0xff4fd8, layout.scale, g),
                "ram" => draw_metric(mem, &rect, "内存", &format!("{:.0}", data.ram), "%", Some(data.ram / 100.0), 0xffa26b, layout.scale, g),
                "fps" => {
                    let (v, frac) = match data.fps {
                        Some(f) => (format!("{f:.0}"), Some(f / 144.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "FPS", &v, "", frac, 0x38bdf8, layout.scale, g)
                }
                "temp" => {
                    let (v, frac) = match data.temp {
                        Some(t) => (format!("{t:.0}"), Some(t / 100.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "温度", &v, "°C", frac, 0xff6b81, layout.scale, g)
                }
                "power" | "gpupower" => {
                    let (v, frac) = match data.gpu_power {
                        Some(p) => (format!("{p:.0}"), Some(p / 175.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "GPU功耗", &v, "W", frac, 0xffc857, layout.scale, g)
                }
                "cpupower" => {
                    let (v, frac) = match data.cpu_power {
                        Some(p) => (format!("≈{p:.0}"), Some(p / 100.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "CPU功耗≈", &v, "W", frac, 0xff9a6b, layout.scale, g)
                }
                "net" => {
                    let down = if data.net_down >= 1024.0 { format!("{:.1}", data.net_down / 1024.0) } else { format!("{:.0}", data.net_down) };
                    let unit = if data.net_down >= 1024.0 { "MB/s" } else { "KB/s" };
                    draw_metric(mem, &rect, "网络 ↓", &down, unit, None, 0x5eead4, layout.scale, g)
                }
                "loss" => {
                    let (v, frac) = match data.net_loss {
                        Some(l) => (format!("{l:.0}"), Some(l / 100.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "丢包", &v, "%", frac, 0xff6b81, layout.scale, g)
                }
                "ping" => {
                    let (v, frac) = match data.net_ping {
                        Some(p) => (format!("{p:.0}"), Some(p / 200.0)),
                        None => ("--".to_string(), None),
                    };
                    draw_metric(mem, &rect, "延迟", &v, "ms", frac, 0x38bdf8, layout.scale, g)
                }
                "disk" => {
                    let total = data.disk_r + data.disk_w;
                    let (v, u) = if total >= 1024.0 { (format!("{:.1}", total / 1024.0), "GB/s") } else { (format!("{total:.0}"), "MB/s") };
                    draw_metric(mem, &rect, "磁盘", &v, u, None, 0xb9a8ff, layout.scale, g)
                }
                "clock" => {
                    let v = format!("{:02}:{:02}", local_time.wHour, local_time.wMinute);
                    draw_metric(mem, &rect, "时间", &v, "", None, 0xe9d5ff, layout.scale, g)
                }
                _ => {}
            }
        }

        BitBlt(hdc, 0, 0, layout.w, layout.h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            if let Some(shared) = OVERLAY.get() {
                paint(hwnd, shared);
            }
            0
        }
        WM_APP_REFRESH | WM_APP_APPLY => {
            if let Some(shared) = OVERLAY.get() {
                apply_overlay_config(hwnd, shared, None);
            }
            0
        }
        WM_DPICHANGED => {
            if let Some(shared) = OVERLAY.get() {
                // DPI 变化时按新 DPI 重建字体缓存并重新布局
                let new_dpi = Some(((wparam >> 16) & 0xFFFF) as i32).filter(|d| *d > 0);
                apply_overlay_config(hwnd, shared, new_dpi);
            }
            0
        }
        WM_DISPLAYCHANGE => {
            if let Some(shared) = OVERLAY.get() {
                apply_overlay_config(hwnd, shared, None);
            }
            0
        }
        WM_APP_STOP | WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if let Some(shared) = OVERLAY.get() {
                shared.hwnd.store(0, Ordering::SeqCst);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn overlay_loop() {
    let hinstance = GetModuleHandleW(std::ptr::null());
    let class_name = wide("MinimaOverlayWindow");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    RegisterClassW(&wc);
    let title = wide("Minima Overlay");
    let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
    let hwnd = CreateWindowExW(
        ex,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        420,
        72,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        hinstance,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        if let Some(shared) = OVERLAY.get() {
            shared.started.store(false, Ordering::SeqCst);
        }
        return;
    }
    if let Some(shared) = OVERLAY.get() {
        shared.hwnd.store(hwnd as isize, Ordering::SeqCst);
        let cfg = shared.config.lock().map(|c| c.clone()).unwrap_or_default();
        let dpi = target_dpi(hwnd);
        let layout = compute_layout(&cfg, dpi);
        let alpha = (cfg.opacity.clamp(0.3, 1.0) * 255.0) as u8;
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        if cfg.enabled {
            place_window(hwnd, &layout, &cfg.position);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(hwnd, std::ptr::null(), 0);
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
        UpdateWindow(hwnd);
    }
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if let Some(shared) = OVERLAY.get() {
        shared.hwnd.store(0, Ordering::SeqCst);
        shared.started.store(false, Ordering::SeqCst);
        // 窗口销毁后释放缓存的 GDI 对象
        if let Ok(mut g) = shared.gdi.lock() {
            *g = None;
        }
    }
}
