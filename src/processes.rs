//! 进程扫描与 EcoQoS 效率模式接管。
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{ProcessesToUpdate, System};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    GetProcessInformation, OpenProcess, QueryFullProcessImageNameW, SetPriorityClass, SetProcessInformation,
    SetProcessWorkingSetSize, TerminateProcess, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
    HIGH_PRIORITY_CLASS, MEMORY_PRIORITY_INFORMATION, NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    PROCESS_TERMINATE, ProcessMemoryPriority, ProcessPowerThrottling,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, TranslateMessage,
    EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::events::AppEvent;
use crate::state::AppState;
use crate::util::{from_wide, now_ms};

pub const PROTECTED_NAMES: &[&str] = &[
    "system", "system idle process", "registry", "memory compression", "secure system", "smss.exe",
    "csrss.exe", "wininit.exe", "services.exe", "lsass.exe", "winlogon.exe", "fontdrvhost.exe",
    "dwm.exe", "audiodg.exe", "msmpeng.exe", "nissrv.exe", "securityhealthservice.exe",
    "securityhealthsystray.exe", "registry", "sihost.exe", "wudfhost.exe", "dllhost.exe",
    // 系统服务宿主与关键外壳进程：结束任一个都会导致网络/音频/打印等服务失效，甚至蓝屏
    "svchost.exe", "conhost.exe", "taskhostw.exe", "runtimebroker.exe", "spoolsv.exe",
    // 桌面外壳：结束会导致桌面重启
    "explorer.exe",
];

pub const ECO_SKIP_NAMES: &[&str] = &[
    "explorer.exe", "dwm.exe", "svchost.exe", "csrss.exe", "winlogon.exe", "lsass.exe",
    "fontdrvhost.exe", "ctfmon.exe", "textinputhost.exe", "startmenuexperiencehost.exe",
    "searchhost.exe", "shellexperiencehost.exe", "applicationframehost.exe", "audiodg.exe",
    "msmpeng.exe", "nissrv.exe", "securityhealthservice.exe", "securityhealthsystray.exe",
    "minima.exe", "nexuscontrol.exe", "system", "registry", "memory compression", "secure system", "sihost.exe",
    "lockapp.exe", "logonui.exe", "taskmgr.exe", "consent.exe", "spoolsv.exe",
];

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundInfo {
    pub pid: u32,
    pub name: String,
    pub title: String,
    pub exe: String,
    pub hwnd: isize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe: String,
    pub cpu: f32,
    pub memory_mb: f32,
    pub is_foreground: bool,
    pub is_game: bool,
    pub eco: bool,
    pub protected: bool,
    pub status: String,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSummary {
    pub total: u32,
    pub eco: u32,
    pub foreground_pid: u32,
    pub game_pid: u32,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProcessDelta {
    pub updated: Vec<ProcessInfo>,
    pub removed: Vec<u32>,
    pub ts: u64,
    pub summary: ProcessSummary,
}

pub struct ProcessCache {
    /// 扫描期间临时取出，避免持有缓存锁执行耗时的进程枚举
    pub sys: Option<System>,
    pub items: HashMap<u32, ProcessInfo>,
    pub eco_managed: HashSet<u32>,
    pub last_full: u64,
    pub watched: bool,
    pub initialized: bool,
}

impl ProcessCache {
    pub fn new() -> Result<ProcessCache, String> {
        Ok(ProcessCache {
            sys: Some(System::new().map_err(|e| format!("初始化系统信息失败: {e}"))?),
            items: HashMap::new(),
            eco_managed: HashSet::new(),
            last_full: 0,
            watched: false,
            initialized: false,
        })
    }

    pub fn sorted_items(&self) -> Vec<ProcessInfo> {
        let mut v: Vec<ProcessInfo> = self.items.values().cloned().collect();
        v.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then(b.memory_mb.partial_cmp(&a.memory_mb).unwrap_or(std::cmp::Ordering::Equal)));
        v
    }
}

pub fn is_protected_name(name: &str) -> bool {
    PROTECTED_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// 大小写无关的 EcoQoS 跳过判断，避免高频路径反复分配小写字符串
pub fn is_eco_skip_name(name: &str) -> bool {
    ECO_SKIP_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

pub fn priority_name(class: u32) -> String {
    match class {
        HIGH_PRIORITY_CLASS => "high",
        ABOVE_NORMAL_PRIORITY_CLASS => "above",
        BELOW_NORMAL_PRIORITY_CLASS => "below",
        NORMAL_PRIORITY_CLASS => "normal",
        0x40 => "idle",
        0x100 => "realtime",
        _ => "normal",
    }
    .into()
}

unsafe fn process_exe(pid: u32) -> String {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return String::new();
    }
    // 栈上缓冲避免每次前台检测/进程校验都产生堆分配
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(h);
    if ok != 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

unsafe fn process_priority(pid: u32) -> String {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return "normal".into();
    }
    let class = windows_sys::Win32::System::Threading::GetPriorityClass(h);
    CloseHandle(h);
    priority_name(class)
}

pub fn set_eco_qos(pid: u32, enabled: bool) -> Result<(), String> {
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return Err(format!("无法打开进程 {pid}（可能需要管理员权限或进程受保护）"));
        }
        let mask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: 1,
            ControlMask: mask,
            StateMask: if enabled { mask } else { 0 },
        };
        let rc = SetProcessInformation(
            h,
            ProcessPowerThrottling,
            &state as *const PROCESS_POWER_THROTTLING_STATE as *const c_void,
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
        let err = std::io::Error::last_os_error();
        CloseHandle(h);
        if rc != 0 {
            Ok(())
        } else {
            Err(format!("设置效率模式失败: {err}"))
        }
    }
}

pub fn set_priority(pid: u32, class_name: &str) -> Result<(), String> {
    let class = match class_name {
        "high" => HIGH_PRIORITY_CLASS,
        "above" => ABOVE_NORMAL_PRIORITY_CLASS,
        "below" => BELOW_NORMAL_PRIORITY_CLASS,
        "normal" => NORMAL_PRIORITY_CLASS,
        _ => return Err("不支持的优先级".into()),
    };
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return Err(format!("无法调整进程 {pid} 的优先级（权限不足或进程受保护）"));
        }
        let rc = SetPriorityClass(h, class);
        let err = std::io::Error::last_os_error();
        CloseHandle(h);
        if rc != 0 {
            Ok(())
        } else {
            Err(format!("设置优先级失败: {err}"))
        }
    }
}

pub fn kill_process(pid: u32) -> Result<(), String> {
    if pid <= 4 || pid == std::process::id() {
        return Err("受保护的系统进程或自身进程不可结束".into());
    }
    // 双重校验：按实时映像名、系统目录与服务会话，避免缓存过期或 PID 复用导致误杀系统进程
    let exe = unsafe { process_exe(pid) };
    if !exe.is_empty() {
        let base = std::path::Path::new(&exe)
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if is_protected_name(&base) {
            return Err(format!("{base} 是受保护的系统进程，禁止结束"));
        }
        let sys_root = crate::util::env_path("SystemRoot").to_string_lossy().to_lowercase();
        if !sys_root.is_empty() && exe.to_lowercase().starts_with(&sys_root) {
            return Err("Windows 系统目录中的进程受保护，禁止结束".into());
        }
    }
    unsafe {
        let mut session_id: u32 = 0;
        if windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(pid, &mut session_id) != 0 && session_id == 0 {
            return Err("会话 0 中的系统服务进程不可结束".into());
        }
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return Err("无法结束该进程（权限不足或进程受保护）".into());
        }
        let rc = TerminateProcess(h, 1);
        CloseHandle(h);
        if rc != 0 {
            Ok(())
        } else {
            Err("结束进程失败".into())
        }
    }
}

fn compute_summary(cache: &ProcessCache, state: &AppState) -> ProcessSummary {
    let fg = state.foreground.lock().map(|f| f.pid).unwrap_or(0);
    let game_pid = state.scene.lock().map(|s| s.game.pid).unwrap_or(0);
    ProcessSummary {
        total: cache.items.len() as u32,
        eco: cache.items.values().filter(|p| p.eco).count() as u32,
        foreground_pid: fg,
        game_pid,
    }
}

/// 基于当前缓存与前台/场景状态生成摘要（不触发新的进程扫描）。
pub fn current_summary(state: &AppState) -> ProcessSummary {
    let cache = state.process_cache.lock().unwrap_or_else(|e| e.into_inner());
    compute_summary(&cache, state)
}

/// 增量核对进程缓存：仅在事件、手动刷新、规则变化或低频对账时调用，不按秒全量扫描。
pub fn reconcile(state: &Arc<AppState>) -> ProcessDelta {
    // 同一时刻只允许一个扫描者，避免重复刷新与并发覆盖
    let _serial = state.reconcile_lock.lock().unwrap_or_else(|e| e.into_inner());
    let (mut sys, was_initialized, old_priorities, mut eco_managed) = {
        let mut cache = state.process_cache.lock().unwrap_or_else(|e| e.into_inner());
        let sys = cache.sys.take();
        let priorities: HashMap<u32, String> = cache.items.iter().map(|(pid, p)| (*pid, p.priority.clone())).collect();
        (sys, cache.initialized, priorities, cache.eco_managed.clone())
    };
    let mut sys = match sys.take() {
        Some(s) => s,
        None => match System::new() {
            Ok(s) => s,
            Err(_) => return ProcessDelta::default(),
        },
    };

    // 在缓存锁之外完成耗时扫描与首次采样等待，期间 current_summary / full_process_list 不被阻塞
    sys.refresh_processes(ProcessesToUpdate::All, true);
    if !was_initialized {
        std::thread::sleep(Duration::from_millis(220));
        sys.refresh_processes(ProcessesToUpdate::All, true);
    }
    let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
    let game_pid = state.scene.lock().map(|s| s.game.pid).unwrap_or(0);
    let rules_guard = state.rules.read().unwrap_or_else(|e| e.into_inner());
    let rules = &*rules_guard;
    let own_pid = std::process::id();

    let mut new_items: HashMap<u32, ProcessInfo> = HashMap::with_capacity(sys.processes().len());
    for (pid, proc_) in sys.processes() {
        let pid_u = pid.as_u32();
        let name = proc_.name().to_string_lossy().to_string();
        let exe = {
            let e = proc_.exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            if e.is_empty() { String::new() } else { e }
        };
        let protected = pid_u <= 4 || pid_u == own_pid || is_protected_name(&name);
        let is_foreground = pid_u == fg.pid && !protected;
        let is_game = pid_u == game_pid || crate::game::match_game_exe(rules, &exe, &name, &fg.title, pid_u == fg.pid).is_some();
        let eco = eco_managed.contains(&pid_u);
        let status = if is_game {
            "game"
        } else if is_foreground {
            "foreground"
        } else if eco {
            "eco"
        } else if protected {
            "system"
        } else {
            "normal"
        };
        // 优先级变化很少：已知 PID 直接复用上次结果，避免每轮对全部进程 OpenProcess/GetPriorityClass
        let priority = old_priorities
            .get(&pid_u)
            .cloned()
            .unwrap_or_else(|| unsafe { process_priority(pid_u) });
        let info = ProcessInfo {
            pid: pid_u,
            name,
            exe,
            cpu: ((proc_.cpu_usage().clamp(0.0, 100.0) * 10.0).round()) / 10.0,
            memory_mb: ((proc_.memory() as f32 / 1_048_576.0) * 10.0).round() / 10.0,
            is_foreground,
            is_game,
            eco,
            protected,
            status: status.into(),
            priority,
        };
        new_items.insert(pid_u, info);
    }
    // 清理已退出进程的管理记录
    eco_managed.retain(|pid| new_items.contains_key(pid));

    let mut cache = state.process_cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.sys = Some(sys);
    cache.initialized = true;
    cache.eco_managed = eco_managed;

    let mut updated = Vec::new();
    let mut removed = Vec::new();
    for pid in cache.items.keys() {
        if !new_items.contains_key(pid) {
            removed.push(*pid);
        }
    }
    for (pid, info) in new_items.iter() {
        match cache.items.get(pid) {
            Some(old) => {
                let changed = (old.cpu - info.cpu).abs() >= 0.1
                    || (old.memory_mb - info.memory_mb).abs() >= 0.2
                    || old.is_foreground != info.is_foreground
                    || old.is_game != info.is_game
                    || old.eco != info.eco
                    || old.protected != info.protected
                    || old.priority != info.priority
                    || old.name != info.name
                    || old.status != info.status;
                if changed {
                    updated.push(info.clone());
                }
            }
            None => updated.push(info.clone()),
        }
    }
    cache.items = new_items;
    cache.last_full = now_ms();
    let summary = compute_summary(&cache, state);
    ProcessDelta { updated, removed, ts: now_ms(), summary }
}

pub fn full_process_list(state: &AppState) -> Vec<ProcessInfo> {
    state.process_cache.lock().map(|c| c.sorted_items()).unwrap_or_default()
}

pub fn apply_eco_to_pid(state: &Arc<AppState>, pid: u32, enabled: bool) -> Result<ProcessInfo, String> {
    let (name, protected) = {
        let cache = state.process_cache.lock().map_err(|_| "缓存不可用".to_string())?;
        match cache.items.get(&pid) {
            Some(p) => (p.name.clone(), p.protected),
            None => return Err("进程不存在或缓存未刷新".into()),
        }
    };
    if protected {
        return Err("受保护的系统进程不支持效率模式".into());
    }
    if enabled && is_eco_skip_name(&name) {
        return Err("该进程负责系统界面/安全/音频，已跳过".into());
    }
    set_eco_qos(pid, enabled)?;
    let mut cache = state.process_cache.lock().map_err(|_| "缓存不可用".to_string())?;
    if enabled {
        cache.eco_managed.insert(pid);
    } else {
        cache.eco_managed.remove(&pid);
    }
    if let Some(p) = cache.items.get_mut(&pid) {
        p.eco = enabled;
        p.status = if p.is_game {
            "game".into()
        } else if p.is_foreground {
            "foreground".into()
        } else if enabled {
            "eco".into()
        } else if p.protected {
            "system".into()
        } else {
            "normal".into()
        };
        Ok(p.clone())
    } else {
        Err("进程已退出".into())
    }
}

/// 后台能效：给非前台、非游戏、非关键进程开启 EcoQoS；关闭时恢复所有由本程序接管的进程。
pub fn apply_background_eco(state: &Arc<AppState>, enabled: bool) -> (usize, ProcessDelta) {
    let candidates: Vec<(u32, String)> = {
        let cache = match state.process_cache.lock() {
            Ok(c) => c,
            Err(_) => return (0, ProcessDelta::default()),
        };
        cache
            .items
            .values()
            .filter(|p| {
                !p.protected && !p.is_foreground && !p.is_game && !p.eco && !is_eco_skip_name(&p.name)
            })
            .map(|p| (p.pid, p.name.clone()))
            .collect()
    };
    let mut count = 0usize;
    let mut newly: Vec<u32> = Vec::new();
    if enabled {
        for (pid, _) in &candidates {
            if set_eco_qos(*pid, true).is_ok() {
                count += 1;
                newly.push(*pid);
            }
        }
    } else {
        let managed: Vec<u32> = state.process_cache.lock().map(|c| c.eco_managed.iter().copied().collect()).unwrap_or_default();
        for pid in &managed {
            let _ = set_eco_qos(*pid, false);
            count += 1;
        }
    }
    // 立即更新缓存状态，供 UI 增量刷新（批量更新，避免逐进程反复加锁）
    let mut updated = Vec::new();
    let summary = if let Ok(mut cache) = state.process_cache.lock() {
        if enabled {
            cache.eco_managed.extend(newly);
        } else {
            cache.eco_managed.clear();
        }
        let managed_now = cache.eco_managed.clone();
        for p in cache.items.values_mut() {
            let should = managed_now.contains(&p.pid);
            if p.eco != should {
                p.eco = should;
                p.status = if p.is_game {
                    "game".into()
                } else if p.is_foreground {
                    "foreground".into()
                } else if should {
                    "eco".into()
                } else if p.protected {
                    "system".into()
                } else {
                    "normal".into()
                };
                updated.push(p.clone());
            }
        }
        compute_summary(&cache, state)
    } else {
        ProcessSummary::default()
    };
    (count, ProcessDelta { updated, removed: vec![], ts: now_ms(), summary })
}

pub fn clear_all_eco(state: &Arc<AppState>) {
    let managed: Vec<u32> = state.process_cache.lock().map(|c| c.eco_managed.iter().copied().collect()).unwrap_or_default();
    for pid in managed {
        let _ = set_eco_qos(pid, false);
    }
    if let Ok(mut cache) = state.process_cache.lock() {
        cache.eco_managed.clear();
        for p in cache.items.values_mut() {
            if p.eco {
                p.eco = false;
                p.status = if p.is_game {
                    "game".into()
                } else if p.is_foreground {
                    "foreground".into()
                } else if p.protected {
                    "system".into()
                } else {
                    "normal".into()
                };
            }
        }
    }
}

/// 内存优先级常量（对应 MEMORY_PRIORITY 枚举）：1 最低，5 默认
pub const MEMORY_PRIORITY_VERY_LOW: u32 = 1;
pub const MEMORY_PRIORITY_NORMAL: u32 = 5;

/// 后台内存管控最小工作集门槛：过小的进程回收收益低且会增加调度开销
const MEMORY_CONTROL_MIN_MB: f32 = 40.0;

/// 不适合做内存管控的进程名特征：显卡/录制/覆盖层/安全/音频等驱动或外壳组件
const MEMORY_CONTROL_SKIP_FRAGMENTS: &[&str] = &[
    "overlay", "obs64", "obs32", "rtss", "afterburner", "nvcontainer", "nvsphelper", "nvidia",
    "radeon", "igfx", "defender", "msmpeng", "audio", "wallpaper",
];

/// 仅对第三方后台程序做内存管控：排除 Windows 系统目录、商店应用与驱动/覆盖层组件
fn is_memory_control_candidate(name: &str, exe: &str) -> bool {
    if name.is_empty() || exe.is_empty() || is_eco_skip_name(name) {
        return false;
    }
    let lower_name = name.to_lowercase();
    if MEMORY_CONTROL_SKIP_FRAGMENTS.iter().any(|f| lower_name.contains(f)) {
        return false;
    }
    let lower_exe = exe.to_lowercase();
    if lower_exe.contains("\\windowsapps\\") || lower_exe.contains("\\programdata\\microsoft\\windows defender\\") {
        return false;
    }
    let sys_root = crate::util::env_path("SystemRoot").to_string_lossy().to_lowercase();
    if !sys_root.is_empty() {
        let prefix = if sys_root.ends_with('\\') { sys_root.clone() } else { format!("{sys_root}\\") };
        if lower_exe.starts_with(&prefix) {
            return false;
        }
    }
    true
}

fn is_trim_eligible(p: &ProcessInfo, own_pid: u32) -> bool {
    !p.protected
        && !p.is_foreground
        && !p.is_game
        && p.pid != own_pid
        && p.memory_mb >= MEMORY_CONTROL_MIN_MB
        && is_memory_control_candidate(&p.name, &p.exe)
}

fn process_image_name(pid: u32) -> String {
    crate::util::exe_name(&unsafe { process_exe(pid) })
}

/// 后台内存管控：对符合条件的第三方后台进程把内存优先级降到最低并回收工作集。
/// 只是让系统优先换出这些进程的内存页（需要时按需换回），不挂起、不结束进程，数据与响应不受影响。
/// `tracked` 记录 (pid, 进程名, 原始内存优先级) 供退出游戏模式时恢复原优先级。
/// 返回 (本次降级数, 本次回收工作集数)。
pub fn apply_background_memory_control(state: &Arc<AppState>, tracked: &mut Vec<(u32, String, u32)>) -> (u32, u32) {
    let own_pid = std::process::id();
    let candidates: Vec<(u32, String)> = {
        let Ok(cache) = state.process_cache.lock() else { return (0, 0) };
        cache
            .items
            .values()
            .filter(|p| is_trim_eligible(p, own_pid))
            .map(|p| (p.pid, p.name.clone()))
            .collect()
    };
    let mut lowered = 0u32;
    let mut trimmed = 0u32;
    // 清理已退出进程的跟踪记录，避免长时间游戏后待恢复列表持续累积
    tracked.retain(|(pid, name, _)| process_image_name(*pid) == name.to_lowercase());
    for (pid, name) in candidates {
        unsafe {
            let h = OpenProcess(
                PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            );
            if h.is_null() {
                continue;
            }
            let mut info = MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY_NORMAL };
            let got = GetProcessInformation(
                h,
                ProcessMemoryPriority,
                &mut info as *mut MEMORY_PRIORITY_INFORMATION as *mut c_void,
                size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            ) != 0;
            let original = if got && info.MemoryPriority > 0 { info.MemoryPriority } else { MEMORY_PRIORITY_NORMAL };
            if original > MEMORY_PRIORITY_VERY_LOW {
                let target = MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY_VERY_LOW };
                if SetProcessInformation(
                    h,
                    ProcessMemoryPriority,
                    &target as *const MEMORY_PRIORITY_INFORMATION as *const c_void,
                    size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
                ) != 0
                {
                    lowered = lowered.saturating_add(1);
                    if !tracked.iter().any(|(p, _, _)| *p == pid) {
                        tracked.push((pid, name, original));
                    }
                }
            }
            if SetProcessWorkingSetSize(h, usize::MAX, usize::MAX) != 0 {
                trimmed = trimmed.saturating_add(1);
            }
            CloseHandle(h);
        }
    }
    (lowered, trimmed)
}

/// 退出游戏模式时恢复被降级进程的内存优先级；先校验进程名避免 PID 复用误改其他进程。
/// 返回成功恢复的数量。
pub fn restore_memory_priorities(tracked: &[(u32, String, u32)]) -> usize {
    let mut restored = 0usize;
    for (pid, name, original) in tracked {
        if process_image_name(*pid) != name.to_lowercase() {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid);
            if h.is_null() {
                continue;
            }
            let target = MEMORY_PRIORITY_INFORMATION { MemoryPriority: (*original).clamp(1, 5) };
            if SetProcessInformation(
                h,
                ProcessMemoryPriority,
                &target as *const MEMORY_PRIORITY_INFORMATION as *const c_void,
                size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            ) != 0
            {
                restored += 1;
            }
            CloseHandle(h);
        }
    }
    restored
}

pub fn refresh_foreground_info(state: &AppState) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut title_buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let title = if len > 0 { from_wide(&title_buf[..len as usize]) } else { String::new() };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return false;
        }
        // 本程序位于前台时不覆盖当前场景信息
        if pid == std::process::id() {
            return false;
        }
        let exe = process_exe(pid);
        let name = if exe.is_empty() {
            "unknown.exe".to_string()
        } else {
            std::path::Path::new(&exe)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "unknown.exe".into())
        };
        let next = ForegroundInfo { pid, name, title, exe, hwnd: hwnd as isize };
        let mut fg = state.foreground.lock().unwrap_or_else(|e| e.into_inner());
        let changed = fg.pid != next.pid || fg.title != next.title || fg.exe != next.exe;
        if changed {
            *fg = next;
        }
        changed
    }
}

static FOREGROUND_PENDING: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        FOREGROUND_PENDING.store(true, Ordering::Release);
    }
}

pub fn start_foreground_watcher<F: Fn(AppEvent) + Send + Sync + 'static>(state: Arc<AppState>, send: Arc<F>) {
    // 先同步一次，保证启动时场景正确
    refresh_foreground_info(&state);
    let hook_state = state.clone();
    std::thread::Builder::new()
        .name("minima-winevent".into())
        .spawn(move || unsafe {
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            // 独立消息循环，仅接收前台切换事件；即便 Hook 失败也不影响下方的轻量兜底检查
            let mut msg: MSG = std::mem::zeroed();
            loop {
                if hook_state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                let ret = windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1 /* PM_REMOVE */);
                if ret != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                } else {
                    std::thread::sleep(Duration::from_millis(120));
                }
            }
            if !hook.is_null() {
                UnhookWinEvent(hook);
            }
        })
        .ok();

    std::thread::Builder::new()
        .name("minima-foreground".into())
        .spawn(move || {
            let mut last_check = 0u64;
            loop {
                if state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                let now = now_ms();
                let pending = FOREGROUND_PENDING.swap(false, Ordering::AcqRel);
                // 事件触发时立即处理；另外每 1.2 秒做一次极轻量的 GetForegroundWindow 兜底
                if pending || now.saturating_sub(last_check) >= 1200 {
                    last_check = now;
                    if refresh_foreground_info(&state) {
                        send(AppEvent::Action("foreground.changed".into()));
                    }
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_processes_are_protected() {
        for n in ["svchost.exe", "conhost.exe", "taskhostw.exe", "runtimebroker.exe", "lsass.exe"] {
            assert!(is_protected_name(n), "{n} should be protected");
        }
        assert!(!is_protected_name("notepad.exe"));
        assert!(kill_process(4).is_err());
        assert!(kill_process(std::process::id()).is_err());
    }

    #[test]
    fn priority_names_are_readable() {
        assert!(!priority_name(0x20).is_empty());
        assert!(!priority_name(0x80).is_empty());
        assert!(!priority_name(0x4000).is_empty());
    }

    #[test]
    fn eco_skip_names_are_case_insensitive() {
        assert!(is_eco_skip_name("Explorer.EXE"));
        assert!(is_eco_skip_name("minima.exe"));
        assert!(!is_eco_skip_name("WeChat.exe"));
        assert!(is_protected_name("SVCHOST.EXE"));
        assert!(!is_protected_name("wechat.exe"));
    }

    #[test]
    fn memory_control_only_targets_third_party_background_apps() {
        assert!(is_memory_control_candidate("WeChat.exe", "C:\\Program Files\\Tencent\\WeChat\\WeChat.exe"));
        assert!(!is_memory_control_candidate("svchost.exe", "C:\\Windows\\System32\\svchost.exe"));
        assert!(!is_memory_control_candidate("explorer.exe", "C:\\Windows\\explorer.exe"));
        assert!(!is_memory_control_candidate("NVIDIA Overlay.exe", "C:\\Program Files\\NVIDIA Corporation\\NVIDIA Overlay\\NVIDIA Overlay.exe"));
        assert!(!is_memory_control_candidate("obs64.exe", "C:\\Program Files\\obs-studio\\bin\\64bit\\obs64.exe"));
        assert!(!is_memory_control_candidate("WindowsTerminal.exe", "C:\\Program Files\\WindowsApps\\Microsoft.WindowsTerminal_1.22\\WindowsTerminal.exe"));
        assert!(!is_memory_control_candidate("", "C:\\Program Files\\App\\app.exe"));
        assert!(!is_memory_control_candidate("WeChat.exe", ""));
        let base = ProcessInfo {
            pid: 1234,
            name: "WeChat.exe".into(),
            exe: "C:\\Program Files\\Tencent\\WeChat\\WeChat.exe".into(),
            cpu: 0.5,
            memory_mb: 200.0,
            is_foreground: false,
            is_game: false,
            eco: false,
            protected: false,
            status: "normal".into(),
            priority: "normal".into(),
        };
        assert!(is_trim_eligible(&base, 9999));
        let mut fg = base.clone();
        fg.is_foreground = true;
        assert!(!is_trim_eligible(&fg, 9999), "前台进程不应被管控");
        let mut game = base.clone();
        game.is_game = true;
        assert!(!is_trim_eligible(&game, 9999), "游戏进程不应被管控");
        let mut small = base.clone();
        small.memory_mb = 12.0;
        assert!(!is_trim_eligible(&small, 9999), "低于门槛的小进程不回收");
        assert!(!is_trim_eligible(&base, 1234), "自身进程不回收");
    }
}
