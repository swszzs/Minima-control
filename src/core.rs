use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::AppState;
use crate::util::is_admin;
use crate::winreg::{self, RegRoot, RegValue};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Modules {
    pub monitor: bool,
    pub game: bool,
    pub startup: bool,
    pub cleanup: bool,
    pub debloat: bool,
    pub gpu: bool,
    pub memory: bool,
    pub network: bool,
}

impl Default for Modules {
    fn default() -> Self {
        Modules { monitor: true, game: true, startup: true, cleanup: true, debloat: true, gpu: true, memory: true, network: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub position: String,
    pub metrics: Vec<String>,
    pub opacity: f32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        OverlayConfig {
            enabled: false,
            position: "top-right".into(),
            metrics: vec!["cpu".into(), "gpu".into(), "ram".into(), "fps".into(), "temp".into(), "cpupower".into(), "gpupower".into()],
            opacity: 0.92,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameStrategy {
    pub ecoqos_background: bool,
    pub high_perf_power: bool,
    pub pause_maintenance: bool,
    pub mute_notifications: bool,
    pub gpu_preference: bool,
    pub disable_fso: bool,
    pub boost_foreground: bool,
}

impl Default for GameStrategy {
    fn default() -> Self {
        GameStrategy {
            ecoqos_background: true,
            high_perf_power: true,
            pause_maintenance: true,
            mute_notifications: false,
            // 默认不自动写入永久 GPU 偏好，避免在用户未确认时改动注册表；可在游戏模式策略中手动开启
            gpu_preference: false,
            disable_fso: false,
            boost_foreground: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub modules: Modules,
    pub auto_start: bool,
    pub launch_page: String,
    pub confirm_dangerous: bool,
    pub overlay: OverlayConfig,
    pub auto_game_mode: bool,
    pub background_ecoqos: bool,
    pub auto_maintenance: bool,
    pub maintenance_interval_min: u64,
    pub game: GameStrategy,
    pub cleanup_categories: Vec<String>,
    pub created_power_plan: String,
    pub last_maintenance: u64,
    pub recommended_applied_at: u64,
    pub update_feed_url: String,
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            modules: Modules::default(),
            // 默认开启开机自启动，用户可在设置页手动关闭
            auto_start: true,
            launch_page: "dashboard".into(),
            confirm_dangerous: true,
            overlay: OverlayConfig::default(),
            auto_game_mode: true,
            background_ecoqos: false,
            auto_maintenance: false,
            maintenance_interval_min: 60,
            game: GameStrategy::default(),
            cleanup_categories: vec![
                "userTemp".into(),
                "winTemp".into(),
                "updateCache".into(),
                "deliveryOpt".into(),
                "crashDumps".into(),
                "thumbCache".into(),
                "recycleBin".into(),
            ],
            created_power_plan: String::new(),
            last_maintenance: 0,
            recommended_applied_at: 0,
            update_feed_url: "https://cos.swszz.cn/smallest_control/latest.json".into(),
            // 默认仅后台静默检查并提醒，由用户确认后再安装；需要全自动可在更新页手动开启
            auto_update: false,
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        if self.maintenance_interval_min < 15 {
            self.maintenance_interval_min = 15;
        }
        if self.maintenance_interval_min > 1440 {
            self.maintenance_interval_min = 1440;
        }
        self.overlay.opacity = self.overlay.opacity.clamp(0.5, 1.0);
        let valid = ["top-left", "top-right", "bottom-left", "bottom-right"];
        if !valid.contains(&self.overlay.position.as_str()) {
            self.overlay.position = "top-right".into();
        }
        let allowed = ["cpu", "gpu", "ram", "temp", "power", "gpupower", "cpupower", "net", "loss", "ping", "fps", "disk", "clock"];
        for m in self.overlay.metrics.iter_mut() {
            if m == "power" {
                *m = "gpupower".into();
            }
        }
        self.overlay.metrics.retain(|m| allowed.contains(&m.as_str()));
        if self.overlay.metrics.is_empty() {
            self.overlay.metrics = vec!["cpu".into(), "gpu".into(), "ram".into()];
        }
        if self.overlay.metrics.len() > 8 {
            self.overlay.metrics.truncate(8);
        }
        let pages = ["dashboard", "performance", "game", "startup", "cleanup", "debloat", "gpu", "memory", "network", "settings"];
        if !pages.contains(&self.launch_page.as_str()) {
            self.launch_page = "dashboard".into();
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub app_version: String,
    pub os_name: String,
    pub os_build: u32,
    pub os_ubr: u32,
    pub os_display_version: String,
    pub os_edition: String,
    pub is_win11: bool,
    pub is_admin: bool,
    pub cpu_name: String,
    pub cpu_vendor: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub total_ram_gb: f32,
    pub gpu_names: Vec<String>,
    pub is_laptop: bool,
    pub supports_ecoqos: bool,
    pub supports_hags: bool,
    pub supports_thermal: bool,
    pub supports_nvidia_smi: bool,
    pub power_plan_guid: String,
    pub power_plan_name: String,
    pub hostname: String,
    pub rules_dir: String,
}

fn read_os_info() -> (String, u32, u32, String, String) {
    let sub = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let build = winreg::get_string(RegRoot::HKLM, sub, "CurrentBuildNumber")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let ubr = winreg::get_dword(RegRoot::HKLM, sub, "UBR").unwrap_or(0);
    let display = winreg::get_string(RegRoot::HKLM, sub, "DisplayVersion").unwrap_or_default();
    let edition = winreg::get_string(RegRoot::HKLM, sub, "EditionID")
        .or_else(|| winreg::get_string(RegRoot::HKLM, sub, "ProductName"))
        .unwrap_or_else(|| "Windows".into());
    let name = if build >= 22000 { "Windows 11" } else if build >= 10240 { "Windows 10" } else { "Windows" };
    (name.into(), build, ubr, display, edition)
}

pub fn read_gpu_names() -> Vec<String> {
    let base = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut out = Vec::new();
    for sub in winreg::enum_subkeys(RegRoot::HKLM, base) {
        if sub.len() != 4 || !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(desc) = winreg::get_string(RegRoot::HKLM, &format!("{base}\\{sub}"), "DriverDesc") {
            let d = desc.trim().to_string();
            if !d.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&d)) {
                out.push(d);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_report_real_memory_and_version() {
        let caps = detect_capabilities("381b4222-f694-41f0-9685-ff5bb260df2e".into(), "平衡".into());
        assert!(caps.total_ram_gb > 1.0, "total_ram_gb={}", caps.total_ram_gb);
        assert!(!caps.cpu_name.is_empty());
        assert!(caps.os_build > 0);
        assert_eq!(caps.app_version, env!("CARGO_PKG_VERSION"));
        let v = serde_json::to_value(&caps).unwrap();
        assert!(v["totalRamGb"].as_f64().unwrap() > 1.0, "json={v}");
        assert!(v["supportsThermal"].is_boolean());
        assert!(v["supportsNvidiaSmi"].is_boolean());
        assert!(Settings::default().auto_start, "默认应开启开机自启动");
    }
}

pub fn detect_capabilities(power_plan_guid: String, power_plan_name: String) -> Capabilities {
    let (os_name, os_build, os_ubr, os_display_version, os_edition) = read_os_info();
    let cpu_name = winreg::get_string(RegRoot::HKLM, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString")
        .unwrap_or_else(|| "Unknown CPU".into())
        .trim()
        .to_string();
    let cpu_vendor = winreg::get_string(RegRoot::HKLM, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "VendorIdentifier")
        .unwrap_or_else(|| if cpu_name.to_lowercase().contains("amd") { "AuthenticAMD".into() } else { "GenuineIntel".into() });
    let cpu_threads = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
    let cpu_cores = sysinfo::System::physical_core_count().ok().unwrap_or(cpu_threads as usize / 2).max(1) as u32;
    let total_ram = sysinfo::System::new()
        .map(|mut s| {
            s.refresh_memory();
            s.total_memory()
        })
        .unwrap_or(0) as f32
        / 1_073_741_824.0;
    let gpu_names = read_gpu_names();
    let nvidia_smi = crate::util::system32_exe("nvidia-smi.exe").is_file()
        || crate::util::system32_exe("nvml.dll").is_file()
        || std::env::var("PATH").map(|p| p.to_lowercase().contains("nvidia")).unwrap_or(false);
    let battery = unsafe {
        let mut s: windows_sys::Win32::System::Power::SYSTEM_POWER_STATUS = std::mem::zeroed();
        if windows_sys::Win32::System::Power::GetSystemPowerStatus(&mut s) != 0 {
            s.BatteryFlag != 128 && s.BatteryFlag != 255
        } else {
            false
        }
    };
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "MINIMA-PC".into());
    Capabilities {
        app_version: env!("CARGO_PKG_VERSION").into(),
        os_name: os_name.clone(),
        os_build,
        os_ubr,
        os_display_version,
        os_edition,
        is_win11: os_build >= 22000,
        is_admin: is_admin(),
        cpu_name,
        cpu_vendor,
        cpu_cores,
        cpu_threads,
        total_ram_gb: (total_ram * 10.0).round() / 10.0,
        gpu_names,
        is_laptop: battery,
        supports_ecoqos: os_build >= 16299,
        supports_hags: os_build >= 19041,
        supports_thermal: crate::metrics::probe_thermal(),
        supports_nvidia_smi: nvidia_smi,
        power_plan_guid,
        power_plan_name,
        hostname,
        rules_dir: crate::rules::rules_dir().to_string_lossy().to_string(),
    }
}

/// 写入注册表并记录备份，用于一键还原。
pub fn set_reg_backup(
    state: &AppState,
    root: RegRoot,
    subkey: &str,
    name: &str,
    value: &RegValue,
    label: &str,
) -> Result<(), String> {
    let before = winreg::get(root, subkey, name);
    let target = winreg::target_string(root, subkey, name);
    // 如果当前值与目标一致，不重复写入，避免制造多余备份
    if let Some(ref b) = before {
        if format!("{b:?}") == format!("{value:?}") {
            return Ok(());
        }
    }
    winreg::set(root, subkey, name, value)?;
    let before_json = match before {
        Some(v) => serde_json::to_value(v).unwrap_or(Value::Null),
        None => Value::Null,
    };
    let after_json = serde_json::to_value(value).unwrap_or(Value::Null);
    state.db.add_change("reg", &target, label, &before_json, &after_json)?;
    Ok(())
}

pub fn set_dword_backup(state: &AppState, root: RegRoot, subkey: &str, name: &str, value: u32, label: &str) -> Result<(), String> {
    set_reg_backup(state, root, subkey, name, &RegValue::Dword(value), label)
}

pub fn set_string_backup(state: &AppState, root: RegRoot, subkey: &str, name: &str, value: &str, label: &str) -> Result<(), String> {
    set_reg_backup(state, root, subkey, name, &RegValue::Sz(value.to_string()), label)
}

pub fn restore_reg_target(state: &AppState, root: RegRoot, subkey: &str, name: &str) -> Result<bool, String> {
    let target = winreg::target_string(root, subkey, name);
    if let Some(change) = state.db.find_latest_change("reg", &target) {
        restore_change_inner(state, &change)?;
        state.db.mark_restored(change.id)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn restore_change_inner(_state: &AppState, change: &crate::db::ChangeRecord) -> Result<(), String> {
    match change.kind.as_str() {
        "reg" => {
            let (root, subkey, name) = winreg::parse_target(&change.target).ok_or_else(|| "无效的注册表备份目标".to_string())?;
            if change.before.is_null() {
                winreg::delete_value(root, &subkey, &name)
            } else {
                let v: RegValue = serde_json::from_value(change.before.clone()).map_err(|e| format!("备份数据损坏: {e}"))?;
                winreg::set(root, &subkey, &name, &v)
            }
        }
        "startup_file" => {
            let original = std::path::PathBuf::from(&change.target);
            let quarantine = change.after.as_str().unwrap_or_default();
            if std::path::Path::new(quarantine).exists() {
                if let Some(parent) = original.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::rename(quarantine, &original).map_err(|e| format!("恢复启动文件失败: {e}"))?;
            }
            Ok(())
        }
        "run_rename" => {
            #[derive(Deserialize)]
            struct Data {
                root: String,
                subkey: String,
                name: String,
                value: RegValue,
            }
            let (_, disabled_subkey, disabled_name) = winreg::parse_target(&change.target).ok_or_else(|| "无效的启动项备份".to_string())?;
            let _ = disabled_subkey;
            let data: Data = serde_json::from_value(change.before.clone()).map_err(|e| format!("启动项备份损坏: {e}"))?;
            let root = RegRoot::parse(&data.root).ok_or_else(|| "无效的根键".to_string())?;
            winreg::delete_value(root, &data.subkey, &disabled_name)?;
            winreg::set(root, &data.subkey, &data.name, &data.value)
        }
        "dns" => {
            #[derive(Deserialize)]
            struct DnsBackup {
                #[serde(default)]
                servers: Vec<String>,
                #[serde(default)]
                dhcp: bool,
                #[serde(default)]
                servers_v6: Vec<String>,
                #[serde(default)]
                dhcp_v6: bool,
            }
            let backup: DnsBackup = serde_json::from_value(change.before.clone()).map_err(|e| format!("DNS 备份损坏: {e}"))?;
            let v4 = if backup.dhcp || backup.servers.is_empty() { None } else { Some(backup.servers.as_slice()) };
            let v6 = if backup.dhcp_v6 || backup.servers_v6.is_empty() { None } else { Some(backup.servers_v6.as_slice()) };
            crate::network::apply_dns_for_target(&change.target, v4, v6)
        }
        other => Err(format!("未知的备份类型: {other}")),
    }
}
