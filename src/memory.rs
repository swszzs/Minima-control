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
use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_QUOTA,
};

use crate::processes::ECO_SKIP_NAMES;
use crate::state::AppState;
use crate::util::{is_admin, wide};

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

fn purge_standby_list() -> Result<(), String> {
    if !is_admin() {
        return Err("清理待机内存列表需要管理员权限".into());
    }
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err("无法打开当前进程令牌".into());
        }
        let mut luid: windows_sys::Win32::Foundation::LUID = std::mem::zeroed();
        let priv_name = wide("SeProfileSingleProcessPrivilege");
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) == 0 {
            CloseHandle(token);
            return Err("无法查询 SeProfileSingleProcessPrivilege 权限".into());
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
            return Err(format!("启用内存清理权限失败: {last}"));
        }
        // AdjustTokenPrivileges 成功但未实际授予时 GetLastError 返回 ERROR_NOT_ALL_ASSIGNED，必须视为失败
        const ERROR_NOT_ALL_ASSIGNED: i32 = 1300;
        if last.raw_os_error() == Some(ERROR_NOT_ALL_ASSIGNED) {
            return Err("当前账户未被授予清理待机列表所需权限（ERROR_NOT_ALL_ASSIGNED）".into());
        }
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
        // SystemMemoryListInformation = 0x50, MemoryPurgeStandbyList = 4
        let mut command: u32 = 4;
        let status = func(0x50, &mut command as *mut u32 as *mut c_void, 4);
        if status >= 0 {
            Ok(())
        } else {
            Err(format!("清理待机列表失败（NTSTATUS 0x{:08X}）", status as u32))
        }
    }
}

pub fn boost(state: &Arc<AppState>, trim_working_sets_flag: bool, purge_standby: bool) -> Result<Value, String> {
    if state.scene.lock().map(|s| s.game_mode).unwrap_or(false) {
        return Err("游戏模式中已暂停内存加速，避免引起游戏卡顿；请先退出游戏模式".into());
    }
    if !trim_working_sets_flag && !purge_standby {
        return Err("请至少选择一种内存优化方式".into());
    }
    let mut sys = System::new().map_err(|e| format!("初始化系统信息失败: {e}"))?;
    sys.refresh_memory();
    let before = sys.used_memory() as f32 / 1_073_741_824.0;
    let mut trimmed = 0u32;
    let mut standby_ok = false;
    let mut standby_msg: Option<String> = None;
    if trim_working_sets_flag {
        trimmed = trim_working_sets(state);
    }
    if purge_standby {
        match purge_standby_list() {
            Ok(_) => standby_ok = true,
            Err(e) => standby_msg = Some(e),
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(350));
    sys.refresh_memory();
    let after = sys.used_memory() as f32 / 1_073_741_824.0;
    let freed_mb = ((before - after).max(0.0) * 1024.0 * 10.0).round() / 10.0;
    if !standby_ok && trim_working_sets_flag && trimmed == 0 {
        return Err(standby_msg.unwrap_or_else(|| "没有可优化的后台进程".into()));
    }
    Ok(json!({
        "beforeUsedGb": (before * 100.0).round() / 100.0,
        "afterUsedGb": (after * 100.0).round() / 100.0,
        "freedMb": freed_mb,
        "trimmed": trimmed,
        "standbyPurged": standby_ok,
        "standbyMessage": standby_msg,
        "note": "内存加速会回收后台进程工作集并清空待机列表；Windows 会按需重新载入页面，属正常现象。",
    }))
}
