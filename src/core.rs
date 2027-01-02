//! 应用配置模型（模块开关 / 悬浮窗 / 游戏策略）与能力探测。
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
    pub winupdate: bool,
}

impl Default for Modules {
    fn default() -> Self {
        // 功能模块默认全部开启；其余开关默认关闭，点击「一键推荐设置」后再按推荐开启
        Modules { monitor: true, game: true, startup: true, cleanup: true, debloat: true, gpu: true, memory: true, network: true, winupdate: true }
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
            // 开关默认关闭；位置、指标与不透明度采用推荐预设，开启后即为推荐外观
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
    /// 后台内存管控：降低第三方后台进程内存优先级并回收其工作集（非挂起/非结束）
    pub memory_trim: bool,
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
            // 开关默认全部关闭，点击「一键推荐设置」后按推荐开启
            ecoqos_background: false,
            memory_trim: false,
            high_perf_power: false,
            pause_maintenance: false,
            mute_notifications: false,
            gpu_preference: false,
            disable_fso: false,
            boost_foreground: false,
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
    pub auto_memory_clean: bool,
    pub memory_clean_threshold: u32,
    pub memory_clean_interval_min: u64,
    pub memory_clean_methods: Vec<String>,
    pub last_memory_clean: u64,
    pub game: GameStrategy,
    pub cleanup_categories: Vec<String>,
    pub created_power_plan: String,
    pub last_maintenance: u64,
    pub recommended_applied_at: u64,
    pub update_feed_url: String,
    pub auto_update: bool,
    /// 是否由 Minima 暂停 Windows 更新并自动续期到 9999-12-31
    pub windows_update_paused: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            modules: Modules::default(),
            // 必要开关默认开启；其余优化类开关默认关闭，点击「一键推荐设置」后按推荐开启
            auto_start: true,
            launch_page: "dashboard".into(),
            confirm_dangerous: true,
            overlay: OverlayConfig::default(),
            auto_game_mode: false,
            background_ecoqos: false,
            auto_maintenance: false,
            maintenance_interval_min: 60,
            auto_memory_clean: false,
            memory_clean_threshold: 90,
            memory_clean_interval_min: 30,
            memory_clean_methods: Vec::new(),
            last_memory_clean: 0,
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
            // 更新源地址不在此明文保存，由内置端点模块在运行时提供
            update_feed_url: String::new(),
            // 默认仅后台静默检查并提醒，由用户确认后再安装；需要全自动可在更新页手动开启
            auto_update: false,
            // 暂停 Windows 更新属于优化开关，默认关闭，需在「更新管理」页手动开启
            windows_update_paused: false,
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        // 旧版本可能把更新源地址明文持久化在设置里，这里统一清理
        self.update_feed_url.clear();
        if self.maintenance_interval_min < 15 {
            self.maintenance_interval_min = 15;
        }
        if self.maintenance_interval_min > 1440 {
            self.maintenance_interval_min = 1440;
        }
        if self.memory_clean_threshold != 0 && !(50..=99).contains(&self.memory_clean_threshold) {
            self.memory_clean_threshold = 90;
        }
        if self.memory_clean_interval_min != 0 && !(5..=1440).contains(&self.memory_clean_interval_min) {
            self.memory_clean_interval_min = 30;
        }
        self.memory_clean_methods = crate::memory::sanitize_method_keys(&self.memory_clean_methods);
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
        let pages = ["dashboard", "performance", "game", "startup", "cleanup", "debloat", "gpu", "memory", "network", "winupdate", "update", "settings"];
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
        assert!(Settings::default().auto_start, "开机自启动默认开启");
    }

    #[test]
    fn memory_clean_settings_defaults_and_clamp() {
        let mut s = Settings::default();
        assert!(!s.auto_memory_clean, "自动内存清理默认关闭");
        assert!(!s.overlay.enabled, "桌面性能悬浮窗默认关闭");
        assert!(!s.background_ecoqos, "后台能效默认关闭");
        assert!(!s.auto_maintenance, "自动维护默认关闭");
        assert!(!s.auto_game_mode, "自动识别游戏默认关闭");
        assert!(!s.game.gpu_preference, "GPU 高性能偏好默认关闭");
        assert!(!s.game.memory_trim, "后台内存管控默认关闭");
        assert!(!s.game.mute_notifications && !s.game.disable_fso, "谨慎项默认关闭");
        assert!(!s.auto_update, "自动更新默认关闭");
        assert!(s.auto_start && s.confirm_dangerous, "开机自启动与危险操作二次确认默认开启");
        assert!(s.modules.monitor && s.modules.game && s.modules.memory && s.modules.network && s.modules.winupdate, "功能模块默认全部开启");
        assert_eq!(s.memory_clean_threshold, 90);
        assert_eq!(s.memory_clean_interval_min, 30);
        assert!(s.memory_clean_methods.is_empty(), "清理方式开关默认关闭");
        s.memory_clean_threshold = 10;
        s.memory_clean_interval_min = 1;
        s.memory_clean_methods = vec!["bad".into()];
        s.clamp();
        assert_eq!(s.memory_clean_threshold, 90);
        assert_eq!(s.memory_clean_interval_min, 30);
        let expected: Vec<String> = crate::memory::DEFAULT_MEMORY_METHODS.iter().map(|x| x.to_string()).collect();
        assert_eq!(s.memory_clean_methods, expected);
        // 允许显式关闭阈值/定时触发
        s.memory_clean_threshold = 0;
        s.memory_clean_interval_min = 0;
        s.clamp();
        assert_eq!(s.memory_clean_threshold, 0);
        assert_eq!(s.memory_clean_interval_min, 0);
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

pub fn restore_change_inner(state: &AppState, change: &crate::db::ChangeRecord) -> Result<(), String> {
    match change.kind.as_str() {
        "reg" => {
            let (root, subkey, name) = winreg::parse_target(&change.target).ok_or_else(|| "无效的注册表备份目标".to_string())?;
            let result = if change.before.is_null() {
                winreg::delete_value(root, &subkey, &name)
            } else {
                let v: RegValue = serde_json::from_value(change.before.clone()).map_err(|e| format!("备份数据损坏: {e}"))?;
                winreg::set(root, &subkey, &name, &v)
            };
            // 从「设置与还原」还原 Windows 更新相关注册表时，同步关闭自动续期开关，避免还原后又被自动写回
            if result.is_ok()
                && (subkey.eq_ignore_ascii_case(crate::winupdate::UX_KEY)
                    || subkey.eq_ignore_ascii_case(crate::winupdate::POLICY_AU_KEY))
            {
                let mut s = state.settings_snapshot();
                if s.windows_update_paused {
                    s.windows_update_paused = false;
                    state.save_settings(&s);
                }
            }
            result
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
        "run_once_remove" => {
            #[derive(Deserialize)]
            struct Data {
                root: String,
                subkey: String,
                name: String,
                value: RegValue,
            }
            let data: Data = serde_json::from_value(change.before.clone()).map_err(|e| format!("RunOnce 备份损坏: {e}"))?;
            let root = RegRoot::parse(&data.root).ok_or_else(|| "无效的根键".to_string())?;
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
