//! 启动项、服务与驱动管理。
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::json;

use crate::core::{restore_change_inner, restore_reg_target, set_dword_backup, set_string_backup};
use crate::state::AppState;
use crate::util::{app_dir, env_path, is_admin, now_ms};
use crate::winreg::{self, RegRoot, RegValue};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub kind: String,
    pub enabled: bool,
    pub can_toggle: bool,
    pub risk: String,
    pub desc: String,
    pub needs_admin: bool,
}

const RUN_KEYS: &[(&str, &str, &str, &str)] = &[
    ("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "当前用户 Run", "run"),
    ("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce", "当前用户 RunOnce", "run"),
    ("HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "所有用户 Run", "run"),
    ("HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce", "所有用户 RunOnce", "run"),
    ("HKLM", "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run", "32 位 Run (WOW6432Node)", "run"),
    ("HKLM", "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\RunOnce", "32 位 RunOnce (WOW6432Node)", "run"),
    ("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer\\Run", "策略 Run（当前用户）", "run"),
    ("HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer\\Run", "策略 Run（所有用户）", "run"),
];

const DISABLED_PREFIX: &str = "MinimaDisabled__";
/// 旧品牌版本写入的前缀，读取与恢复时保持兼容
const LEGACY_DISABLED_PREFIX: &str = "NexusDisabled__";
const STARTUP_APPROVED_RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
const STARTUP_APPROVED_RUN_WOW: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

fn risk_for_run(name: &str, command: &str) -> (String, bool, String) {
    let lower = format!("{} {}", name, command).to_lowercase();
    if lower.contains("securityhealth") || lower.contains("windows defender") || lower.contains("msmpeng") {
        return ("critical".into(), false, "安全中心组件，禁止禁用".into());
    }
    if lower.contains("input") || lower.contains("ime") || lower.contains("audio") || lower.contains("rtk") || lower.contains("realtek") || lower.contains("nvidia") || lower.contains("amd") || lower.contains("intel") {
        return ("caution".into(), true, "可能与输入法、音频或显卡驱动相关，禁用前请确认".into());
    }
    ("safe".into(), true, "登录时自动启动的程序；禁用后仍可手动运行".into())
}

fn is_approved_disabled(root: RegRoot, approved_key: &str, name: &str) -> bool {
    if let Some(RegValue::Binary(b)) = winreg::get(root, approved_key, name) {
        b.first().map(|v| v & 1 == 1).unwrap_or(false)
    } else {
        false
    }
}

/// 判断启动项是否属于 Minima 自身：自身自启动受保护，不参与一键优化，也不能被误禁用
fn matches_self(name: &str, command: &str, self_full: &str, self_name: &str) -> bool {
    let n = name.trim().to_lowercase();
    if n == "minima" || n == "nexuscontrol" || n == "minima.lnk" || n == "nexuscontrol.lnk" {
        return true;
    }
    let c = command.trim().trim_matches('"').to_lowercase();
    if c.is_empty() {
        return false;
    }
    if !self_full.is_empty() && c.contains(self_full) {
        return true;
    }
    if !self_name.is_empty() && c.contains(self_name) {
        return true;
    }
    // 兜底：指向 Minima 安装目录下的可执行文件或快捷方式（例如从其他副本启动本工具时）
    c.contains("\\minima\\minima.exe") || c.contains("\\minima.exe") || c.ends_with("minima.exe") || c.contains("\\minima.lnk")
}

fn is_self_startup(name: &str, command: &str) -> bool {
    let exe = std::env::current_exe().ok();
    let self_full = exe.as_ref().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    let self_name = exe
        .as_ref()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    matches_self(name, command, &self_full, &self_name)
}

/// 列表项是否为本工具自身的启动项
pub fn is_self_item(item: &StartupItem) -> bool {
    matches!(item.kind.as_str(), "run" | "startupFolder") && is_self_startup(&item.name, &item.command)
}

fn is_run_once_subkey(subkey: &str) -> bool {
    subkey.to_ascii_lowercase().contains("\\runonce")
}

fn list_run_items(state: &AppState, out: &mut Vec<StartupItem>) {
    for (root_s, subkey, label, kind) in RUN_KEYS {
        let Some(root) = RegRoot::parse(root_s) else { continue };
        let needs_admin = *root_s == "HKLM";
        let approved_root = root;
        let approved_key = if kind == &"run" {
            if subkey.contains("WOW6432Node") { STARTUP_APPROVED_RUN_WOW } else { STARTUP_APPROVED_RUN }
        } else {
            ""
        };
        for (raw_name, value) in winreg::enum_values(root, subkey) {
            if raw_name.is_empty() {
                continue;
            }
            let (name, enabled) = if let Some(stripped) = raw_name.strip_prefix(DISABLED_PREFIX) {
                (stripped.to_string(), false)
            } else if let Some(stripped) = raw_name.strip_prefix(LEGACY_DISABLED_PREFIX) {
                (stripped.to_string(), false)
            } else {
                (raw_name.clone(), true)
            };
            let command = value.as_str().unwrap_or("").to_string();
            let (mut risk, mut can_toggle, mut desc) = risk_for_run(&name, &command);
            let approved_disabled = !approved_key.is_empty() && is_approved_disabled(approved_root, approved_key, &name);
            let shown_enabled = enabled && !approved_disabled;
            if approved_disabled {
                can_toggle = false;
            }
            if is_self_startup(&name, &command) {
                risk = "critical".into();
                can_toggle = false;
                desc = "Minima 自身的开机自启动，已受保护，不会被启动项优化禁用；如需关闭请前往「设置与还原 → 开机自启动」".into();
            }
            out.push(StartupItem {
                id: format!("run|{}|{}|{}", root_s, subkey, name),
                name: name.clone(),
                command,
                location: label.to_string(),
                kind: kind.to_string(),
                enabled: shown_enabled,
                can_toggle,
                risk,
                desc,
                needs_admin,
            });
        }
    }
    // RunOnce 项禁用时会被移除并备份，这里把仍处于禁用状态的项补回列表以便随时恢复
    #[derive(serde::Deserialize)]
    struct RunOnceBackup {
        root: String,
        subkey: String,
        name: String,
        value: RegValue,
    }
    for change in state.db.list_unrestored() {
        if change.kind != "run_once_remove" {
            continue;
        }
        let Ok(data) = serde_json::from_value::<RunOnceBackup>(change.before.clone()) else { continue };
        let id = format!("run|{}|{}|{}", data.root, data.subkey, data.name);
        if out.iter().any(|i| i.id == id) {
            continue;
        }
        let command = data.value.as_str().unwrap_or("").to_string();
        let (risk, can_toggle, _) = risk_for_run(&data.name, &command);
        let label = RUN_KEYS
            .iter()
            .find(|(r, s, _, _)| *r == data.root && *s == data.subkey)
            .map(|(_, _, l, _)| *l)
            .unwrap_or("RunOnce");
        out.push(StartupItem {
            id,
            name: data.name.clone(),
            command,
            location: label.to_string(),
            kind: "run".into(),
            enabled: false,
            can_toggle,
            risk,
            desc: "RunOnce 启动项已移除并保留备份，恢复后会重新在下次登录时执行".into(),
            needs_admin: data.root == "HKLM",
        });
    }
}

fn list_startup_folders(state: &AppState, out: &mut Vec<StartupItem>) {
    let user_dir = env_path("APPDATA").join("Microsoft\\Windows\\Start Menu\\Programs\\Startup");
    let common_dir = env_path("ProgramData").join("Microsoft\\Windows\\Start Menu\\Programs\\Startup");
    for (dir, label, needs_admin) in [(&user_dir, "当前用户启动文件夹", false), (&common_dir, "公共启动文件夹", true)] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.eq_ignore_ascii_case("desktop.ini") || path.is_dir() {
                    continue;
                }
                let command = path.to_string_lossy().to_string();
                let self_entry = is_self_startup(&fname, &command);
                out.push(StartupItem {
                    id: format!("file|{}", path.to_string_lossy()),
                    name: fname.clone(),
                    command,
                    location: label.to_string(),
                    kind: "startupFolder".into(),
                    enabled: true,
                    can_toggle: !self_entry,
                    risk: if self_entry { "critical".into() } else { "safe".into() },
                    desc: if self_entry {
                        "Minima 自身的开机自启动快捷方式，已受保护，不会被启动项优化禁用".into()
                    } else {
                        "启动文件夹快捷方式；禁用时会移动到本工具备份目录，可随时还原".into()
                    },
                    needs_admin,
                });
            }
        }
    }
    // 被本工具禁用的启动文件
    for change in state.db.list_unrestored() {
        if change.kind == "startup_file" {
            let original = change.target.clone();
            let quarantine = change.after.as_str().unwrap_or("").to_string();
            if Path::new(&quarantine).exists() && !Path::new(&original).exists() {
                let name = Path::new(&original).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| original.clone());
                let is_common = original.to_lowercase().contains("\\programdata\\");
                out.push(StartupItem {
                    id: format!("file|{original}"),
                    name,
                    command: original.clone(),
                    location: if is_common { "公共启动文件夹".into() } else { "当前用户启动文件夹".into() },
                    kind: "startupFolder".into(),
                    enabled: false,
                    can_toggle: true,
                    risk: "safe".into(),
                    desc: "已由 Minima 移至隔离备份，可随时恢复".into(),
                    needs_admin: is_common,
                });
            }
        }
    }
}

fn list_uwp_tasks(out: &mut Vec<StartupItem>) {
    let base = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData";
    for pfn in winreg::enum_subkeys(RegRoot::HKCU, base) {
        let pkg_key = format!("{base}\\{pfn}");
        for task in winreg::enum_subkeys(RegRoot::HKCU, &pkg_key) {
            let task_key = format!("{pkg_key}\\{task}");
            let values = winreg::enum_values(RegRoot::HKCU, &task_key);
            let state_val = values.iter().find(|(n, _)| n == "State").and_then(|(_, v)| v.as_u32());
            let Some(state_val) = state_val else { continue };
            let has_startup_marker = values.iter().any(|(n, _)| n == "UserEnabledStartupOnce" || n == "ShowNotification");
            let looks_like_task = task.to_lowercase().contains("startup") || task.to_lowercase().contains("task") || task.eq_ignore_ascii_case("app");
            if !(has_startup_marker && looks_like_task) {
                continue;
            }
            let pkg_short = pfn.split('_').next().unwrap_or(&pfn).to_string();
            let enabled = state_val != 0;
            out.push(StartupItem {
                id: format!("uwp|{}|{}", pfn, task),
                name: format!("{pkg_short} · {task}"),
                command: pfn.clone(),
                location: "UWP 启动任务".into(),
                kind: "uwp".into(),
                enabled,
                can_toggle: true,
                risk: "caution".into(),
                desc: "应用商店应用的登录启动任务（State 2=启用，0=禁用）".into(),
                needs_admin: false,
            });
        }
    }
}

fn list_other_entries(out: &mut Vec<StartupItem>) {
    // Winlogon
    let wl = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon";
    for name in ["Shell", "Userinit"] {
        if let Some(v) = winreg::get_string(RegRoot::HKLM, wl, name) {
            out.push(StartupItem {
                id: format!("winlogon|HKLM|{}|{}", wl, name),
                name: format!("Winlogon · {name}"),
                command: v,
                location: "Winlogon 登录入口".into(),
                kind: "winlogon".into(),
                enabled: true,
                can_toggle: false,
                risk: "critical".into(),
                desc: "系统登录外壳，修改会导致无法登录，仅展示".into(),
                needs_admin: true,
            });
        }
    }
    // 打印监视器
    let pm = "SYSTEM\\CurrentControlSet\\Control\\Print\\Monitors";
    for name in winreg::enum_subkeys(RegRoot::HKLM, pm) {
        let driver = winreg::get_string(RegRoot::HKLM, &format!("{pm}\\{name}"), "Driver").unwrap_or_default();
        out.push(StartupItem {
            id: format!("printmonitor|{}", name),
            name: format!("打印监视器 · {name}"),
            command: driver,
            location: "打印监视器".into(),
            kind: "printMonitor".into(),
            enabled: true,
            can_toggle: false,
            risk: "caution".into(),
            desc: "打印子系统监视器，仅展示；如不使用打印机可在服务中关闭 Print Spooler".into(),
            needs_admin: true,
        });
    }
    // 资源管理器扩展（Approved / Blocked）
    let approved = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Approved";
    let blocked = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Blocked";
    for (clsid, value) in winreg::enum_values(RegRoot::HKLM, approved) {
        if clsid.is_empty() {
            continue;
        }
        let is_blocked = winreg::key_exists(RegRoot::HKLM, blocked) && winreg::get(RegRoot::HKLM, blocked, &clsid).is_some();
        let display = value.as_str().unwrap_or(&clsid).to_string();
        out.push(StartupItem {
            id: format!("explorer|{}", clsid),
            name: format!("资源管理器扩展 · {}", if display.is_empty() { clsid.clone() } else { display }),
            command: clsid.clone(),
            location: "Explorer Shell Extensions".into(),
            kind: "explorer".into(),
            enabled: !is_blocked,
            can_toggle: true,
            risk: "caution".into(),
            desc: "Shell 扩展（右键菜单/图标叠加等）。禁用会写入 Blocked 列表，重启资源管理器后生效".into(),
            needs_admin: true,
        });
    }
}

pub fn list_startup(state: &AppState) -> Vec<StartupItem> {
    let mut out = Vec::new();
    list_run_items(state, &mut out);
    list_startup_folders(state, &mut out);
    list_uwp_tasks(&mut out);
    list_other_entries(&mut out);
    out
}

fn is_per_user_instance(name: &str) -> bool {
    if let Some((_, suffix)) = name.rsplit_once('_') {
        suffix.len() >= 5 && suffix.chars().all(|c| c.is_ascii_hexdigit())
    } else {
        false
    }
}

pub fn list_services(state: &AppState) -> Vec<StartupItem> {
    let base = "SYSTEM\\CurrentControlSet\\Services";
    let rules_guard = state.rules.read().unwrap_or_else(|e| e.into_inner());
    let rules = &*rules_guard;
    let mut out = Vec::new();
    for name in winreg::enum_subkeys(RegRoot::HKLM, base) {
        if is_per_user_instance(&name) {
            continue;
        }
        let key_path = format!("{base}\\{name}");
        // 每个服务只打开一次注册表键，避免 4 次独立 Open/Close（枚举 400+ 服务时差距明显）
        let Some(key) = winreg::RegKey::open(RegRoot::HKLM, &key_path) else { continue };
        let Some(start) = key.get_dword("Start") else { continue };
        let ty = key.get_dword("Type").unwrap_or(0x10);
        let is_driver = (ty & 0x0F) != 0 && (ty & 0xF0) == 0;
        let image = key.get_string("ImagePath").unwrap_or_default();
        let raw_display = key.get_string("DisplayName").unwrap_or_default();
        let display = if raw_display.is_empty() || raw_display.starts_with('@') {
            // 尝试读取 LocalizedString 资源太慢，回退到服务名
            name.clone()
        } else {
            raw_display
        };
        let enabled = start != 4;
        if is_driver {
            let whitelisted = rules.driver_whitelisted(&name);
            let boot = start == 0 || start == 1;
            let can_toggle = !whitelisted && !boot;
            let risk = if whitelisted || boot { "critical" } else { "caution" };
            let desc = if whitelisted {
                "关键硬件/存储/网络/输入驱动，已加入保护白名单".to_string()
            } else if boot {
                "引导启动驱动，禁用可能导致系统无法启动，已锁定".to_string()
            } else {
                "第三方驱动；禁用后重启生效，请确认不影响硬件功能".to_string()
            };
            out.push(StartupItem {
                id: format!("drv|{}", name),
                name: display,
                command: image,
                location: if start == 2 { "驱动 · 自动".into() } else if start == 3 { "驱动 · 手动".into() } else if start == 4 { "驱动 · 已禁用".into() } else { "驱动 · 引导".into() },
                kind: "driver".into(),
                enabled,
                can_toggle,
                risk: risk.into(),
                desc,
                needs_admin: true,
            });
        } else {
            let whitelisted = rules.service_whitelisted(&name);
            let known = rules.service_known(&name);
            let risk = if whitelisted {
                "critical".to_string()
            } else {
                known.map(|k| k.risk.clone()).unwrap_or_else(|| "caution".into())
            };
            let desc = if whitelisted {
                "系统安全/网络/音频/更新等核心服务，已加入保护白名单".to_string()
            } else if let Some(k) = known {
                k.desc.clone()
            } else {
                "系统或第三方服务；禁用前请确认不影响硬件与安全功能（重启后生效）".to_string()
            };
            let loc = match start {
                2 => "服务 · 自动",
                3 => "服务 · 手动",
                4 => "服务 · 已禁用",
                _ => "服务 · 启动",
            };
            out.push(StartupItem {
                id: format!("svc|{}", name),
                name: display,
                command: image,
                location: loc.into(),
                kind: "service".into(),
                enabled,
                can_toggle: !whitelisted,
                risk,
                desc,
                needs_admin: true,
            });
        }
    }
    out
}

pub fn list_all(state: &AppState) -> Vec<StartupItem> {
    let mut v = list_startup(state);
    v.extend(list_services(state));
    v
}

fn find_item(state: &AppState, id: &str) -> Option<StartupItem> {
    // 按 ID 前缀只枚举对应来源，切换启动项时无需完整枚举全部服务与驱动
    let mut out = Vec::new();
    if id.starts_with("run|") {
        list_run_items(state, &mut out);
    } else if id.starts_with("file|") {
        list_startup_folders(state, &mut out);
    } else if id.starts_with("uwp|") {
        list_uwp_tasks(&mut out);
    } else if id.starts_with("explorer|") || id.starts_with("winlogon|") || id.starts_with("printmonitor|") {
        list_other_entries(&mut out);
    } else {
        return list_all(state).into_iter().find(|i| i.id == id);
    }
    out.into_iter().find(|i| i.id == id)
}

fn quarantine_startup_file(state: &AppState, path: &Path) -> Result<PathBuf, String> {
    let dir = app_dir("backups").join("startup");
    let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "startup.lnk".into());
    let dest = dir.join(format!("{}_{}", now_ms(), fname));
    std::fs::rename(path, &dest).map_err(|e| format!("移动启动文件失败（可能需要管理员权限）: {e}"))?;
    let before = json!(path.to_string_lossy().to_string());
    let after = json!(dest.to_string_lossy().to_string());
    state.db.add_change("startup_file", &path.to_string_lossy(), "禁用启动文件夹项目", &before, &after)?;
    Ok(dest)
}

fn restore_startup_file(state: &AppState, original: &str) -> Result<(), String> {
    if let Some(change) = state.db.find_latest_change("startup_file", original) {
        restore_change_inner(state, &change)?;
        state.db.mark_restored(change.id)?;
        Ok(())
    } else {
        Err("未找到该启动文件的备份记录".into())
    }
}

fn toggle_run(state: &AppState, id: &str, enabled: bool) -> Result<(), String> {
    let parts: Vec<&str> = id.splitn(4, '|').collect();
    if parts.len() != 4 {
        return Err("无效的启动项 ID".into());
    }
    let root = RegRoot::parse(parts[1]).ok_or_else(|| "无效的根键".to_string())?;
    let subkey = parts[2];
    let name = parts[3];
    if root == RegRoot::HKLM && !is_admin() {
        return Err("修改所有用户的启动项需要管理员权限".into());
    }
    let disabled_name = format!("{}{}", DISABLED_PREFIX, name);
    let legacy_name = format!("{}{}", LEGACY_DISABLED_PREFIX, name);
    // RunOnce 项无论值名如何，登录时都会被系统执行，因此禁用必须真正移除并写入备份
    if is_run_once_subkey(subkey) {
        let target = winreg::target_string(root, subkey, name);
        if !enabled {
            let Some(value) = winreg::get(root, subkey, name) else {
                return Err("启动项不存在或已被移除".into());
            };
            winreg::delete_value(root, subkey, name)?;
            let before = json!({ "root": root.prefix(), "subkey": subkey, "name": name, "value": value });
            state.db.add_change("run_once_remove", &target, &format!("禁用 RunOnce 启动项：{name}"), &before, &json!(null))?;
            return Ok(());
        }
        let Some(change) = state.db.find_latest_change("run_once_remove", &target) else {
            return Err("未找到被禁用的 RunOnce 启动项备份".into());
        };
        restore_change_inner(state, &change)?;
        let _ = state.db.mark_restored(change.id);
        return Ok(());
    }
    if !enabled {
        let Some(value) = winreg::get(root, subkey, name) else {
            return Err("启动项不存在或已被移除".into());
        };
        winreg::set(root, subkey, &disabled_name, &value)?;
        if let Err(e) = winreg::delete_value(root, subkey, name) {
            // 原值删除失败时回滚新写入的禁用项，避免出现两条重复记录
            let _ = winreg::delete_value(root, subkey, &disabled_name);
            return Err(e);
        }
        let before = json!({ "root": root.prefix(), "subkey": subkey, "name": name, "value": value });
        let target = winreg::target_string(root, subkey, &disabled_name);
        state.db.add_change("run_rename", &target, &format!("禁用启动项：{name}"), &before, &json!({ "disabledName": disabled_name }))?;
        Ok(())
    } else {
        let (value, used_name) = if let Some(v) = winreg::get(root, subkey, &disabled_name) {
            (v, disabled_name.clone())
        } else if let Some(v) = winreg::get(root, subkey, &legacy_name) {
            (v, legacy_name.clone())
        } else {
            return Err("未找到被禁用的启动项".into());
        };
        winreg::set(root, subkey, name, &value)?;
        winreg::delete_value(root, subkey, &used_name)?;
        let target = winreg::target_string(root, subkey, &used_name);
        if let Some(change) = state.db.find_latest_change("run_rename", &target) {
            let _ = state.db.mark_restored(change.id);
        }
        Ok(())
    }
}

fn restore_all_uwp_states(state: &AppState) -> Result<(), String> {
    let base = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData";
    for pfn in winreg::enum_subkeys(RegRoot::HKCU, base) {
        let pkg_key = format!("{base}\\{pfn}");
        for task in winreg::enum_subkeys(RegRoot::HKCU, &pkg_key) {
            let task_key = format!("{pkg_key}\\{task}");
            // 没有备份的项会直接返回 false，不影响其他任务
            let _ = restore_reg_target(state, RegRoot::HKCU, &task_key, "State")?;
        }
    }
    Ok(())
}

fn toggle_uwp(state: &AppState, id: &str, enabled: bool) -> Result<(), String> {
    let parts: Vec<&str> = id.splitn(3, '|').collect();
    if parts.len() != 3 {
        return Err("无效的 UWP 启动任务 ID".into());
    }
    let subkey = format!("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData\\{}\\{}", parts[1], parts[2]);
    if enabled {
        if !restore_reg_target(state, RegRoot::HKCU, &subkey, "State")? {
            winreg::set_dword(RegRoot::HKCU, &subkey, "State", 2)?;
        }
        // 应用商店的“后台权限/启动任务”被系统联动修改时，恢复本工具改过的所有任务状态
        restore_all_uwp_states(state)?;
    } else {
        set_dword_backup(state, RegRoot::HKCU, &subkey, "State", 0, &format!("禁用 UWP 启动任务：{}", parts[2]))?;
    }
    Ok(())
}

fn toggle_service_like(state: &AppState, id: &str, enabled: bool, is_driver: bool) -> Result<(), String> {
    if !is_admin() {
        return Err("修改 Windows 服务/驱动需要管理员权限".into());
    }
    let name = id.split_once('|').map(|(_, n)| n).unwrap_or("");
    if name.is_empty() {
        return Err("无效的服务 ID".into());
    }
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner());
    if is_driver && rules.driver_whitelisted(name) {
        return Err("该驱动在保护白名单中，禁止禁用".into());
    }
    if !is_driver && rules.service_whitelisted(name) {
        return Err("该服务为系统核心服务，已在白名单中保护，禁止禁用".into());
    }
    drop(rules);
    let key = format!("SYSTEM\\CurrentControlSet\\Services\\{}", name);
    let current = winreg::get_dword(RegRoot::HKLM, &key, "Start").ok_or_else(|| "服务不存在".to_string())?;
    if is_driver && (current == 0 || current == 1) && !enabled {
        return Err("引导启动驱动已锁定，禁止禁用".into());
    }
    if enabled {
        if !restore_reg_target(state, RegRoot::HKLM, &key, "Start")? {
            winreg::set_dword(RegRoot::HKLM, &key, "Start", 3)?;
        }
    } else {
        set_dword_backup(state, RegRoot::HKLM, &key, "Start", 4, &format!("禁用{}：{}", if is_driver { "驱动" } else { "服务" }, name))?;
    }
    Ok(())
}

pub fn toggle(state: &AppState, id: &str, enabled: bool) -> Result<StartupItem, String> {
    let item = find_item(state, id).ok_or_else(|| "未找到该项目，请刷新列表".to_string())?;
    if !item.can_toggle {
        return Err(item.desc.clone());
    }
    if id.starts_with("run|") {
        toggle_run(state, id, enabled)?;
    } else if id.starts_with("file|") {
        let path = id.trim_start_matches("file|");
        if enabled {
            restore_startup_file(state, path)?;
        } else {
            let p = PathBuf::from(path);
            if !p.exists() {
                return Err("启动文件不存在".into());
            }
            if path.to_lowercase().contains("\\programdata\\") && !is_admin() {
                return Err("修改公共启动文件夹需要管理员权限".into());
            }
            quarantine_startup_file(state, &p)?;
        }
    } else if id.starts_with("uwp|") {
        toggle_uwp(state, id, enabled)?;
    } else if id.starts_with("svc|") {
        toggle_service_like(state, id, enabled, false)?;
    } else if id.starts_with("drv|") {
        toggle_service_like(state, id, enabled, true)?;
    } else if id.starts_with("explorer|") {
        if !is_admin() {
            return Err("修改资源管理器扩展需要管理员权限".into());
        }
        let clsid = id.trim_start_matches("explorer|");
        let blocked = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Blocked";
        if enabled {
            if !restore_reg_target(state, RegRoot::HKLM, blocked, clsid)? {
                winreg::delete_value(RegRoot::HKLM, blocked, clsid)?;
            }
        } else {
            set_string_backup(state, RegRoot::HKLM, blocked, clsid, "", &format!("禁用资源管理器扩展：{}", item.name))?;
        }
    } else {
        return Err("该项目不支持切换".into());
    }
    // 直接基于已有 item 刷新状态，避免切换后再完整枚举一次启动项与服务
    let mut updated = item;
    updated.enabled = enabled;
    if id.starts_with("svc|") || id.starts_with("drv|") {
        let name = id.split_once('|').map(|(_, n)| n).unwrap_or("");
        let key = format!("SYSTEM\\CurrentControlSet\\Services\\{}", name);
        if let Some(start) = winreg::get_dword(RegRoot::HKLM, &key, "Start") {
            updated.enabled = start != 4;
            if id.starts_with("drv|") {
                updated.location = match start {
                    2 => "驱动 · 自动",
                    3 => "驱动 · 手动",
                    4 => "驱动 · 已禁用",
                    _ => "驱动 · 引导",
                }
                .into();
            } else {
                updated.location = match start {
                    2 => "服务 · 自动",
                    3 => "服务 · 手动",
                    4 => "服务 · 已禁用",
                    _ => "服务 · 启动",
                }
                .into();
            }
        }
    }
    Ok(updated)
}

pub fn counts(state: &AppState) -> (usize, usize, usize) {
    let startup = list_startup(state);
    let services = list_services(state);
    // 本工具自身的自启动不计入系统启动项统计，避免拉低健康分
    let enabled_startup = startup.iter().filter(|i| i.enabled && matches!(i.kind.as_str(), "run" | "startupFolder" | "uwp") && !is_self_item(i)).count();
    let auto_services = services.iter().filter(|i| i.kind == "service" && i.enabled && i.location.contains("自动")).count();
    let total = startup.len() + services.len();
    (enabled_startup, auto_services, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_startup_is_detected() {
        assert!(matches_self("Minima", "\"C:\\Users\\a\\AppData\\Local\\Programs\\Minima\\Minima.exe\"", "", ""));
        assert!(matches_self("Other", "\"C:\\Users\\a\\AppData\\Local\\Programs\\Minima\\Minima.exe\" --minimized", "", ""));
        assert!(matches_self("Other", "D:\\Tools\\Minima\\Minima.exe", "", ""));
        assert!(matches_self("Minima.lnk", "C:\\Users\\a\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Minima.lnk", "", ""));
        assert!(matches_self("Other", "\"C:\\Apps\\Minima.exe\"", "", ""));
        assert!(!matches_self("OneDrive", "\"C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe\" /background", "C:\\Apps\\Minima.exe", "minima.exe"));
        assert!(!matches_self("Steam", "\"C:\\Program Files (x86)\\Steam\\steam.exe\" -silent", "", ""));
    }
}
