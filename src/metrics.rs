//! 性能指标采集（CPU / 内存 / 磁盘 / 网络 / 温度）。
use std::os::windows::process::CommandExt;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use sysinfo::{Disks, Networks, System};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE,
};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use crate::events::{js_event, AppEvent};
use crate::state::AppState;
use crate::util::{now_ms, wide};

/// 启动时探测 PDH 热区温度计数器是否真的能读到有效数据
pub fn probe_thermal() -> bool {
    let pdh = PdhCounters::new();
    if !pdh.ok || pdh.thermal == 0 {
        return false;
    }
    pdh.collect();
    std::thread::sleep(Duration::from_millis(120));
    pdh.collect();
    pdh.thermal_c().is_some()
}

pub const PDH_MORE_DATA: u32 = 0x8000_07D2;

/// UTF-16 实例名与 ASCII 小写关键字的大小写无关包含判断（不分配字符串）
fn utf16_contains_ascii_ci(hay: &[u16], needle_lower: &str) -> bool {
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || hay.len() < nb.len() {
        return false;
    }
    hay.windows(nb.len()).any(|w| {
        w.iter().zip(nb).all(|(c, b)| {
            if *c >= 128 {
                return false;
            }
            let lc = if (b'A' as u16..=b'Z' as u16).contains(c) { *c + 32 } else { *c };
            lc == *b as u16
        })
    })
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub ts: u64,
    pub cpu_usage: f32,
    pub cpu_temp: Option<f32>,
    pub cpu_freq_ghz: f32,
    pub gpu_usage: f32,
    pub gpu_temp: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub gpu_name: String,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    pub mem_percent: f32,
    pub disk_read_mbps: f32,
    pub disk_write_mbps: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub net_loss_pct: Option<f32>,
    pub net_ping_ms: Option<f32>,
    pub ac_online: bool,
    pub battery_percent: Option<f32>,
    pub process_count: u32,
    pub eco_count: u32,
    pub fps: Option<f32>,
    pub temp_c: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct NvidiaData {
    pub temp: Option<f32>,
    pub power_w: Option<f32>,
    pub util: Option<f32>,
}

struct PdhCounters {
    query: isize,
    gpu: isize,
    thermal: isize,
    disk_r: isize,
    disk_w: isize,
    ok: bool,
}

impl PdhCounters {
    fn new() -> PdhCounters {
        unsafe {
            let mut query: isize = 0;
            let rc = PdhOpenQueryW(std::ptr::null(), 0, &mut query);
            if rc != 0 {
                return PdhCounters { query: 0, gpu: 0, thermal: 0, disk_r: 0, disk_w: 0, ok: false };
            }
            let add = |path: &str| -> isize {
                let mut h: isize = 0;
                let w = wide(path);
                if PdhAddEnglishCounterW(query, w.as_ptr(), 0, &mut h) == 0 {
                    h
                } else {
                    0
                }
            };
            // 优先用通配符只枚举 3D 引擎实例，减少 PDH 实例数组与字符串分配；失败时回退全量枚举
            let mut gpu = add("\\GPU Engine(*engtype_3D)\\Utilization Percentage");
            if gpu == 0 {
                gpu = add("\\GPU Engine(*)\\Utilization Percentage");
            }
            let thermal = add("\\Thermal Zone Information(*)\\Temperature");
            let disk_r = add("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec");
            let disk_w = add("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec");
            let _ = PdhCollectQueryData(query);
            PdhCounters { query, gpu, thermal, disk_r, disk_w, ok: true }
        }
    }

    fn collect(&self) {
        if self.ok {
            unsafe {
                PdhCollectQueryData(self.query);
            }
        }
    }

    /// 遍历数组计数器条目，直接把 UTF-16 实例名交给回调，避免每秒为每个实例分配 String
    unsafe fn visit_array<F: FnMut(&[u16], f64)>(&self, counter: isize, mut f: F) {
        if counter == 0 {
            return;
        }
        let mut size: u32 = 0;
        let mut count: u32 = 0;
        let rc = PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
        if rc != PDH_MORE_DATA && rc != 0 {
            return;
        }
        if size == 0 || count == 0 {
            return;
        }
        let mut buf = vec![0u64; (size as usize + 7) / 8 + 1];
        let rc = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
        );
        if rc != 0 {
            return;
        }
        let items = buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W;
        for i in 0..count as usize {
            let item = &*items.add(i);
            let status = item.FmtValue.CStatus;
            if status == 0 || status == 1 {
                let name: &[u16] = if item.szName.is_null() {
                    &[]
                } else {
                    let mut len = 0usize;
                    while *item.szName.add(len) != 0 && len < 256 {
                        len += 1;
                    }
                    std::slice::from_raw_parts(item.szName, len)
                };
                f(name, item.FmtValue.Anonymous.doubleValue);
            }
        }
    }

    #[cfg(test)]
    unsafe fn array_values(&self, counter: isize) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        self.visit_array(counter, |name, v| out.push((String::from_utf16_lossy(name), v)));
        out
    }

    unsafe fn single(&self, counter: isize) -> Option<f64> {
        if counter == 0 {
            return None;
        }
        let mut value: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
        let mut ty: u32 = 0;
        if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, &mut ty, &mut value) == 0 && (value.CStatus == 0 || value.CStatus == 1) {
            Some(value.Anonymous.doubleValue)
        } else {
            None
        }
    }

    fn gpu_usage(&self) -> f32 {
        let mut sum = 0.0f64;
        unsafe {
            self.visit_array(self.gpu, |name, v| {
                // 仅统计 3D / Compute / Graphics 类引擎，避免 Copy/Video 引擎重复叠加；大小写无关匹配不分配字符串
                const KEYS: [&str; 4] = ["engtype_3d", "engtype_compute", "engtype_graphics", "engtype_highpriority3d"];
                if v > 0.0 && v < 1000.0 && KEYS.iter().any(|k| utf16_contains_ascii_ci(name, k)) {
                    sum += v;
                }
            });
        }
        sum.clamp(0.0, 100.0) as f32
    }

    fn thermal_c(&self) -> Option<f32> {
        let mut best: Option<f32> = None;
        unsafe {
            self.visit_array(self.thermal, |_, kelvin| {
                if kelvin > 250.0 && kelvin < 450.0 {
                    let c = (kelvin - 273.15) as f32;
                    if c > 15.0 && c < 120.0 {
                        best = Some(best.map_or(c, |b| b.max(c)));
                    }
                }
            });
        }
        best
    }

    fn disk(&self) -> (f32, f32) {
        unsafe {
            let r = self.single(self.disk_r).unwrap_or(0.0) / 1_048_576.0;
            let w = self.single(self.disk_w).unwrap_or(0.0) / 1_048_576.0;
            (r.max(0.0) as f32, w.max(0.0) as f32)
        }
    }
}

impl Drop for PdhCounters {
    fn drop(&mut self) {
        if self.ok {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

fn power_status() -> (bool, Option<f32>) {
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut s) == 0 {
            return (true, None);
        }
        let ac = s.ACLineStatus != 0;
        let battery = if s.BatteryLifePercent == 255 { None } else { Some(s.BatteryLifePercent as f32) };
        (ac, battery)
    }
}

fn parse_smi(output: &str) -> Option<NvidiaData> {
    let line = output.lines().find(|l| !l.trim().is_empty())?;
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    let num = |s: &str| s.parse::<f32>().ok().filter(|v| *v >= 0.0 && *v < 1000.0);
    Some(NvidiaData { temp: num(parts[0]), power_w: num(parts[1]), util: num(parts[2]) })
}

#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> isize;
    fn IcmpCloseHandle(handle: isize) -> i32;
    fn IcmpSendEcho(
        handle: isize,
        dest: u32,
        request: *const u8,
        request_size: u16,
        request_options: *const core::ffi::c_void,
        reply_buffer: *mut u8,
        reply_size: u32,
        timeout: u32,
    ) -> u32;
}

fn default_gateway() -> Option<[u8; 4]> {
    crate::network::default_gateway_v4()
}

/// 窗口隐藏到托盘/最小化时是否需要继续高频采样：
/// 有悬浮窗、处于游戏会话（需要战绩/卡顿统计）或启用了自动内存清理（阈值依赖实时内存占用）时继续，否则暂停以降低驻留占用。
fn sampling_needed(state: &AppState) -> bool {
    if !state.monitor_enabled.load(Ordering::Relaxed) {
        return false;
    }
    if crate::tray::is_main_visible() || state.overlay.is_enabled() || state.auto_clean_active.load(Ordering::Relaxed) {
        return true;
    }
    state.scene.lock().map(|s| s.game_mode).unwrap_or(false)
}

fn net_quality_thread(state: Arc<AppState>) {
    let handle = unsafe { IcmpCreateFile() };
    if handle == 0 || handle == -1 {
        return;
    }
    let gateway = default_gateway();
    let mut target: [u8; 4] = [223, 5, 5, 5];
    let mut switched = false;
    let payload = [0u8; 32];
    let mut history: VecDeque<bool> = VecDeque::with_capacity(24);
    let mut rtts: VecDeque<f32> = VecDeque::with_capacity(24);
    let mut probes: u32 = 0;
    loop {
        if state.shutting_down.load(Ordering::Relaxed) {
            break;
        }
        if !sampling_needed(&state) {
            history.clear();
            rtts.clear();
            probes = 0;
            if let Ok(mut l) = state.net_loss.lock() {
                *l = None;
            }
            if let Ok(mut p) = state.net_ping_ms.lock() {
                *p = None;
            }
            for _ in 0..5 {
                if state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            continue;
        }
        let dest = u32::from_le_bytes(target);
        let mut reply = [0u8; 160];
        let ret = unsafe {
            IcmpSendEcho(
                handle,
                dest,
                payload.as_ptr(),
                payload.len() as u16,
                std::ptr::null(),
                reply.as_mut_ptr(),
                reply.len() as u32,
                800,
            )
        };
        let mut ok = false;
        if ret > 0 {
            let status = u32::from_ne_bytes([reply[4], reply[5], reply[6], reply[7]]);
            let rtt = u32::from_ne_bytes([reply[8], reply[9], reply[10], reply[11]]) as f32;
            if status == 0 {
                ok = true;
                rtts.push_back(rtt);
            }
        }
        history.push_back(ok);
        while history.len() > 20 {
            history.pop_front();
        }
        while rtts.len() > 20 {
            rtts.pop_front();
        }
        probes += 1;
        // 如果公网 ICMP 连续不可达，则改用网关探测，避免误报 100% 丢包
        if !switched && probes >= 4 && rtts.is_empty() {
            if let Some(gw) = gateway {
                if gw != target {
                    target = gw;
                    switched = true;
                    history.clear();
                    probes = 0;
                }
            }
        }
        let loss = if history.is_empty() {
            0.0
        } else {
            history.iter().filter(|x| !**x).count() as f32 / history.len() as f32 * 100.0
        };
        let avg = if rtts.is_empty() {
            None
        } else {
            Some(rtts.iter().sum::<f32>() / rtts.len() as f32)
        };
        if let Ok(mut l) = state.net_loss.lock() {
            *l = Some((loss * 10.0).round() / 10.0);
        }
        if let Ok(mut p) = state.net_ping_ms.lock() {
            *p = avg.map(|v| (v * 10.0).round() / 10.0);
        }
        for _ in 0..9 {
            if state.shutting_down.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    unsafe {
        IcmpCloseHandle(handle);
    }
}

fn estimate_cpu_tdp(name: &str, laptop: bool) -> f32 {
    let n = name.to_lowercase();
    // 取型号末尾后缀判断功耗档，避免把 "Core Ultra" 中的 u 误判成低压 U 系列
    let tail = n.split_whitespace().last().unwrap_or("");
    let suffix = |s: &str| tail.ends_with(s);
    if suffix("hx") {
        return 55.0;
    }
    if suffix("hs") {
        return 45.0;
    }
    if laptop {
        if suffix("u") || suffix("g7") || suffix("y") || suffix("t") {
            18.0
        } else if suffix("p") {
            28.0
        } else if suffix("h") || suffix("hk") {
            45.0
        } else if n.contains(" ryzen 3") || n.contains(" ryzen 5") || n.contains("i5") {
            28.0
        } else {
            45.0
        }
    } else if n.contains("x3d") || n.contains("i9") || n.contains("ryzen 9") {
        105.0
    } else if n.contains("i7") || n.contains("ryzen 7") {
        65.0
    } else {
        65.0
    }
}

/// 内置的 PresentMon 2.6.1 命令行程序（MIT 协议），随主程序一起分发
static PRESENTMON_EXE: &[u8] = include_bytes!("../assets/PresentMon.exe");

/// 确保内置 PresentMon 已释放到本地工具目录；释放失败时回退到外部已有副本
fn ensure_presentmon() -> Option<PathBuf> {
    let dir = crate::util::app_data_dir().join("tools");
    let path = dir.join("PresentMon.exe");
    let up_to_date = std::fs::metadata(&path)
        .map(|m| m.len() == PRESENTMON_EXE.len() as u64)
        .unwrap_or(false);
    if up_to_date {
        return Some(path);
    }
    if std::fs::create_dir_all(&dir).is_ok() {
        let tmp = dir.join("PresentMon.tmp");
        if std::fs::write(&tmp, PRESENTMON_EXE).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
            return Some(path);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    find_presentmon()
}

fn find_presentmon() -> Option<PathBuf> {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("PresentMon.exe"));
            cands.push(dir.join("tools").join("PresentMon.exe"));
        }
    }
    let data = crate::util::app_data_dir();
    cands.push(data.join("tools").join("PresentMon.exe"));
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            if dir.trim().is_empty() {
                continue;
            }
            cands.push(std::path::Path::new(dir).join("PresentMon.exe"));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

/// 每个进程最近的帧间隔样本（到达时间, msBetweenPresents）
type FrameMap = Arc<Mutex<HashMap<u32, VecDeque<(Instant, f32)>>>>;

fn split_csv(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut start = 0usize;
    let mut in_quotes = false;
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'"' => in_quotes = !in_quotes,
            b',' if !in_quotes => {
                out.push(line[start..i].trim_matches('"'));
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(line[start..].trim_matches('"'));
    out
}

fn read_presentmon<R: std::io::Read>(reader: R, frames: FrameMap) {
    let mut br = BufReader::new(reader);
    let mut line = String::new();
    let mut cols: Option<(usize, usize)> = None;
    loop {
        line.clear();
        match br.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if cols.is_none() {
            let cells = split_csv(l);
            let pid_idx = cells.iter().position(|c| c.eq_ignore_ascii_case("ProcessID"));
            let ms_idx = cells.iter().position(|c| c.eq_ignore_ascii_case("MsBetweenPresents"));
            if let (Some(p), Some(m)) = (pid_idx, ms_idx) {
                cols = Some((p, m));
            }
            continue;
        }
        let Some((pi, mi)) = cols else { continue };
        let cells = split_csv(l);
        let Some(pid) = cells.get(pi).and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Some(ms) = cells.get(mi).and_then(|s| s.parse::<f32>().ok()) else { continue };
        if !(0.05..=2000.0).contains(&ms) {
            continue;
        }
        if let Ok(mut map) = frames.lock() {
            let q = map.entry(pid).or_default();
            q.push_back((Instant::now(), ms));
            while q.len() > 240 {
                q.pop_front();
            }
        }
    }
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 停止可能残留的 FPS ETW 会话，避免 PresentMon 被强制结束后会话无消费者长期占用资源
fn terminate_fps_session(pm: &PathBuf) {
    let _ = Command::new(pm)
        .args(["--session_name", "MinimaFps", "--terminate_existing_session"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn stop_capture(pm: &PathBuf, mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
    terminate_fps_session(pm);
}

/// 按进程名跟踪（兼容启动器拉起子进程、进程重启换 PID 的情况）；进程名不可用时回退按 PID
fn spawn_presentmon(pm: &PathBuf, pid: u32, process_name: &str, frames: FrameMap) -> Option<Child> {
    let mut args = vec![
        "--output_stdout".to_string(),
        "--no_console_stats".to_string(),
        "--v1_metrics".to_string(),
        "--session_name".to_string(),
        "MinimaFps".to_string(),
        "--stop_existing_session".to_string(),
    ];
    if process_name.is_empty() {
        args.push("--process_id".to_string());
        args.push(pid.to_string());
    } else {
        args.push("--process_name".to_string());
        args.push(process_name.to_string());
    }
    let mut child = Command::new(pm)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    if std::thread::Builder::new()
        .name("minima-fps-reader".into())
        .spawn(move || read_presentmon(stdout, frames))
        .is_err()
    {
        // 读取线程创建失败时必须结束子进程，避免遗留无人消费的 PresentMon 孤儿进程
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    Some(child)
}

fn fresh_frames(q: &VecDeque<(Instant, f32)>) -> bool {
    q.back()
        .map(|(t, _)| t.elapsed() <= Duration::from_millis(3500))
        .unwrap_or(false)
}

/// 计算 FPS：优先使用目标 PID；按进程名采集到多个 PID 时取最近仍在呈现帧的进程
fn compute_fps(frames: &FrameMap, preferred_pid: u32) -> Option<(u32, f32)> {
    let mut map = frames.lock().ok()?;
    // 清理长时间无新帧的旧 PID 条目，避免进程反复重启时帧缓存映射持续累积
    map.retain(|pid, q| *pid == preferred_pid || fresh_frames(q));
    let pid = if map.get(&preferred_pid).map(fresh_frames).unwrap_or(false) {
        preferred_pid
    } else {
        map.iter()
            .filter(|(_, q)| fresh_frames(q))
            .max_by_key(|(_, q)| q.back().map(|(t, _)| *t))
            .map(|(pid, _)| *pid)?
    };
    let q = map.get(&pid)?;
    // PresentMon 输出存在约 1 秒的批次刷新间隔，超过 3.5 秒无新帧才判定为停止呈现
    if q.back()?.0.elapsed() > Duration::from_millis(3500) {
        return None;
    }
    let take = q.len().min(90);
    let mut sum = 0.0f32;
    for (_, ms) in q.iter().skip(q.len() - take) {
        sum += *ms;
    }
    let avg = sum / take as f32;
    if avg <= 0.0 {
        None
    } else {
        Some((pid, (1000.0 / avg).clamp(1.0, 1000.0)))
    }
}

/// 已知非游戏前台程序：前台为这些程序时不采集 FPS，避免在浏览器、视频、聊天窗口上显示帧率
const NON_GAME_EXES: &[&str] = &[
    "explorer.exe", "dwm.exe", "applicationframehost.exe", "searchhost.exe", "shellexperiencehost.exe",
    "startmenuexperiencehost.exe", "textinputhost.exe", "lockapp.exe", "systemsettings.exe", "taskmgr.exe",
    "notepad.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "windowsterminal.exe", "conhost.exe", "mintty.exe",
    "code.exe", "devenv.exe", "idea64.exe", "pycharm64.exe", "sublime_text.exe", "msedge.exe", "chrome.exe",
    "firefox.exe", "brave.exe", "opera.exe", "360se.exe", "360chrome.exe", "qqbrowser.exe", "wechat.exe",
    "weixin.exe", "wechatappex.exe", "wechatapp.exe", "wechatplayer.exe", "weixinplayer.exe", "wxwork.exe",
    "qq.exe", "tim.exe", "dingtalk.exe", "feishu.exe", "lark.exe", "discord.exe", "telegram.exe",
    "slack.exe", "steam.exe", "epicgameslauncher.exe", "wegame.exe", "battle.net.exe", "potplayermini64.exe",
    "potplayer.exe", "vlc.exe", "mpv.exe", "wmplayer.exe", "video.ui.exe", "photos.exe", "microsoft.photos.exe",
    "obs64.exe", "obs32.exe", "electron.exe",
];

pub(crate) fn is_non_game_process(name: &str, exe: &str) -> bool {
    let base = crate::util::exe_name(if !exe.is_empty() { exe } else { name });
    let name_l = name.to_lowercase();
    NON_GAME_EXES.iter().any(|n| {
        n.eq_ignore_ascii_case(&base) || (!name_l.is_empty() && n.eq_ignore_ascii_case(&name_l))
    })
}

/// 基于 PresentMon 帧时间判断是否发生卡顿：最近 1 秒内出现明显超过近 2 秒中位数 2 倍的帧
fn detect_stutter(frames: &FrameMap, pid: u32) -> bool {
    let Ok(map) = frames.lock() else { return false };
    let Some(q) = map.get(&pid) else { return false };
    if q.len() < 12 {
        return false;
    }
    let mut all: Vec<f32> = q.iter().map(|(_, ms)| *ms).collect();
    let recent: Vec<f32> = q
        .iter()
        .filter(|(t, _)| t.elapsed() <= Duration::from_millis(1200))
        .map(|(_, ms)| *ms)
        .collect();
    if recent.len() < 3 {
        return false;
    }
    all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = all[all.len() / 2];
    let threshold = (median * 2.0).max(median + 8.0);
    recent.iter().filter(|ms| **ms > threshold).count() >= 2
}

fn fps_thread(state: Arc<AppState>) {
    let Some(pm) = ensure_presentmon() else { return };
    // 清理上次异常退出可能残留的 ETW 会话
    terminate_fps_session(&pm);
    let mut frames: FrameMap = Arc::new(Mutex::new(HashMap::new()));
    let mut capture: Option<Child> = None;
    let mut active_pid: u32 = 0;
    let mut pending_pid: u32 = 0;
    let mut pending_name = String::new();
    let mut pending_since = Instant::now();
    loop {
        if state.shutting_down.load(Ordering::Relaxed) {
            break;
        }
        if !sampling_needed(&state) {
            if let Some(child) = capture.take() {
                stop_capture(&pm, child);
            }
            active_pid = 0;
            pending_pid = 0;
            pending_name.clear();
            if let Ok(mut g) = state.fps.lock() {
                *g = None;
            }
            for _ in 0..5 {
                if state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            continue;
        }
        let own = std::process::id();
        let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
        let (game_pid, game_exe) = {
            let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
            if s.game_mode {
                (s.game.pid, s.game.exe.clone())
            } else {
                (0, String::new())
            }
        };
        // 游戏模式下优先采集游戏进程；否则采集当前前台渲染程序（含游戏启动器），
        // 仅排除已知非游戏程序，避免启动器/未知游戏在前台时始终显示 --
        let fg_usable = fg.pid != 0 && fg.pid != own && !is_non_game_process(&fg.name, &fg.exe);
        let (target, target_name) = if game_pid != 0 && game_pid != own && crate::game::process_alive(game_pid) {
            let name = if !game_exe.is_empty() {
                crate::util::exe_name(&game_exe)
            } else if fg.pid == game_pid {
                crate::util::exe_name(&fg.exe)
            } else {
                String::new()
            };
            (game_pid, name)
        } else if fg_usable {
            let name = if !fg.name.is_empty() && !fg.name.eq_ignore_ascii_case("unknown.exe") {
                fg.name.to_lowercase()
            } else {
                String::new()
            };
            (fg.pid, name)
        } else {
            (0, String::new())
        };
        // 进程切换去抖：目标稳定 1.2 秒后才重建 PresentMon，停止采集去抖 1.5 秒
        if target != active_pid {
            if pending_pid != target {
                pending_pid = target;
                pending_name = target_name.clone();
                pending_since = Instant::now();
            }
            let delay = if target == 0 { Duration::from_millis(1500) } else { Duration::from_millis(1200) };
            if pending_since.elapsed() >= delay {
                if let Some(child) = capture.take() {
                    stop_capture(&pm, child);
                }
                if let Ok(mut g) = state.fps.lock() {
                    *g = None;
                }
                active_pid = 0;
                if target != 0 {
                    active_pid = target;
                    // 每次重建采集都使用全新的帧缓存，避免旧进程残留的读取线程污染新目标数据
                    frames = Arc::new(Mutex::new(HashMap::new()));
                    capture = spawn_presentmon(&pm, target, &pending_name, frames.clone());
                    if capture.is_none() {
                        // 启动失败时退避，避免高频重试
                        std::thread::sleep(Duration::from_secs(2));
                    }
                }
                pending_pid = 0;
                pending_name.clear();
            }
        } else {
            pending_pid = 0;
        }
        if active_pid != 0 && target == active_pid {
            let fps_info = compute_fps(&frames, active_pid);
            let fps = fps_info.map(|(_, fps)| fps);
            if let Ok(mut g) = state.fps.lock() {
                *g = fps;
            }
            if let Some((fps_pid, _)) = fps_info {
                if detect_stutter(&frames, fps_pid) {
                    state.stutter_ts.store(now_ms(), Ordering::Relaxed);
                }
            }
            let exited = match capture.as_mut() {
                Some(child) => matches!(child.try_wait(), Ok(Some(_))),
                None => true,
            };
            if exited {
                capture = None;
                active_pid = 0;
                pending_pid = 0;
                terminate_fps_session(&pm);
            }
        }
        for _ in 0..5 {
            if state.shutting_down.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if let Some(child) = capture.take() {
        stop_capture(&pm, child);
    } else {
        terminate_fps_session(&pm);
    }
    if let Ok(mut g) = state.fps.lock() {
        *g = None;
    }
}

#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

/// 通过 NVML 动态库直接读取 NVIDIA 传感器，避免每 5 秒拉起一次 nvidia-smi 子进程
struct NvmlApi {
    lib: HMODULE,
    shutdown_fn: unsafe extern "system" fn() -> i32,
    get_count: unsafe extern "system" fn(*mut u32) -> i32,
    get_handle: unsafe extern "system" fn(u32, *mut *mut core::ffi::c_void) -> i32,
    get_temp: unsafe extern "system" fn(*mut core::ffi::c_void, u32, *mut u32) -> i32,
    get_power: unsafe extern "system" fn(*mut core::ffi::c_void, *mut u32) -> i32,
    get_util: unsafe extern "system" fn(*mut core::ffi::c_void, *mut NvmlUtilization) -> i32,
}

impl NvmlApi {
    unsafe fn load() -> Option<NvmlApi> {
        let mut cands = vec![crate::util::system32_exe("nvml.dll")];
        for env in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(env) {
                cands.push(PathBuf::from(pf).join("NVIDIA Corporation").join("NVSMI").join("nvml.dll"));
            }
        }
        for path in cands {
            if !path.is_file() {
                continue;
            }
            let w = wide(&path.to_string_lossy());
            let lib = LoadLibraryW(w.as_ptr());
            if lib.is_null() {
                continue;
            }
            macro_rules! sym {
                ($name:literal) => {{
                    let p = GetProcAddress(lib, concat!($name, "\0").as_ptr());
                    match p {
                        Some(f) => std::mem::transmute_copy::<_, _>(&f),
                        None => {
                            FreeLibrary(lib);
                            continue;
                        }
                    }
                }};
            }
            let init: unsafe extern "system" fn() -> i32 = sym!("nvmlInit_v2");
            let shutdown: unsafe extern "system" fn() -> i32 = sym!("nvmlShutdown");
            let get_count: unsafe extern "system" fn(*mut u32) -> i32 = sym!("nvmlDeviceGetCount_v2");
            let get_handle: unsafe extern "system" fn(u32, *mut *mut core::ffi::c_void) -> i32 = sym!("nvmlDeviceGetHandleByIndex_v2");
            let get_temp: unsafe extern "system" fn(*mut core::ffi::c_void, u32, *mut u32) -> i32 = sym!("nvmlDeviceGetTemperature");
            let get_power: unsafe extern "system" fn(*mut core::ffi::c_void, *mut u32) -> i32 = sym!("nvmlDeviceGetPowerUsage");
            let get_util: unsafe extern "system" fn(*mut core::ffi::c_void, *mut NvmlUtilization) -> i32 = sym!("nvmlDeviceGetUtilizationRates");
            if init() != 0 {
                FreeLibrary(lib);
                continue;
            }
            return Some(NvmlApi { lib, shutdown_fn: shutdown, get_count, get_handle, get_temp, get_power, get_util });
        }
        None
    }

    fn poll(&self) -> Option<NvidiaData> {
        unsafe {
            let mut count: u32 = 0;
            if (self.get_count)(&mut count) != 0 || count == 0 {
                return None;
            }
            let mut dev: *mut core::ffi::c_void = std::ptr::null_mut();
            if (self.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let mut temp: u32 = 0;
            let temp_ok = (self.get_temp)(dev, 0, &mut temp) == 0;
            let mut power: u32 = 0;
            let power_ok = (self.get_power)(dev, &mut power) == 0;
            let mut util = NvmlUtilization { gpu: 0, memory: 0 };
            let util_ok = (self.get_util)(dev, &mut util) == 0;
            if !temp_ok && !power_ok && !util_ok {
                return None;
            }
            Some(NvidiaData {
                temp: if temp_ok { Some(temp as f32) } else { None },
                power_w: if power_ok { Some(power as f32 / 1000.0) } else { None },
                util: if util_ok { Some((util.gpu as f32).clamp(0.0, 100.0)) } else { None },
            })
        }
    }

    fn shutdown(&self) {
        unsafe {
            let _ = (self.shutdown_fn)();
        }
    }
}

impl Drop for NvmlApi {
    fn drop(&mut self) {
        self.shutdown();
        unsafe {
            FreeLibrary(self.lib);
        }
    }
}

fn nvidia_thread(state: Arc<AppState>) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let nvml = unsafe { NvmlApi::load() };
    let smi = crate::util::system32_exe("nvidia-smi.exe");
    loop {
        if state.shutting_down.load(Ordering::Relaxed) {
            break;
        }
        if sampling_needed(&state) {
            let mut data = nvml.as_ref().and_then(|api| api.poll());
            if data.is_none() && smi.is_file() {
                if let Ok(out) = Command::new(&smi)
                    .args(["--query-gpu=temperature.gpu,power.draw,utilization.gpu", "--format=csv,noheader,nounits"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    if out.status.success() {
                        data = parse_smi(&String::from_utf8_lossy(&out.stdout));
                    }
                }
            }
            if let Some(d) = data {
                if let Ok(mut guard) = state.nvidia.lock() {
                    *guard = d;
                }
            }
        }
        // 分段休眠（5 秒间隔，优先 NVML 直接读取，无 NVML 时才回退绝对路径 nvidia-smi）；退出时能及时响应
        for _ in 0..50 {
            if state.shutting_down.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub fn start_metrics_thread<F: Fn(AppEvent) + Send + Sync + 'static>(state: Arc<AppState>, send: Arc<F>) {
    // NVIDIA 传感器独立线程（3 秒一次），不阻塞主采样
    if state.caps.supports_nvidia_smi {
        let nv_state = state.clone();
        std::thread::Builder::new()
            .name("minima-nvml".into())
            .spawn(move || nvidia_thread(nv_state))
            .ok();
    }
    // FPS 采集：使用内置 PresentMon 读取游戏/前台进程的实际呈现帧率
    {
        let fps_state = state.clone();
        std::thread::Builder::new()
            .name("minima-fps".into())
            .spawn(move || fps_thread(fps_state))
            .ok();
    }
    // 网络质量：ICMP 探测丢包率与延迟
    {
        let net_state = state.clone();
        std::thread::Builder::new()
            .name("minima-netq".into())
            .spawn(move || net_quality_thread(net_state))
            .ok();
    }

    std::thread::Builder::new()
        .name("minima-metrics".into())
        .spawn(move || {
            let mut sys = match System::new() {
                Ok(s) => s,
                Err(_) => return,
            };
            sys.refresh_cpu_usage();
            sys.refresh_cpu_frequency();
            sys.refresh_memory();
            let mut networks = Networks::new_with_refreshed_list().ok();
            let mut disks = Disks::new_with_refreshed_list().ok();
            let pdh = PdhCounters::new();
            let mut last_net_rx: u64 = 0;
            let mut last_net_tx: u64 = 0;
            let mut last_net_at = Instant::now();
            let mut first = true;
            let cpu_tdp = estimate_cpu_tdp(&state.caps.cpu_name, state.caps.is_laptop);
            let gpu_name = state
                .caps
                .gpu_names
                .iter()
                .find(|n| n.to_lowercase().contains("nvidia") || n.to_lowercase().contains("geforce") || n.to_lowercase().contains("radeon") || n.to_lowercase().contains("arc"))
                .cloned()
                .unwrap_or_else(|| state.caps.gpu_names.first().cloned().unwrap_or_else(|| "GPU".into()));

            loop {
                if state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                // 关闭性能监控模块，或窗口隐藏且无悬浮窗/游戏会话/自动内存清理时暂停采样，降低后台占用
                if !sampling_needed(&state) {
                    for _ in 0..5 {
                        if state.shutting_down.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    continue;
                }
                let tick_start = Instant::now();
                pdh.collect();
                sys.refresh_cpu_usage();
                sys.refresh_cpu_frequency();
                sys.refresh_memory();
                if let Some(ref mut n) = networks {
                    n.refresh(true);
                }
                if let Some(ref mut d) = disks {
                    d.refresh(true);
                }
                // 让 PDH 速率计数器获得足够采样间隔
                std::thread::sleep(Duration::from_millis(180));
                pdh.collect();

                let cpu = sys.global_cpu_usage().clamp(0.0, 100.0);
                let cpu_freq = sys.cpus().first().map(|c| c.frequency() as f32 / 1000.0).unwrap_or(0.0);
                let total = sys.total_memory() as f32 / 1_073_741_824.0;
                let used = sys.used_memory() as f32 / 1_073_741_824.0;
                let mem_pct = if total > 0.0 { used / total * 100.0 } else { 0.0 };
                let (disk_r, disk_w) = pdh.disk();

                let mut rx_total: u64 = 0;
                let mut tx_total: u64 = 0;
                if let Some(ref n) = networks {
                    for (name, data) in n.iter() {
                        let lower = name.to_string_lossy().to_lowercase();
                        if lower.contains("loopback") || lower.contains("isatap") || lower.contains("teredo") || lower.contains("pseudo") {
                            continue;
                        }
                        rx_total = rx_total.saturating_add(data.total_received());
                        tx_total = tx_total.saturating_add(data.total_transmitted());
                    }
                }
                let elapsed = last_net_at.elapsed().as_secs_f32().max(0.1);
                let (down_kbps, up_kbps) = if first || rx_total < last_net_rx || tx_total < last_net_tx {
                    (0.0, 0.0)
                } else {
                    (
                        (rx_total - last_net_rx) as f32 / 1024.0 / elapsed,
                        (tx_total - last_net_tx) as f32 / 1024.0 / elapsed,
                    )
                };
                last_net_rx = rx_total;
                last_net_tx = tx_total;
                last_net_at = Instant::now();
                first = false;

                let (ac, battery) = power_status();
                let nv = state.nvidia.lock().map(|g| g.clone()).unwrap_or_default();
                let thermal = pdh.thermal_c();
                let gpu_pdh = pdh.gpu_usage();
                let gpu_usage = if gpu_pdh > 0.5 { gpu_pdh } else { nv.util.unwrap_or(0.0) };
                // 热区温度只作为 CPU / 热区最高温度，不再冒充 GPU 温度；无 NVIDIA 时 GPU 温度显示不可用
                let gpu_temp = nv.temp;
                let cpu_temp = thermal;
                let temp_c = match (cpu_temp, gpu_temp) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };

                // 进程统计来自缓存，不在此线程做全量进程扫描
                let (proc_count, eco_count) = state.process_counts();
                let mut snap = state.metrics.lock().unwrap_or_else(|e| e.into_inner());
                // 保留顶层 GPU 名称
                if snap.gpu_name.is_empty() {
                    snap.gpu_name = gpu_name.clone();
                }
                snap.ts = now_ms();
                snap.cpu_usage = (cpu * 10.0).round() / 10.0;
                snap.cpu_temp = cpu_temp;
                snap.cpu_freq_ghz = (cpu_freq * 100.0).round() / 100.0;
                snap.gpu_usage = (gpu_usage * 10.0).round() / 10.0;
                snap.gpu_temp = gpu_temp;
                snap.gpu_power_w = nv.power_w;
                let cpu_power = 6.0 + (cpu_tdp - 6.0) * (cpu / 100.0).powf(1.15);
                snap.cpu_power_w = Some(((cpu_power * 10.0).round() / 10.0).max(3.0));
                snap.mem_used_gb = (used * 10.0).round() / 10.0;
                snap.mem_total_gb = (total * 10.0).round() / 10.0;
                snap.mem_percent = (mem_pct * 10.0).round() / 10.0;
                snap.disk_read_mbps = (disk_r * 10.0).round() / 10.0;
                snap.disk_write_mbps = (disk_w * 10.0).round() / 10.0;
                snap.net_down_kbps = (down_kbps * 10.0).round() / 10.0;
                snap.net_up_kbps = (up_kbps * 10.0).round() / 10.0;
                snap.net_loss_pct = state.net_loss.lock().ok().and_then(|g| *g);
                snap.net_ping_ms = state.net_ping_ms.lock().ok().and_then(|g| *g);
                snap.ac_online = ac;
                snap.battery_percent = battery;
                snap.process_count = proc_count;
                snap.eco_count = eco_count;
                snap.temp_c = temp_c;
                snap.fps = state.fps.lock().ok().and_then(|g| *g);
                let snapshot = snap.clone();
                drop(snap);
                if let Ok(mut hist) = state.metrics_history.lock() {
                    hist.push(snapshot.clone());
                    if hist.len() > 90 {
                        let drop_n = hist.len() - 90;
                        hist.drain(0..drop_n);
                    }
                }

                state.overlay.update(&snapshot);
                // 窗口隐藏到托盘/最小化时不再向 WebView 推送每秒指标，避免无谓的 IPC 与界面重绘
                if crate::tray::is_main_visible() {
                    let payload = serde_json::to_value(&snapshot).unwrap_or(serde_json::Value::Null);
                    send(AppEvent::Eval(js_event("metrics", &payload)));
                }

                // 游戏会话采样在 Worker 中串行处理，避免与场景切换竞争
                if state.scene.lock().map(|s| s.game_mode).unwrap_or(false) {
                    send(AppEvent::Action("game.sample".into()));
                }

                let elapsed_ms = tick_start.elapsed().as_millis() as u64;
                let sleep_ms = 1000u64.saturating_sub(elapsed_ms).max(120);
                // 分段睡眠，保证退出及时
                let mut slept = 0u64;
                while slept < sleep_ms {
                    if state.shutting_down.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                    slept += 100;
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_nvidia_smi_output() {
        let d = parse_smi("55, 120.5, 30\n").expect("valid smi output");
        assert_eq!(d.temp, Some(55.0));
        assert_eq!(d.power_w, Some(120.5));
        assert_eq!(d.util, Some(30.0));
        assert!(parse_smi("N/A, [Not Supported], 0").is_some());
        assert!(parse_smi("").is_none());
    }

    #[test]
    fn cpu_tdp_heuristic() {
        assert_eq!(estimate_cpu_tdp("Intel(R) Core(TM) Ultra 7 155H", true), 45.0);
        assert_eq!(estimate_cpu_tdp("Intel(R) Core(TM) i5-1235U", true), 18.0);
        assert_eq!(estimate_cpu_tdp("AMD Ryzen 7 7840HS", true), 45.0);
        assert_eq!(estimate_cpu_tdp("Intel(R) Core(TM) i9-13900K", false), 105.0);
        assert_eq!(estimate_cpu_tdp("AMD Ryzen 7 7800X3D", false), 105.0);
    }

    #[test]
    fn utf16_engine_name_match_is_case_insensitive() {
        let hay: Vec<u16> = "pid_123_engtype_3D".encode_utf16().collect();
        assert!(utf16_contains_ascii_ci(&hay, "engtype_3d"));
        assert!(utf16_contains_ascii_ci(&hay, "pid_123"));
        assert!(!utf16_contains_ascii_ci(&hay, "engtype_graphics"));
        assert!(!utf16_contains_ascii_ci(&[], "engtype_3d"));
        assert!(!utf16_contains_ascii_ci(&hay, ""));
    }

    #[test]
    fn compute_fps_prunes_stale_pid_entries() {
        let frames: FrameMap = Arc::new(Mutex::new(HashMap::new()));
        {
            let mut m = frames.lock().unwrap();
            m.insert(1, VecDeque::from([(Instant::now() - Duration::from_secs(10), 16.6)]));
            let mut q = VecDeque::new();
            let now = Instant::now();
            for i in 0..30 {
                q.push_back((now - Duration::from_millis((30 - i) * 16), 16.6));
            }
            m.insert(2, q);
        }
        let fps = compute_fps(&frames, 2).expect("活跃 PID 应计算 FPS");
        assert_eq!(fps.0, 2);
        assert!(fps.1 > 40.0 && fps.1 < 80.0, "fps={}", fps.1);
        let map = frames.lock().unwrap();
        assert!(!map.contains_key(&1), "过期 PID 条目应被清理");
        assert!(map.contains_key(&2));
    }

    #[test]
    fn stutter_detection_uses_frame_times() {        let frames: FrameMap = Arc::new(Mutex::new(HashMap::new()));
        {
            let mut m = frames.lock().unwrap();
            let q = m.entry(42).or_default();
            let now = Instant::now();
            for i in 0..30 {
                q.push_back((now - Duration::from_millis((30 - i) * 16), 16.7));
            }
            for _ in 0..3 {
                q.push_back((now, 60.0));
            }
        }
        assert!(detect_stutter(&frames, 42));
        {
            let mut m = frames.lock().unwrap();
            let q = m.get_mut(&42).unwrap();
            q.clear();
            let now = Instant::now();
            for i in 0..30 {
                q.push_back((now - Duration::from_millis((30 - i) * 16), 16.7));
            }
        }
        assert!(!detect_stutter(&frames, 42));
        assert!(!detect_stutter(&frames, 999));
    }

    #[test]
    #[ignore]
    fn probe_gpu_engine_counter_instances() {
        let pdh = PdhCounters::new();
        pdh.collect();
        std::thread::sleep(Duration::from_millis(150));
        pdh.collect();
        let vals = unsafe { pdh.array_values(pdh.gpu) };
        println!("gpu_counter={} instances={} usage={}", pdh.gpu, vals.len(), pdh.gpu_usage());
        for (n, v) in vals.iter().take(5) {
            println!("  {n} => {v}");
        }
    }

    #[test]
    fn thermal_probe_and_pdh_do_not_panic() {
        let _ = probe_thermal();
        let pdh = PdhCounters::new();
        pdh.collect();
        let _ = pdh.thermal_c();
    }
}
