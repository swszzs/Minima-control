//! 预装应用卸载与隐私项。
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::{restore_reg_target, set_dword_backup, set_reg_backup};
use crate::state::AppState;
use crate::util::{base64_encode, is_admin, now_ms, run_ps};
use crate::winreg::{self, RegRoot, RegValue};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppxPackage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub framework: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebloatApp {
    pub name: String,
    pub full_name: String,
    pub family: String,
    pub version: String,
    pub display_name: String,
    pub category: String,
    pub risk: String,
    pub recommend: String,
    pub desc: String,
    pub critical: bool,
    pub background_disabled: bool,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DebloatSummary {
    pub installed: usize,
    pub removable: usize,
    pub recommended: usize,
    pub disabled: usize,
    pub critical: usize,
}

pub struct AppxCache {
    pub ts: u64,
    pub items: Vec<AppxPackage>,
    pub icons: HashMap<String, String>,
}

fn manifest_logo_rel(location: &Path) -> Option<String> {
    let manifest = std::fs::read_to_string(location.join("AppxManifest.xml")).ok()?;
    for key in ["Square44x44Logo=", "Square150x150Logo=", "Square71x71Logo=", "Square310x310Logo="] {
        if let Some(pos) = manifest.find(key) {
            let rest = &manifest[pos + key.len()..];
            if let Some(q) = rest.chars().next() {
                if q == '"' || q == '\'' {
                    if let Some(end) = rest[1..].find(q) {
                        let rel = rest[1..1 + end].trim().to_string();
                        if !rel.is_empty() {
                            return Some(rel);
                        }
                    }
                }
            }
        }
    }
    if let Some(pos) = manifest.find("<Logo>") {
        let rest = &manifest[pos + 6..];
        if let Some(end) = rest.find("</Logo>") {
            let rel = rest[..end].trim().to_string();
            if !rel.is_empty() {
                return Some(rel);
            }
        }
    }
    None
}

fn resolve_logo_file(location: &Path, rel: &str) -> Option<PathBuf> {
    let rel_norm = rel.replace('\\', "/");
    let direct = location.join(&rel_norm);
    if direct.is_file() {
        return Some(direct);
    }
    let p = Path::new(&rel_norm);
    let dir = location.join(p.parent().unwrap_or_else(|| Path::new("")));
    let stem = p.file_stem()?.to_string_lossy().to_lowercase();
    let mut best: Option<(u32, PathBuf)> = None;
    let Ok(entries) = std::fs::read_dir(&dir) else { return None };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !name.starts_with(&stem) || !name.ends_with(".png") {
            continue;
        }
        let score = if name.contains("targetsize-48") {
            0
        } else if name.contains("targetsize-64") {
            1
        } else if name.contains("scale-100") {
            2
        } else if name.contains("targetsize-32") {
            3
        } else {
            4
        };
        if best.as_ref().map_or(true, |(s, _)| score < *s) {
            best = Some((score, e.path()));
        }
    }
    best.map(|(_, p)| p)
}

fn icon_data_url(location: &str) -> Option<String> {
    if location.is_empty() {
        return None;
    }
    let base = Path::new(location);
    let rel = manifest_logo_rel(base)?;
    let file = resolve_logo_file(base, &rel)?;
    let meta = std::fs::metadata(&file).ok()?;
    if meta.len() == 0 || meta.len() > 512 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&file).ok()?;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

pub fn fetch_appx(force: bool) -> Result<Vec<AppxPackage>, String> {
    let script = r#"
$ErrorActionPreference='Stop'
$pkgs = @(Get-AppxPackage | ForEach-Object {
  [pscustomobject]@{
    name = $_.Name
    fullName = $_.PackageFullName
    family = $_.PackageFamilyName
    version = [string]$_.Version
    publisher = $_.Publisher
    location = $_.InstallLocation
    framework = [bool]$_.IsFramework
  }
})
ConvertTo-Json -InputObject $pkgs -Compress -Depth 3
"#;
    let out = run_ps(script)?;
    if out.trim().is_empty() {
        return Ok(vec![]);
    }
    let mut items: Vec<AppxPackage> = serde_json::from_str(&out).map_err(|e| format!("解析应用列表失败: {e}"))?;
    items.retain(|p| !p.name.is_empty() && !p.full_name.is_empty());
    let _ = force;
    Ok(items)
}

fn background_disabled(family: &str) -> bool {
    winreg::get_dword(RegRoot::HKCU, &format!("Software\\Microsoft\\Windows\\CurrentVersion\\BackgroundAccessApplications\\{family}"), "Disabled") == Some(1)
}

fn pretty_name(name: &str) -> String {
    name.strip_prefix("Microsoft.").unwrap_or(name).to_string()
}

pub fn list_debloat(state: &AppState, force: bool) -> Result<Value, String> {
    let (items, mut icons, from_cache) = {
        let guard = state.appx_cache.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref().filter(|c| !force && now_ms().saturating_sub(c.ts) < 60_000) {
            Some(c) => (c.items.clone(), c.icons.clone(), true),
            None => (fetch_appx(force)?, HashMap::new(), false),
        }
    };
    let rules_guard = state.rules.read().unwrap_or_else(|e| e.into_inner());
    let rules = &*rules_guard;
    let mut apps = Vec::new();
    let mut summary = DebloatSummary::default();
    for p in &items {
        if p.framework {
            continue;
        }
        let critical = rules.is_critical_app(&p.name, &p.family);
        let catalog = rules.find_catalog(&p.name);
        let display_name = catalog.map(|c| c.name.clone()).unwrap_or_else(|| pretty_name(&p.name));
        let risk = if critical { "critical".to_string() } else { catalog.map(|c| c.risk.clone()).unwrap_or_else(|| "caution".into()) };
        let recommend = if critical { "keep".to_string() } else { catalog.map(|c| c.recommend.clone()).unwrap_or_else(|| "keep".into()) };
        let desc = catalog
            .map(|c| c.desc.clone())
            .unwrap_or_else(|| "未收录在规则库中的应用；请确认用途后再决定是否卸载。".to_string());
        let disabled = background_disabled(&p.family);
        summary.installed += 1;
        if critical {
            summary.critical += 1;
        } else {
            summary.removable += 1;
        }
        if recommend == "uninstall" && !critical {
            summary.recommended += 1;
        }
        if disabled {
            summary.disabled += 1;
        }
        let icon = icons
            .entry(p.full_name.clone())
            .or_insert_with(|| icon_data_url(&p.location).unwrap_or_default())
            .clone();
        apps.push(DebloatApp {
            name: p.name.clone(),
            full_name: p.full_name.clone(),
            family: p.family.clone(),
            version: p.version.clone(),
            display_name,
            category: catalog.map(|c| c.category.clone()).unwrap_or_else(|| "其他".into()),
            risk,
            recommend,
            desc,
            critical,
            background_disabled: disabled,
            icon: if icon.is_empty() { None } else { Some(icon) },
        });
    }
    drop(rules_guard);
    {
        // 仅重新拉取应用列表后回写缓存；命中缓存时不再重复克隆写回
        if !from_cache {
            let mut guard = state.appx_cache.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(AppxCache { ts: now_ms(), items: items.clone(), icons: icons.clone() });
        }
    }
    // 推荐卸载的排前面，其次按名称
    apps.sort_by(|a, b| {
        let rank = |x: &DebloatApp| if x.critical { 3 } else if x.recommend == "uninstall" { 0 } else if x.risk == "safe" { 1 } else { 2 };
        rank(a).cmp(&rank(b)).then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    Ok(json!({ "apps": apps, "summary": summary }))
}

fn invalidate_appx(state: &AppState) {
    if let Ok(mut guard) = state.appx_cache.lock() {
        *guard = None;
    }
}

fn set_background_disabled(state: &AppState, family: &str, disable: bool, label: &str) -> Result<(), String> {
    let key = format!("Software\\Microsoft\\Windows\\CurrentVersion\\BackgroundAccessApplications\\{family}");
    if disable {
        set_dword_backup(state, RegRoot::HKCU, &key, "Disabled", 1, label)?;
        set_dword_backup(state, RegRoot::HKCU, &key, "DisabledByUser", 1, label)?;
        // 同步禁用该应用的 UWP 登录启动任务
        let tasks_base = format!("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData\\{family}");
        for task in winreg::enum_subkeys(RegRoot::HKCU, &tasks_base) {
            let task_key = format!("{tasks_base}\\{task}");
            if winreg::get_dword(RegRoot::HKCU, &task_key, "State") == Some(2) {
                let _ = set_dword_backup(state, RegRoot::HKCU, &task_key, "State", 0, label);
            }
        }
    } else {
        for name in ["Disabled", "DisabledByUser"] {
            if !restore_reg_target(state, RegRoot::HKCU, &key, name)? {
                winreg::delete_value(RegRoot::HKCU, &key, name)?;
            }
        }
        // 恢复被联动修改的 UWP 启动任务 State
        let tasks_base = format!("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData\\{family}");
        for task in winreg::enum_subkeys(RegRoot::HKCU, &tasks_base) {
            let task_key = format!("{tasks_base}\\{task}");
            let _ = restore_reg_target(state, RegRoot::HKCU, &task_key, "State")?;
        }
    }
    Ok(())
}

fn validate_package(full_name: &str) -> Result<(), String> {
    if full_name.is_empty() || !full_name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '~' | '+')) {
        return Err("无效的包全名".into());
    }
    Ok(())
}

/// 一次 PowerShell 会话批量卸载多个包，避免每个应用冷启动一次 PowerShell
fn uninstall_batch(items: &[(String, String)]) -> HashMap<String, (bool, String)> {
    let mut map = HashMap::new();
    if items.is_empty() {
        return map;
    }
    let list = items
        .iter()
        .map(|(full, _)| format!("'{}'", full.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; $list=@({list}); foreach($p in $list){{ try {{ Remove-AppxPackage -Package $p -ErrorAction Stop; Write-Output ('OK' + [char]9 + $p) }} catch {{ Write-Output ('FAIL' + [char]9 + $p + [char]9 + $_.Exception.Message) }} }}"
    );
    match run_ps(&script) {
        Ok(out) => {
            for line in out.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("OK\t") {
                    map.insert(rest.trim().to_string(), (true, "已卸载".to_string()));
                } else if let Some(rest) = line.strip_prefix("FAIL\t") {
                    let mut parts = rest.splitn(2, '\t');
                    let full = parts.next().unwrap_or("").trim().to_string();
                    let msg = parts.next().unwrap_or("卸载失败").trim().to_string();
                    map.insert(full, (false, format!("卸载失败: {msg}")));
                }
            }
        }
        Err(e) => {
            for (full, name) in items {
                map.insert(full.clone(), (false, format!("卸载 {name} 失败: {e}")));
            }
        }
    }
    for (full, name) in items {
        map.entry(full.clone()).or_insert_with(|| (false, format!("卸载 {name} 失败（无返回结果）")));
    }
    map
}

fn apply_disable(state: &AppState, family: &str, name: &str, disable: bool) -> Result<(), String> {
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if rules.is_critical_app(name, family) {
        return Err(format!("{name} 命中系统关键组件黑名单，已拒绝修改"));
    }
    set_background_disabled(state, family, disable, &format!("{}应用后台：{name}", if disable { "禁用" } else { "恢复" }))
}

pub fn apply_actions(state: &AppState, actions: &Value) -> Value {
    let Some(arr) = actions.as_array() else {
        return json!({ "results": [] });
    };
    let mut results: Vec<Value> = vec![Value::Null; arr.len()];
    let mut uninstall_slots: Vec<(usize, String, String, String)> = Vec::new();
    for (idx, action) in arr.iter().enumerate() {
        let full_name = action.get("fullName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = action.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let family = action.get("family").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let act = action.get("action").and_then(|v| v.as_str()).unwrap_or("keep").to_string();
        let (ok, message) = match act.as_str() {
            "uninstall" => {
                let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
                if rules.is_critical_app(&name, &family) {
                    (false, format!("{name} 命中系统关键组件黑名单，已拒绝卸载"))
                } else if let Err(e) = validate_package(&full_name) {
                    (false, e)
                } else {
                    // 延迟到循环结束后一次性批量卸载
                    uninstall_slots.push((idx, full_name.clone(), name.clone(), family.clone()));
                    continue;
                }
            }
            "disable" => match apply_disable(state, &family, &name, true) {
                Ok(_) => (true, "已禁用后台与启动任务".to_string()),
                Err(e) => (false, e),
            },
            "enable" => match apply_disable(state, &family, &name, false) {
                Ok(_) => (true, "已恢复后台权限".to_string()),
                Err(e) => (false, e),
            },
            _ => (true, "保留".to_string()),
        };
        results[idx] = json!({ "fullName": full_name, "name": name, "action": act, "ok": ok, "message": message });
    }
    if !uninstall_slots.is_empty() {
        let batch: Vec<(String, String)> = uninstall_slots.iter().map(|(_, full, name, _)| (full.clone(), name.clone())).collect();
        let mut map = uninstall_batch(&batch);
        for (idx, full_name, name, _) in uninstall_slots {
            let (ok, message) = map.remove(&full_name).unwrap_or_else(|| (false, "卸载失败（无返回结果）".into()));
            results[idx] = json!({ "fullName": full_name, "name": name, "action": "uninstall", "ok": ok, "message": message });
        }
    }
    invalidate_appx(state);
    json!({ "results": results })
}

// ------------------------- 隐私与遥测 -------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyItem {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub risk: String,
    pub needs_admin: bool,
    pub recommended: bool,
    pub active: bool,
    pub supported: bool,
    pub note: String,
}

#[derive(Clone)]
struct TargetDef {
    root: RegRoot,
    subkey: &'static str,
    name: &'static str,
    value: RegValue,
}

struct PrivacyDef {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    risk: &'static str,
    needs_admin: bool,
    recommended: bool,
    note: &'static str,
    win11_only: bool,
    targets: Vec<TargetDef>,
}

fn d(root: RegRoot, subkey: &'static str, name: &'static str, v: u32) -> TargetDef {
    TargetDef { root, subkey, name, value: RegValue::Dword(v) }
}
fn s(root: RegRoot, subkey: &'static str, name: &'static str, v: &str) -> TargetDef {
    TargetDef { root, subkey, name, value: RegValue::Sz(v.to_string()) }
}

fn privacy_defs() -> Vec<PrivacyDef> {
    vec![
        PrivacyDef {
            id: "telemetry",
            name: "关闭遥测与诊断数据上传",
            desc: "通过策略限制 Windows 向微软上传诊断数据，并禁止在诊断中包含设备名称。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            note: "Windows 专业版/企业版生效更完整；家庭版可能仅部分生效。",
            win11_only: false,
            targets: vec![
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry", 0),
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowDeviceNameInDiagnosticData", 0),
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "LimitDiagnosticLogCollection", 1),
            ],
        },
        PrivacyDef {
            id: "advertising_id",
            name: "关闭广告 ID",
            desc: "阻止应用使用广告标识符向你推送个性化广告。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            note: "",
            win11_only: false,
            targets: vec![d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo", "Enabled", 0)],
        },
        PrivacyDef {
            id: "activity_history",
            name: "关闭活动历史记录",
            desc: "停止记录、发布与上传活动历史（时间线）。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            note: "",
            win11_only: false,
            targets: vec![
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\System", "EnableActivityFeed", 0),
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\System", "PublishUserActivities", 0),
                d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\System", "UploadUserActivities", 0),
            ],
        },
        PrivacyDef {
            id: "location",
            name: "关闭位置服务",
            desc: "拒绝应用访问位置信息。",
            risk: "caution",
            needs_admin: true,
            recommended: false,
            note: "可能影响地图、天气、查找我的设备等功能。",
            win11_only: false,
            targets: vec![
                s(RegRoot::HKLM, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\location", "Value", "Deny"),
                s(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\location", "Value", "Deny"),
            ],
        },
        PrivacyDef {
            id: "camera",
            name: "关闭相机访问",
            desc: "拒绝应用访问摄像头。",
            risk: "caution",
            needs_admin: true,
            recommended: false,
            note: "会影响视频会议、扫码、人脸识别等；建议按需开启。",
            win11_only: false,
            targets: vec![
                s(RegRoot::HKLM, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\webcam", "Value", "Deny"),
                s(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\webcam", "Value", "Deny"),
            ],
        },
        PrivacyDef {
            id: "microphone",
            name: "关闭麦克风访问",
            desc: "拒绝应用访问麦克风。",
            risk: "caution",
            needs_admin: true,
            recommended: false,
            note: "会影响语音通话、语音输入与游戏语音；建议按需开启。",
            win11_only: false,
            targets: vec![
                s(RegRoot::HKLM, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone", "Value", "Deny"),
                s(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone", "Value", "Deny"),
            ],
        },
        PrivacyDef {
            id: "start_recommendations",
            name: "关闭开始菜单推荐与账户通知",
            desc: "隐藏 Windows 11 开始菜单中的推荐内容与账户通知。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            note: "仅 Windows 11 支持。",
            win11_only: true,
            targets: vec![
                d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced", "Start_IrisRecommendations", 0),
                d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced", "Start_AccountNotifications", 0),
            ],
        },
        PrivacyDef {
            id: "lockscreen_ads",
            name: "关闭锁屏广告与推广",
            desc: "关闭 Windows 聚焦的锁屏提示、推广与订阅内容。",
            risk: "safe",
            needs_admin: false,
            recommended: true,
            note: "",
            win11_only: false,
            targets: vec![
                d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager", "RotatingLockScreenOverlayEnabled", 0),
                d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager", "SubscribedContent-338387Enabled", 0),
                d(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager", "SubscribedContent-338388Enabled", 0),
            ],
        },
        PrivacyDef {
            id: "delivery_opt_p2p",
            name: "关闭传递优化 P2P 上传",
            desc: "更新分发仅使用 HTTP，不从其他电脑下载也不向其他电脑上传更新碎片。",
            risk: "safe",
            needs_admin: true,
            recommended: true,
            note: "",
            win11_only: false,
            targets: vec![d(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization", "DODownloadMode", 0)],
        },
    ]
}

fn target_active(t: &TargetDef) -> bool {
    match winreg::get(t.root, t.subkey, t.name) {
        Some(v) => format!("{v:?}") == format!("{:?}", t.value),
        None => false,
    }
}

fn to_item(def: &PrivacyDef, caps_win11: bool) -> PrivacyItem {
    let supported = !def.win11_only || caps_win11;
    PrivacyItem {
        id: def.id.to_string(),
        name: def.name.to_string(),
        desc: def.desc.to_string(),
        risk: def.risk.to_string(),
        needs_admin: def.needs_admin,
        recommended: def.recommended,
        active: supported && def.targets.iter().all(target_active),
        supported,
        note: def.note.to_string(),
    }
}

pub fn list_privacy(state: &AppState) -> Vec<PrivacyItem> {
    privacy_defs().iter().map(|d| to_item(d, state.caps.is_win11)).collect()
}

pub fn set_privacy(state: &AppState, id: &str, active: bool) -> Result<PrivacyItem, String> {
    let defs = privacy_defs();
    let def = defs.iter().find(|d| d.id == id).ok_or_else(|| "未知的隐私项目".to_string())?;
    if def.win11_only && !state.caps.is_win11 {
        return Err("当前系统版本不支持该功能（需要 Windows 11）".into());
    }
    if def.needs_admin && !is_admin() {
        return Err("该隐私项需要管理员权限".into());
    }
    if active {
        for t in &def.targets {
            set_reg_backup(state, t.root, t.subkey, t.name, &t.value, &format!("隐私保护：{}", def.name))?;
        }
    } else {
        for t in &def.targets {
            if !restore_reg_target(state, t.root, t.subkey, t.name)? {
                // 无备份时删除本工具写入的策略值，恢复系统默认
                let _ = winreg::delete_value(t.root, t.subkey, t.name);
            }
        }
    }
    Ok(to_item(def, state.caps.is_win11))
}

pub fn privacy_summary(state: &AppState) -> (usize, usize) {
    let items = list_privacy(state);
    let rec: Vec<&PrivacyItem> = items.iter().filter(|i| i.recommended && i.supported).collect();
    let active = rec.iter().filter(|i| i.active).count();
    (active, rec.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_name_validation() {
        assert!(validate_package("Microsoft.WindowsCalculator_11.0_x64__8wekyb3d8bbwe").is_ok());
        assert!(validate_package("Microsoft.VCLibs.140.00_14.0.30704.0_x64__8wekyb3d8bbwe").is_ok());
        assert!(validate_package("bad'name").is_err());
        assert!(validate_package("a; Remove-Item C:\\").is_err());
        assert!(validate_package("").is_err());
    }

    #[test]
    fn appx_query_works() {
        match fetch_appx(false) {
            Ok(list) => assert!(!list.is_empty(), "Appx list should not be empty"),
            Err(e) => panic!("fetch_appx failed: {e}"),
        }
    }
}
