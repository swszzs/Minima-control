//! 内存占用、工作集修剪与待机列表清理。
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Arc;

use serde_json::{json, Value};
use sysinfo::{Disks, System};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::SetSystemFileCacheSize;
use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_QUOTA,
};

use crate::processes::ECO_SKIP_NAMES;
use crate::state::AppState;
use crate::util::{is_admin, wide};

/// SystemMemoryListInformation = 0x50
const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 0x50;
/// MEMORY_LIST_COMMAND 枚举值，与 Mem Reduct 使用的底层命令一致
const MEMORY_EMPTY_WORKING_SETS: u32 = 2;
const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;

pub(crate) const DEFAULT_MEMORY_METHODS: &[&str] = &["trimWorkingSets", "emptyFileCache", "purgeLowPriority"];
const ALL_MEMORY_METHODS: &[&str] = &[
    "trimWorkingSets",
    "emptyWorkingSets",
    "emptyFileCache",
    "flushModified",
    "purgeLowPriority",
    "purgeStandby",
];

#[derive(Debug, Clone, Default)]
pub struct BoostOptions {
    /// 回收后台进程工作集（逐进程 SetProcessWorkingSetSize，安全模式）
    pub trim_working_sets: bool,
    /// 清空全部进程工作集（NtSetSystemInformation MemoryEmptyWorkingSets，对应 Mem Reduct 的 Working set）
    pub empty_working_sets: bool,
    /// 清空系统文件缓存（SetSystemFileCacheSize）
    pub empty_file_cache: bool,
    /// 刷新已修改页面列表（MemoryFlushModifiedList）
    pub flush_modified: bool,
    /// 清空低优先级待机列表（MemoryPurgeLowPriorityStandbyList）
    pub purge_low_priority: bool,
    /// 清空待机列表（MemoryPurgeStandbyList）
    pub purge_standby: bool,
}

impl BoostOptions {
    pub fn from_keys(keys: &[String]) -> Self {
        let has = |k: &str| keys.iter().any(|x| x.eq_ignore_ascii_case(k));
        BoostOptions {
            trim_working_sets: has("trimWorkingSets"),
            empty_working_sets: has("emptyWorkingSets"),
            empty_file_cache: has("emptyFileCache"),
            flush_modified: has("flushModified"),
            purge_low_priority: has("purgeLowPriority"),
            purge_standby: has("purgeStandby"),
        }
    }

    pub fn any(&self) -> bool {
        self.trim_working_sets
            || self.empty_working_sets
            || self.empty_file_cache
            || self.flush_modified
            || self.purge_low_priority
            || self.purge_standby
    }
}

/// 清洗设置中保存的清理项，仅保留支持的键并保证至少有一项
/// 判断自动内存清理是否应当触发，返回触发原因（用于日志与事件）
pub(crate) fn auto_clean_trigger(settings: &crate::core::Settings, now_ms: u64, last_ms: u64, mem_percent: f32) -> Option<String> {
    if !settings.auto_memory_clean || !settings.modules.memory || settings.memory_clean_methods.is_empty() {
        return None;
    }
    // 30 秒冷却，避免内存持续高于阈值时反复清理
    if now_ms.saturating_sub(last_ms) < 30_000 {
        return None;
    }
    if settings.memory_clean_threshold > 0 && mem_percent >= settings.memory_clean_threshold as f32 {
        return Some(format!("内存占用 {:.0}% 达到阈值 {}%", mem_percent, settings.memory_clean_threshold));
    }
    if settings.memory_clean_interval_min > 0 && now_ms.saturating_sub(last_ms) >= settings.memory_clean_interval_min * 60_000 {
        return Some(format!("到达定时清理间隔 {} 分钟", settings.memory_clean_interval_min));
    }
    None
}

pub(crate) fn sanitize_method_keys(keys: &[String]) -> Vec<String> {
    // 显式空列表表示所有清理方式开关关闭，不再回退到推荐项
    if keys.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for k in keys {
        if ALL_MEMORY_METHODS.iter().any(|x| x.eq_ignore_ascii_case(k)) && !out.iter().any(|x| x.eq_ignore_ascii_case(k)) {
            out.push(k.clone());
        }
    }
    if out.is_empty() {
        out = DEFAULT_MEMORY_METHODS.iter().map(|s| s.to_string()).collect();
    }
    out
}

pub fn info(state: &AppState) -> Value {
    let m = state.metrics.lock().map(|x| x.clone()).unwrap_or_default();
    let mut cached_gb = 0.0f32;
    let mut commit_used = 0.0f32;
    let mut commit_limit = 0.0f32;
    unsafe {
        let mut pi: PERFORMANCE_INFORMATION = std::mem::zeroed();
        pi.cb = size_of::<PERFORMANCE_INFORMATION>() as u32;
        if GetPerformanceInfo(&mut pi, pi.cb) != 0 {
            let page = pi.PageSize as f32 / 1_073_741_824.0;
            cached_gb = pi.SystemCache as f32 * page;
            commit_used = pi.CommitTotal as f32 * page;
            commit_limit = pi.CommitLimit as f32 * page;
        }
    }
    let mut procs: Vec<Value> = state
        .process_cache
        .lock()
        .map(|c| {
            let mut v: Vec<_> = c.items.values().cloned().collect();
            v.sort_by(|a, b| b.memory_mb.partial_cmp(&a.memory_mb).unwrap_or(std::cmp::Ordering::Equal));
            v.into_iter()
                .take(10)
                .map(|p| json!({ "pid": p.pid, "name": p.name, "memoryMb": p.memory_mb, "cpu": p.cpu, "protected": p.protected, "status": p.status }))
                .collect()
        })
        .unwrap_or_default();
    procs.truncate(10);
    let disks: Vec<Value> = Disks::new_with_refreshed_list()
        .map(|d| {
            d.iter()
                .map(|disk| {
                    let total = disk.total_space() as f64 / 1_073_741_824.0;
                    let avail = disk.available_space() as f64 / 1_073_741_824.0;
                    json!({
                        "mount": disk.mount_point().to_string_lossy(),
                        "name": disk.name().to_string_lossy(),
                        "totalGb": (total * 10.0).round() / 10.0,
                        "freeGb": (avail * 10.0).round() / 10.0,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "totalGb": m.mem_total_gb,
        "usedGb": m.mem_used_gb,
        "percent": m.mem_percent,
        "cachedGb": (cached_gb * 10.0).round() / 10.0,
        "commitUsedGb": (commit_used * 10.0).round() / 10.0,
        "commitLimitGb": (commit_limit * 10.0).round() / 10.0,
        "topProcesses": procs,
        "disks": disks,
        "isAdmin": is_admin(),
    })
}

fn trim_working_sets(state: &Arc<AppState>) -> u32 {
    let candidates: Vec<(u32, String, f32)> = state
        .process_cache
        .lock()
        .map(|c| {
            c.items
                .values()
                .filter(|p| {
                    let n = p.name.to_lowercase();
                    !p.protected
                        && !p.is_foreground
                        && !p.is_game
                        && p.pid != std::process::id()
                        && p.memory_mb >= 25.0
                        && !ECO_SKIP_NAMES.contains(&n.as_str())
                })
                .map(|p| (p.pid, p.name.clone(), p.memory_mb))
                .collect()
        })
        .unwrap_or_default();
    let mut trimmed = 0u32;
    for (pid, _, _mem_mb) in candidates {
        unsafe {
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                continue;
            }
            let ok = SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
            CloseHandle(h);
            if ok != 0 {
                trimmed += 1;
            }
        }
    }
    trimmed
}

/// 为当前进程令牌启用指定特权（Mem Reduct 同样依赖 SeProfileSingleProcessPrivilege 与 SeIncreaseQuotaPrivilege）
fn enable_privilege(privilege: &str) -> Result<(), String> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err("无法打开当前进程令牌".into());
        }
        let mut luid: windows_sys::Win32::Foundation::LUID = std::mem::zeroed();
        let priv_name = wide(privilege);
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) == 0 {
            CloseHandle(token);
            return Err(format!("无法查询 {privilege} 权限"));
        }
        let mut tp: TOKEN_PRIVILEGES = std::mem::zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Luid = luid;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        windows_sys::Win32::Foundation::SetLastError(0);
        let adjusted = AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        let last = std::io::Error::last_os_error();
        CloseHandle(token);
        if adjusted == 0 {
            return Err(format!("启用 {privilege} 权限失败: {last}"));
        }
        // AdjustTokenPrivileges 成功但未实际授予时 GetLastError 返回 ERROR_NOT_ALL_ASSIGNED，必须视为失败
        const ERROR_NOT_ALL_ASSIGNED: i32 = 1300;
        if last.raw_os_error() == Some(ERROR_NOT_ALL_ASSIGNED) {
            return Err(format!("当前账户未被授予 {privilege} 所需权限（ERROR_NOT_ALL_ASSIGNED）"));
        }
        Ok(())
    }
}

/// 调用 NtSetSystemInformation(SystemMemoryListInformation, command) 执行系统内存列表清理
fn run_memory_list_command(command: u32) -> Result<(), String> {
    if !is_admin() {
        return Err("需要管理员权限".into());
    }
    enable_privilege("SeProfileSingleProcessPrivilege")?;
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        if ntdll.is_null() {
            return Err("无法加载 ntdll".into());
        }
        let proc_name = std::ffi::CString::new("NtSetSystemInformation").unwrap();
        let addr = GetProcAddress(ntdll, proc_name.as_ptr() as *const u8);
        let Some(func) = addr else {
            return Err("无法定位 NtSetSystemInformation".into());
        };
        let func: unsafe extern "system" fn(u32, *mut c_void, u32) -> i32 = std::mem::transmute(func);
        let mut cmd = command;
        let status = func(SYSTEM_MEMORY_LIST_INFORMATION, &mut cmd as *mut u32 as *mut c_void, 4);
        if status >= 0 {
            Ok(())
        } else {
            Err(format!("NTSTATUS 0x{:08X}", status as u32))
        }
    }
}

fn empty_system_file_cache() -> Result<(), String> {
    if !is_admin() {
        return Err("需要管理员权限".into());
    }
    enable_privilege("SeIncreaseQuotaPrivilege")?;
    unsafe {
        if SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) != 0 {
            Ok(())
        } else {
            Err(format!("SetSystemFileCacheSize 失败: {}", std::io::Error::last_os_error()))
        }
    }
}

fn method_row(key: &str, label: &str, ok: bool, message: String) -> Value {
    json!({ "key": key, "label": label, "ok": ok, "message": message })
}

pub fn boost(state: &Arc<AppState>, opts: &BoostOptions) -> Result<Value, String> {
    if state.scene.lock().map(|s| s.game_mode).unwrap_or(false) {
        return Err("游戏模式中已暂停内存加速，避免引起游戏卡顿；请先退出游戏模式".into());
    }
    if !opts.any() {
        return Err("请至少选择一种内存优化方式".into());
    }
    let mut sys = System::new().map_err(|e| format!("初始化系统信息失败: {e}"))?;
    sys.refresh_memory();
    let before = sys.used_memory() as f32 / 1_073_741_824.0;
    let mut trimmed = 0u32;
    let mut standby_ok = false;
    let mut standby_msg: Option<String> = None;
    let mut methods: Vec<Value> = Vec::new();
    let mut failed: Vec<String> = Vec::new();

    if opts.trim_working_sets {
        trimmed = trim_working_sets(state);
        let ok = trimmed > 0;
        let msg = if ok { format!("回收 {trimmed} 个后台进程") } else { "没有可回收的后台进程".into() };
        if !ok {
            failed.push(msg.clone());
        }
        methods.push(method_row("trimWorkingSets", "回收后台进程工作集", ok, msg));
    }
    if opts.empty_working_sets {
        match run_memory_list_command(MEMORY_EMPTY_WORKING_SETS) {
            Ok(_) => methods.push(method_row("emptyWorkingSets", "清空全部进程工作集", true, "已通知内存管理器裁剪全部进程工作集".into())),
            Err(e) => {
                let msg = format!("清空全部进程工作集失败：{e}");
                failed.push(msg.clone());
                methods.push(method_row("emptyWorkingSets", "清空全部进程工作集", false, msg));
            }
        }
    }
    if opts.empty_file_cache {
        match empty_system_file_cache() {
            Ok(_) => methods.push(method_row("emptyFileCache", "清空系统文件缓存", true, "已清空系统文件缓存".into())),
            Err(e) => {
                let msg = format!("清空系统文件缓存失败：{e}");
                failed.push(msg.clone());
                methods.push(method_row("emptyFileCache", "清空系统文件缓存", false, msg));
            }
        }
    }
    if opts.flush_modified {
        match run_memory_list_command(MEMORY_FLUSH_MODIFIED_LIST) {
            Ok(_) => methods.push(method_row("flushModified", "刷新已修改页面列表", true, "已将已修改页面写回并释放".into())),
            Err(e) => {
                let msg = format!("刷新已修改页面列表失败：{e}");
                failed.push(msg.clone());
                methods.push(method_row("flushModified", "刷新已修改页面列表", false, msg));
            }
        }
    }
    if opts.purge_low_priority {
        match run_memory_list_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST) {
            Ok(_) => methods.push(method_row("purgeLowPriority", "清空低优先级待机列表", true, "已清空低优先级待机列表".into())),
            Err(e) => {
                let msg = format!("清空低优先级待机列表失败：{e}");
                failed.push(msg.clone());
                methods.push(method_row("purgeLowPriority", "清空低优先级待机列表", false, msg));
            }
        }
    }
    if opts.purge_standby {
        match run_memory_list_command(MEMORY_PURGE_STANDBY_LIST) {
            Ok(_) => {
                standby_ok = true;
                methods.push(method_row("purgeStandby", "清空待机列表", true, "已清空待机列表".into()));
            }
            Err(e) => {
                let msg = format!("清空待机列表失败：{e}");
                standby_msg = Some(msg.clone());
                failed.push(msg.clone());
                methods.push(method_row("purgeStandby", "清空待机列表", false, msg));
            }
        }
    }
    let succeeded = methods.iter().filter(|m| m.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)).count();
    if succeeded == 0 {
        return Err(if failed.is_empty() { "没有可优化的内存项目".into() } else { failed.join("；") });
    }
    std::thread::sleep(std::time::Duration::from_millis(350));
    sys.refresh_memory();
    let after = sys.used_memory() as f32 / 1_073_741_824.0;
    let freed_mb = ((before - after).max(0.0) * 1024.0 * 10.0).round() / 10.0;
    Ok(json!({
        "beforeUsedGb": (before * 100.0).round() / 100.0,
        "afterUsedGb": (after * 100.0).round() / 100.0,
        "freedMb": freed_mb,
        "trimmed": trimmed,
        "standbyPurged": standby_ok,
        "standbyMessage": standby_msg,
        "methods": methods,
        "note": "内存加速会按所选项目回收工作集、系统文件缓存与待机/页面列表；Windows 会按需重新载入页面，属正常现象。",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_method_keys_filters_and_falls_back() {
        let keys = vec!["emptyFileCache".to_string(), "bad".into(), "emptyFileCache".into(), "purgeStandby".into()];
        assert_eq!(sanitize_method_keys(&keys), vec!["emptyFileCache", "purgeStandby"]);
        assert!(sanitize_method_keys(&[]).is_empty(), "空列表表示全部关闭");
        let fallback = sanitize_method_keys(&["bad".into()]);
        let expected: Vec<String> = DEFAULT_MEMORY_METHODS.iter().map(|s| s.to_string()).collect();
        assert_eq!(fallback, expected);
    }

    #[test]
    fn boost_options_from_keys_maps_all() {
        let keys: Vec<String> = ALL_MEMORY_METHODS.iter().map(|s| s.to_string()).collect();
        let o = BoostOptions::from_keys(&keys);
        assert!(o.trim_working_sets && o.empty_working_sets && o.empty_file_cache && o.flush_modified && o.purge_low_priority && o.purge_standby);
        assert!(!BoostOptions::from_keys(&["unknown".into()]).any());
    }

    #[test]
    fn auto_clean_trigger_respects_threshold_interval_and_cooldown() {
        let mut s = crate::core::Settings::default();
        s.auto_memory_clean = false;
        assert!(auto_clean_trigger(&s, 1_000_000, 0, 99.0).is_none());
        s.modules.memory = true;
        s.auto_memory_clean = true;
        s.memory_clean_methods = DEFAULT_MEMORY_METHODS.iter().map(|x| x.to_string()).collect();
        s.memory_clean_threshold = 90;
        s.memory_clean_interval_min = 30;
        assert!(auto_clean_trigger(&s, 10_000, 0, 99.0).is_none(), "冷却期内不应触发");
        assert!(auto_clean_trigger(&s, 100_000, 0, 92.0).unwrap().contains("阈值"));
        assert!(auto_clean_trigger(&s, 31 * 60_000, 0, 50.0).unwrap().contains("间隔"));
        assert!(auto_clean_trigger(&s, 60_000, 0, 50.0).is_none());
        s.memory_clean_threshold = 0;
        s.memory_clean_interval_min = 0;
        assert!(auto_clean_trigger(&s, 100_000_000, 0, 99.0).is_none());
    }

    #[test]
    #[ignore = "需要管理员权限并在实机执行系统内存清理"]
    fn live_memory_clean_commands() {
        if !is_admin() {
            eprintln!("skip live_memory_clean_commands: 非管理员");
            return;
        }
        let cases: Vec<(&str, Result<(), String>)> = vec![
            ("emptyWorkingSets", run_memory_list_command(MEMORY_EMPTY_WORKING_SETS)),
            ("emptyFileCache", empty_system_file_cache()),
            ("flushModified", run_memory_list_command(MEMORY_FLUSH_MODIFIED_LIST)),
            ("purgeLowPriority", run_memory_list_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST)),
            ("purgeStandby", run_memory_list_command(MEMORY_PURGE_STANDBY_LIST)),
        ];
        for (name, r) in &cases {
            eprintln!("{name}: {:?}", r);
        }
        for (name, r) in &cases {
            assert!(r.is_ok(), "{name} 失败: {r:?}");
        }
        let state = AppState::new().expect("创建 AppState");
        let opts = BoostOptions {
            empty_working_sets: true,
            empty_file_cache: true,
            purge_low_priority: true,
            ..Default::default()
        };
        let res = boost(&state, &opts).expect("boost 应成功");
        eprintln!("boost result: {}", serde_json::to_string(&res).unwrap_or_default());
        let methods = res["methods"].as_array().expect("methods 数组");
        assert_eq!(methods.len(), 3);
        assert!(methods.iter().all(|m| m["ok"].as_bool().unwrap_or(false)));
    }
}
