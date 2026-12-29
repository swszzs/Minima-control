//! 清理规则与安全删除。
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;
use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO};

use crate::state::AppState;
use crate::util::{app_data_dir, env_path};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCategory {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub risk: String,
    pub needs_admin: bool,
    pub recommended: bool,
    pub bytes: u64,
    pub files: u64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub freed_bytes: u64,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub duration_ms: u64,
    pub per_category: Vec<CleanupCategory>,
}

#[derive(Clone)]
enum Target {
    Dirs(Vec<PathBuf>),
    PrefixFiles(PathBuf, Vec<&'static str>),
    RecycleBin,
}

#[derive(Clone)]
struct Def {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    risk: &'static str,
    needs_admin: bool,
    recommended: bool,
    target: Target,
}

fn system_root() -> PathBuf {
    env_path("SystemRoot")
}

fn defs() -> Vec<Def> {
    let local = env_path("LOCALAPPDATA");
    let root = system_root();
    vec![
        Def {
            id: "userTemp",
            name: "用户临时文件",
            desc: "当前用户的 TEMP 目录，安装包残留、程序临时缓存；正在使用的文件会自动跳过。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            target: Target::Dirs(vec![env_path("TEMP"), local.join("Temp")]),
        },
        Def {
            id: "winTemp",
            name: "系统临时文件",
            desc: "Windows\\Temp 目录，系统服务与安装程序留下的临时文件。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            target: Target::Dirs(vec![root.join("Temp")]),
        },
        Def {
            id: "updateCache",
            name: "Windows 更新缓存",
            desc: "已下载的系统更新安装包（SoftwareDistribution\\Download），清理后不影响已安装更新。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            target: Target::Dirs(vec![root.join("SoftwareDistribution\\Download")]),
        },
        Def {
            id: "deliveryOpt",
            name: "传递优化缓存",
            desc: "Windows 更新 P2P 分发缓存文件，可安全删除。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            target: Target::Dirs(vec![root.join("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache")]),
        },
        Def {
            id: "crashDumps",
            name: "崩溃转储与错误报告",
            desc: "应用崩溃转储（CrashDumps）与系统小内存转储（Minidump）；排查蓝屏问题时建议保留。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            target: Target::Dirs(vec![local.join("CrashDumps"), root.join("Minidump")]),
        },
        Def {
            id: "thumbCache",
            name: "缩略图与图标缓存",
            desc: "资源管理器的缩略图缓存数据库，清理后会自动重建；正在被资源管理器占用的缓存会被跳过（可重启资源管理器后重试），只读缓存会自动解除只读属性后删除。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            target: Target::PrefixFiles(local.join("Microsoft\\Windows\\Explorer"), vec!["thumbcache_", "iconcache_"]),
        },
        Def {
            id: "inetCache",
            name: "系统网页缓存",
            desc: "WinINet 缓存（部分应用与旧版 IE 内核使用）；可能导致部分应用登录状态失效，默认不勾选。",
            risk: "caution",
            needs_admin: false,
            recommended: false,
            target: Target::Dirs(vec![local.join("Microsoft\\Windows\\INetCache")]),
        },
        Def {
            id: "recycleBin",
            name: "回收站",
            desc: "清空所有分区的回收站，删除后无法恢复。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            target: Target::RecycleBin,
        },
    ]
}

fn recycle_info() -> (u64, u64) {
    unsafe {
        let mut info: SHQUERYRBINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
        if SHQueryRecycleBinW(std::ptr::null(), &mut info) == 0 {
            (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
        } else {
            (0, 0)
        }
    }
}

struct WalkStats {
    bytes: u64,
    files: u64,
    exists: bool,
}

/// 识别符号链接、目录联接（Junction）与挂载点：重解析点一律不跟进、不删除，
/// 防止管理员权限下通过 Junction 越界删除 TEMP 之外的数据
fn is_reparse_or_symlink(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn walk_stats(path: &Path, stats: &mut WalkStats, depth: u32) {
    if depth > 14 {
        return;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if is_reparse_or_symlink(&meta) {
        return;
    }
    stats.exists = true;
    if meta.is_file() {
        stats.bytes = stats.bytes.saturating_add(meta.len());
        stats.files += 1;
        return;
    }
    if !meta.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(m) = std::fs::symlink_metadata(&p) {
            if is_reparse_or_symlink(&m) {
                continue;
            }
            if m.is_dir() {
                walk_stats(&p, stats, depth + 1);
            } else if m.is_file() {
                stats.bytes = stats.bytes.saturating_add(m.len());
                stats.files += 1;
            }
        }
    }
}

fn scan_def(def: &Def) -> CleanupCategory {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut exists = false;
    match &def.target {
        Target::Dirs(dirs) => {
            for dir in dirs {
                let mut s = WalkStats { bytes: 0, files: 0, exists: false };
                walk_stats(dir, &mut s, 0);
                bytes += s.bytes;
                files += s.files;
                exists |= s.exists;
            }
        }
        Target::PrefixFiles(dir, prefixes) => {
            if let Ok(entries) = std::fs::read_dir(dir) {
                exists = true;
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if prefixes.iter().any(|p| name.starts_with(p)) {
                        if let Ok(m) = std::fs::symlink_metadata(entry.path()) {
                            if m.is_file() && !is_reparse_or_symlink(&m) {
                                bytes += m.len();
                                files += 1;
                            }
                        }
                    }
                }
            }
        }
        Target::RecycleBin => {
            let (b, n) = recycle_info();
            bytes = b;
            files = n;
            exists = n > 0;
        }
    }
    CleanupCategory {
        id: def.id.to_string(),
        name: def.name.to_string(),
        desc: def.desc.to_string(),
        risk: def.risk.to_string(),
        needs_admin: def.needs_admin,
        recommended: def.recommended,
        bytes,
        files,
        exists,
    }
}

pub fn scan(_state: &AppState) -> Vec<CleanupCategory> {
    defs().iter().map(scan_def).collect()
}

fn is_protected_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    let own = app_data_dir().to_string_lossy().to_lowercase();
    lower.starts_with(&own) || lower.contains("\\minima\\") || lower.contains("\\nexuscontrol\\")
}

fn delete_file(path: &Path) -> bool {
    if is_protected_path(path) {
        return false;
    }
    // 缩略图缓存等文件可能带只读属性，删除前先清除；仍被占用的文件删除会失败并被计为跳过
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
    std::fs::remove_file(path).is_ok()
}

fn clean_dir(path: &Path, result: &mut CleanupResult, depth: u32) {
    if depth > 14 {
        return;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if is_reparse_or_symlink(&meta) {
        return;
    }
    if meta.is_file() {
        let len = meta.len();
        if delete_file(path) {
            result.freed_bytes = result.freed_bytes.saturating_add(len);
            result.deleted_files += 1;
        } else {
            result.skipped_files += 1;
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else { return };
    let children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    for child in children {
        let Ok(m) = std::fs::symlink_metadata(&child) else { continue };
        if is_reparse_or_symlink(&m) {
            continue;
        }
        if m.is_dir() {
            clean_dir(&child, result, depth + 1);
            let _ = std::fs::remove_dir(&child);
        } else if m.is_file() {
            let len = m.len();
            if delete_file(&child) {
                result.freed_bytes = result.freed_bytes.saturating_add(len);
                result.deleted_files += 1;
            } else {
                result.skipped_files += 1;
            }
        }
    }
}

fn clean_def(def: &Def, result: &mut CleanupResult) -> CleanupCategory {
    let before_bytes;
    let before_files;
    match &def.target {
        Target::Dirs(dirs) => {
            for dir in dirs {
                clean_dir(dir, result, 0);
            }
        }
        Target::PrefixFiles(dir, prefixes) => {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if prefixes.iter().any(|p| name.starts_with(p)) {
                        let p = entry.path();
                        if let Ok(m) = std::fs::symlink_metadata(&p) {
                            if m.is_file() && !is_reparse_or_symlink(&m) {
                                if delete_file(&p) {
                                    result.freed_bytes = result.freed_bytes.saturating_add(m.len());
                                    result.deleted_files += 1;
                                } else {
                                    result.skipped_files += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        Target::RecycleBin => {
            let (b, n) = recycle_info();
            before_bytes = b;
            before_files = n;
            let rc = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 0x1 | 0x2 | 0x4) };
            if rc == 0 {
                result.freed_bytes = result.freed_bytes.saturating_add(before_bytes);
                result.deleted_files += before_files;
            } else {
                result.skipped_files += before_files;
            }
        }
    }
    // 清理后的残余大小
    scan_def(def)
}

pub fn clean(state: &AppState, ids: &[String]) -> Result<CleanupResult, String> {
    if state.scene.lock().map(|s| s.maintenance_paused || s.game_mode).unwrap_or(false) {
        return Err("游戏模式中已暂停清理任务，请先退出游戏模式".into());
    }
    if ids.is_empty() {
        return Err("请至少选择一个清理项目".into());
    }
    let started = Instant::now();
    let all = defs();
    let selected: Vec<Def> = all.into_iter().filter(|d| ids.iter().any(|id| id == d.id)).collect();
    if selected.is_empty() {
        return Err("未识别的清理项目".into());
    }
    let mut result = CleanupResult::default();
    for def in &selected {
        let after = clean_def(def, &mut result);
        result.per_category.push(after);
    }
    result.duration_ms = started.elapsed().as_millis() as u64;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_file_clears_readonly_attribute() {
        let dir = std::env::temp_dir().join(format!("minima_cleanup_test_{}", crate::util::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("readonly_cache.bin");
        std::fs::write(&f, b"cache").unwrap();
        let mut perms = std::fs::metadata(&f).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&f, perms).unwrap();
        assert!(delete_file(&f));
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
