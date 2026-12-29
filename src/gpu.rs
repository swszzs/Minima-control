//! 显卡信息、HAGS、FSO、GPU 偏好。
use std::path::Path;

use serde::Serialize;
use serde_json::{json, Value};

use crate::core::{restore_reg_target, set_dword_backup, set_string_backup};
use crate::state::AppState;
use crate::util::{is_admin, open_target};
use crate::winreg::{self, RegRoot, RegValue};

const CLASS_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
const GRAPHICS_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers";
const GPU_PREF_KEY: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
const LAYERS_KEY: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapter {
    pub name: String,
    pub vendor: String,
    pub vendor_label: String,
    pub driver_version: String,
    pub vram_gb: f32,
    pub device_id: String,
}

fn vendor_of(name: &str, provider: &str) -> String {
    let l = format!("{} {}", name, provider).to_lowercase();
    if l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains("gtx") || l.contains("quadro") {
        "nvidia".into()
    } else if l.contains("amd") || l.contains("radeon") || l.contains("advanced micro devices") {
        "amd".into()
    } else if l.contains("intel") || l.contains("arc") || l.contains("iris") || l.contains("uhd graphics") {
        "intel".into()
    } else {
        "other".into()
    }
}

fn vendor_label(v: &str) -> &'static str {
    match v {
        "nvidia" => "NVIDIA",
        "amd" => "AMD",
        "intel" => "Intel",
        _ => "GENERIC",
    }
}

fn parse_vram(v: Option<RegValue>) -> f32 {
    let bytes_to_gb = |b: &[u8]| -> f32 {
        if b.len() >= 8 {
            let v = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            (v as f64 / 1_073_741_824.0 * 10.0).round() as f32 / 10.0
        } else if b.len() >= 4 {
            let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            (v as f64 / 1_073_741_824.0 * 10.0).round() as f32 / 10.0
        } else {
            0.0
        }
    };
    match v {
        Some(RegValue::Binary(b)) => bytes_to_gb(&b),
        // Windows 11 上 HardwareInformation.qwMemorySize 为 REG_QWORD(11)，解码后落在 Other 分支
        Some(RegValue::Other(ty, b)) if ty == 11 || b.len() >= 4 => bytes_to_gb(&b),
        Some(RegValue::Dword(v)) => (v as f64 / 1_073_741_824.0 * 10.0).round() as f32 / 10.0,
        _ => 0.0,
    }
}

pub fn list_adapters() -> Vec<GpuAdapter> {
    let mut out = Vec::new();
    for sub in winreg::enum_subkeys(RegRoot::HKLM, CLASS_KEY) {
        if sub.len() != 4 || !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let key = format!("{}\\{}", CLASS_KEY, sub);
        let Some(name) = winreg::get_string(RegRoot::HKLM, &key, "DriverDesc") else { continue };
        let name = name.trim().to_string();
        let lower = name.to_lowercase();
        if name.is_empty() || lower.contains("oray") || lower.contains("virtual") || lower.contains("remote display") || lower.contains("idd") {
            continue;
        }
        let provider = winreg::get_string(RegRoot::HKLM, &key, "ProviderName").unwrap_or_default();
        let vendor = vendor_of(&name, &provider);
        let driver_version = winreg::get_string(RegRoot::HKLM, &key, "DriverVersion").unwrap_or_default();
        let vram = parse_vram(
            winreg::get(RegRoot::HKLM, &key, "HardwareInformation.qwMemorySize")
                .or_else(|| winreg::get(RegRoot::HKLM, &key, "HardwareInformation.MemorySize")),
        );
        let device_id = winreg::get_string(RegRoot::HKLM, &key, "MatchingDeviceId").unwrap_or_default();
        out.push(GpuAdapter { name, vendor_label: vendor_label(&vendor).into(), vendor, driver_version, vram_gb: vram, device_id });
    }
    // 独立显卡优先展示
    out.sort_by_key(|a| match a.vendor.as_str() {
        "nvidia" => 0,
        "amd" => 1,
        "intel" => 2,
        _ => 3,
    });
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HagsInfo {
    pub supported: bool,
    pub enabled: bool,
    pub value: Option<u32>,
    pub requires_reboot: bool,
    pub desc: String,
}

pub fn hags_info(state: &AppState) -> HagsInfo {
    let value = winreg::get_dword(RegRoot::HKLM, GRAPHICS_KEY, "HwSchMode");
    let adapters = list_adapters();
    let supported = state.caps.supports_hags && !adapters.is_empty();
    HagsInfo {
        supported,
        enabled: value == Some(2),
        value,
        requires_reboot: true,
        desc: "硬件加速 GPU 计划（HAGS）让 GPU 直接管理显存调度，可降低部分游戏延迟；修改后需要重启系统生效。".into(),
    }
}

pub fn set_hags(state: &AppState, enabled: bool) -> Result<HagsInfo, String> {
    if !state.caps.supports_hags {
        return Err("当前 Windows 版本不支持 HAGS（需要 Windows 10 2004 / Build 19041 及以上）".into());
    }
    if !is_admin() {
        return Err("修改 HAGS 需要管理员权限".into());
    }
    set_dword_backup(state, RegRoot::HKLM, GRAPHICS_KEY, "HwSchMode", if enabled { 2 } else { 1 }, if enabled { "开启硬件加速 GPU 计划 (HAGS)" } else { "关闭硬件加速 GPU 计划 (HAGS)" })?;
    Ok(hags_info(state))
}

pub fn panel_candidates(vendor: &str) -> Vec<&'static str> {
    match vendor {
        "nvidia" => vec![
            "C:\\Windows\\System32\\nvcplui.exe",
            "C:\\Program Files\\NVIDIA Corporation\\Control Panel Client\\nvcplui.exe",
            "C:\\Program Files\\NVIDIA Corporation\\NVIDIA App\\CEF\\NVIDIA App.exe",
            "C:\\Program Files\\NVIDIA Corporation\\NVIDIA GeForce Experience\\NVIDIA GeForce Experience.exe",
        ],
        "amd" => vec![
            "C:\\Program Files\\AMD\\CNext\\CNext\\RadeonSoftware.exe",
            "C:\\Program Files\\AMD\\CNext\\CNext\\AMDRSServ.exe",
        ],
        "intel" => vec![
            "C:\\Windows\\System32\\igfxEM.exe",
            "C:\\Program Files\\Intel\\Intel(R) Graphics Command Center\\IGCC.exe",
        ],
        _ => vec![],
    }
}

pub fn panel_availability(vendor: &str) -> bool {
    panel_candidates(vendor).iter().any(|p| Path::new(p).exists())
}

pub fn open_panel(vendor: &str) -> Result<Value, String> {
    for p in panel_candidates(vendor) {
        if Path::new(p).exists() {
            open_target(p)?;
            return Ok(json!({ "opened": p, "fallback": false }));
        }
    }
    open_target("ms-settings:display-advancedgraphics")?;
    Ok(json!({ "opened": "Windows 设置 · 图形", "fallback": true }))
}

fn validate_exe_path(exe: &str) -> Result<(), String> {
    if exe.is_empty() || exe.len() > 400 || !exe.to_lowercase().ends_with(".exe") || exe.contains('\0') {
        return Err("无效的程序路径（仅支持 .exe 可执行文件）".into());
    }
    Ok(())
}

/// 在保留 UserGpuPreferences 中其他键值（如 SwapEffectUpgradeEnable）的前提下合并 GpuPreference
fn merge_gpu_pref(existing: Option<&str>, mode: Option<&str>) -> String {
    let mut tokens: Vec<String> = existing
        .unwrap_or("")
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.to_lowercase().starts_with("gpupreference="))
        .map(|s| if s.ends_with(';') { s } else { format!("{s};") })
        .collect();
    if let Some(m) = mode {
        tokens.insert(0, format!("GpuPreference={m};"));
    }
    tokens.join("")
}

/// 写入 GPU 偏好（mode: high=2 / power=1），由 set_preference 与游戏模式共用
pub fn apply_gpu_preference(state: &AppState, exe: &str, mode: &str, label: &str) -> Result<(), String> {
    let code = match mode {
        "high" => "2",
        "power" => "1",
        _ => return Err("未知的 GPU 偏好模式".into()),
    };
    let current = winreg::get_string(RegRoot::HKCU, GPU_PREF_KEY, exe);
    let merged = merge_gpu_pref(current.as_deref(), Some(code));
    if current.as_deref() == Some(merged.as_str()) {
        return Ok(());
    }
    set_string_backup(state, RegRoot::HKCU, GPU_PREF_KEY, exe, &merged, label)
}

/// 关闭/恢复全屏优化，保留 Layers 中其他兼容性标记
pub fn apply_fso(state: &AppState, exe: &str, disabled: bool, label: &str) -> Result<(), String> {
    const FLAG: &str = "~ DISABLEDXMAXIMIZEDWINDOWEDMODE";
    if disabled {
        let current = winreg::get_string(RegRoot::HKCU, LAYERS_KEY, exe).unwrap_or_default();
        if current.to_lowercase().contains(&FLAG.to_lowercase()) {
            return Ok(());
        }
        let merged = if current.trim().is_empty() {
            FLAG.to_string()
        } else {
            format!("{} {FLAG}", current.trim_end())
        };
        set_string_backup(state, RegRoot::HKCU, LAYERS_KEY, exe, &merged, label)
    } else {
        if restore_reg_target(state, RegRoot::HKCU, LAYERS_KEY, exe)? {
            return Ok(());
        }
        let Some(current) = winreg::get_string(RegRoot::HKCU, LAYERS_KEY, exe) else {
            return Ok(());
        };
        let tokens: Vec<&str> = current.split_whitespace().collect();
        let mut kept: Vec<&str> = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            if tokens[i] == "~" && i + 1 < tokens.len() && tokens[i + 1].eq_ignore_ascii_case("DISABLEDXMAXIMIZEDWINDOWEDMODE") {
                i += 2;
                continue;
            }
            if tokens[i].eq_ignore_ascii_case("DISABLEDXMAXIMIZEDWINDOWEDMODE") {
                i += 1;
                continue;
            }
            kept.push(tokens[i]);
            i += 1;
        }
        let cleaned = kept.join(" ");
        if cleaned == current.trim() {
            return Ok(());
        }
        if cleaned.is_empty() {
            winreg::delete_value(RegRoot::HKCU, LAYERS_KEY, exe)?;
        } else {
            set_string_backup(state, RegRoot::HKCU, LAYERS_KEY, exe, &cleaned, label)?;
        }
        Ok(())
    }
}

pub fn set_preference(state: &AppState, exe: &str, mode: &str) -> Result<(), String> {
    validate_exe_path(exe)?;
    match mode {
        "high" => apply_gpu_preference(state, exe, "high", &format!("GPU 高性能偏好：{exe}"))?,
        "power" => apply_gpu_preference(state, exe, "power", &format!("GPU 节能偏好：{exe}"))?,
        "system" => {
            if !restore_reg_target(state, RegRoot::HKCU, GPU_PREF_KEY, exe)? {
                // 没有备份时只移除 GpuPreference 标记，保留同一程序的其他图形设置
                if let Some(current) = winreg::get_string(RegRoot::HKCU, GPU_PREF_KEY, exe) {
                    let merged = merge_gpu_pref(Some(&current), None);
                    if merged != current {
                        if merged.is_empty() {
                            winreg::delete_value(RegRoot::HKCU, GPU_PREF_KEY, exe)?;
                        } else {
                            set_string_backup(state, RegRoot::HKCU, GPU_PREF_KEY, exe, &merged, &format!("恢复系统 GPU 偏好：{exe}"))?;
                        }
                    }
                }
            }
        }
        "remove" => {
            let before = winreg::get(RegRoot::HKCU, GPU_PREF_KEY, exe);
            winreg::delete_value(RegRoot::HKCU, GPU_PREF_KEY, exe)?;
            if let Some(v) = before {
                let target = winreg::target_string(RegRoot::HKCU, GPU_PREF_KEY, exe);
                state.db.add_change("reg", &target, &format!("移除 GPU 偏好：{exe}"), &serde_json::to_value(v).unwrap_or(Value::Null), &Value::Null)?;
            }
        }
        _ => return Err("未知的 GPU 偏好模式".into()),
    }
    Ok(())
}

pub fn set_fso(state: &AppState, exe: &str, disabled: bool) -> Result<(), String> {
    validate_exe_path(exe)?;
    apply_fso(state, exe, disabled, &format!("{}全屏优化：{exe}", if disabled { "关闭" } else { "恢复" }))
}

fn parse_pref_mode(value: &str) -> String {
    let lower = value.to_lowercase();
    if lower.contains("gpupreference=2") {
        "high".into()
    } else if lower.contains("gpupreference=1") {
        "power".into()
    } else {
        "system".into()
    }
}

pub fn info(state: &AppState) -> Value {
    let adapters = list_adapters();
    let hags = hags_info(state);
    let panels: Vec<Value> = ["nvidia", "amd", "intel"]
        .iter()
        .map(|v| json!({ "id": v, "label": vendor_label(v), "available": panel_availability(v) }))
        .collect();
    let prefs: Vec<Value> = winreg::enum_values(RegRoot::HKCU, GPU_PREF_KEY)
        .into_iter()
        .filter_map(|(exe, val)| {
            let s = val.as_str()?.to_string();
            Some(json!({ "exe": exe, "value": s, "mode": parse_pref_mode(&s) }))
        })
        .collect();
    let layers: Vec<Value> = winreg::enum_values(RegRoot::HKCU, LAYERS_KEY)
        .into_iter()
        .filter_map(|(exe, val)| {
            let s = val.as_str().unwrap_or("").to_string();
            if s.to_lowercase().contains("disabledxmaximizedwindowedmode") {
                Some(json!({ "exe": exe, "value": s, "fsoDisabled": true }))
            } else {
                None
            }
        })
        .collect();
    json!({
        "adapters": adapters,
        "hags": hags,
        "vendorPanels": panels,
        "preferences": prefs,
        "fsoEntries": layers,
        "graphicsKey": GRAPHICS_KEY,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vram_reads_qword_other() {
        // REG_QWORD: 8546942976 字节 ≈ 8.0 GB
        let bytes = 8546942976u64.to_le_bytes().to_vec();
        assert_eq!(parse_vram(Some(RegValue::Other(11, bytes))), 8.0);
        // 传统 MemorySize (DWORD) 约 4 GB 仍可识别
        assert_eq!(parse_vram(Some(RegValue::Dword(4293918720))), 4.0);
        assert_eq!(parse_vram(None), 0.0);
    }

    #[test]
    fn gpu_pref_merge_preserves_other_tokens() {
        assert_eq!(merge_gpu_pref(None, Some("2")), "GpuPreference=2;");
        assert_eq!(
            merge_gpu_pref(Some("SwapEffectUpgradeEnable=1;"), Some("1")),
            "GpuPreference=1;SwapEffectUpgradeEnable=1;"
        );
        assert_eq!(
            merge_gpu_pref(Some("GpuPreference=2;SwapEffectUpgradeEnable=1;"), Some("1")),
            "GpuPreference=1;SwapEffectUpgradeEnable=1;"
        );
        assert_eq!(
            merge_gpu_pref(Some("GpuPreference=2;SwapEffectUpgradeEnable=1;"), None),
            "SwapEffectUpgradeEnable=1;"
        );
    }
}
