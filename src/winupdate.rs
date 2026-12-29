//! Windows 更新暂停与恢复。
use serde_json::{json, Value};

use crate::core::{set_dword_backup, set_string_backup};
use crate::state::AppState;
use crate::util::is_admin;
use crate::winreg::{self, RegRoot};
use std::time::{SystemTime, UNIX_EPOCH};

pub const UX_KEY: &str = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";
pub const POLICY_AU_KEY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU";

/// 暂停到期时间直接设置为 9999 年末，避免 35 天 / 5 周上限
pub const FAR_FUTURE: &str = "9999-12-31T23:59:59Z";
/// 扩展系统允许的最大暂停天数（约 100 年），与 9999 到期时间配合
pub const FLIGHT_MAX_PAUSE_DAYS: u32 = 36500;
/// Windows 11 22H2（Build 22621）起优先使用系统原生暂停日期；Win10 与旧版 Win11 追加组策略兼容
const LEGACY_BUILD: u32 = 22621;

pub const PAUSE_VALUE_NAMES: [&str; 6] = [
    "PauseUpdatesStartTime",
    "PauseUpdatesExpiryTime",
    "PauseFeatureUpdatesStartTime",
    "PauseFeatureUpdatesEndTime",
    "PauseQualityUpdatesStartTime",
    "PauseQualityUpdatesEndTime",
];

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

pub fn iso_from_unix_secs(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn now_utc_iso() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    iso_from_unix_secs(secs)
}

pub fn is_home_edition(edition: &str) -> bool {
    let l = edition.to_lowercase();
    l.contains("core") || l.contains("home") || l.contains("starter") || l.contains("basic")
}

pub fn is_legacy_build(build: u32) -> bool {
    build < LEGACY_BUILD
}

/// 根据系统版本选择策略：
/// - Win11 22H2 及以上：原生暂停更新日期（不写组策略、不改服务）
/// - Win10 / 旧版 Win11 专业版等：暂停日期 + NoAutoUpdate 组策略
/// - Win10 / 旧版 Win11 家庭版：暂停日期 + 自动续期（家庭版不识别组策略）
pub fn strategy_for(build: u32, edition: &str) -> &'static str {
    if is_legacy_build(build) {
        if is_home_edition(edition) {
            "pause-legacy-home"
        } else {
            "pause-legacy-policy"
        }
    } else {
        "pause"
    }
}

fn strategy_label(strategy: &str) -> &'static str {
    match strategy {
        "pause-legacy-policy" => "暂停更新日期 + NoAutoUpdate 组策略（Win10 / 旧版 Win11 兼容）",
        "pause-legacy-home" => "暂停更新日期 + 自动续期（家庭版不支持组策略）",
        _ => "系统原生暂停更新日期（Windows 11 新版机制）",
    }
}

fn pause_pairs(start: &str) -> Vec<(&'static str, String)> {
    vec![
        ("PauseUpdatesStartTime", start.to_string()),
        ("PauseUpdatesExpiryTime", FAR_FUTURE.to_string()),
        ("PauseFeatureUpdatesStartTime", start.to_string()),
        ("PauseFeatureUpdatesEndTime", FAR_FUTURE.to_string()),
        ("PauseQualityUpdatesStartTime", start.to_string()),
        ("PauseQualityUpdatesEndTime", FAR_FUTURE.to_string()),
    ]
}

fn supported(build: u32) -> bool {
    build >= 10240
}

fn mark_latest_restored(state: &AppState, subkey: &str, name: &str) {
    let target = winreg::target_string(RegRoot::HKLM, subkey, name);
    if let Some(change) = state.db.find_latest_change("reg", &target) {
        if !change.restored {
            let _ = state.db.mark_restored(change.id);
        }
    }
}

pub fn info(state: &AppState) -> Value {
    let caps = &state.caps;
    let auto_renew = state.settings_snapshot().windows_update_paused;
    let expiry = winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseUpdatesExpiryTime");
    let now = now_utc_iso();
    let paused = expiry.as_deref().map(|e| e > now.as_str()).unwrap_or(false);
    let far_future = expiry.as_deref().map(|e| e.starts_with("9999-12-31")).unwrap_or(false);
    let policy_no_auto = winreg::get_dword(RegRoot::HKLM, POLICY_AU_KEY, "NoAutoUpdate") == Some(1);
    let legacy = is_legacy_build(caps.os_build);
    let home = is_home_edition(&caps.os_edition);
    let strategy = strategy_for(caps.os_build, &caps.os_edition);
    let legacy_policy_expected = legacy && !home;
    let needs_renew = auto_renew && (!far_future || (legacy_policy_expected && !policy_no_auto));
    json!({
        "supported": supported(caps.os_build),
        "isAdmin": is_admin(),
        "osName": caps.os_name,
        "osBuild": caps.os_build,
        "osDisplayVersion": caps.os_display_version,
        "osEdition": caps.os_edition,
        "isHome": home,
        "legacy": legacy,
        "strategy": strategy,
        "strategyLabel": strategy_label(strategy),
        "autoRenew": auto_renew,
        "paused": paused,
        "farFuture": far_future,
        "needsRenew": needs_renew,
        "pauseExpiry": expiry,
        "targetDate": FAR_FUTURE,
        "policyNoAutoUpdate": policy_no_auto,
        "policyApplicable": !home,
        "uxKey": UX_KEY,
        "policyKey": POLICY_AU_KEY,
        "registry": {
            "pauseUpdatesStartTime": winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseUpdatesStartTime"),
            "pauseUpdatesExpiryTime": expiry,
            "pauseFeatureUpdatesStartTime": winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseFeatureUpdatesStartTime"),
            "pauseFeatureUpdatesEndTime": winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseFeatureUpdatesEndTime"),
            "pauseQualityUpdatesStartTime": winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseQualityUpdatesStartTime"),
            "pauseQualityUpdatesEndTime": winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseQualityUpdatesEndTime"),
            "flightSettingsMaxPauseDays": winreg::get_dword(RegRoot::HKLM, UX_KEY, "FlightSettingsMaxPauseDays"),
            "policyNoAutoUpdate": policy_no_auto,
        }
    })
}

pub fn pause(state: &AppState) -> Result<Value, String> {
    if !supported(state.caps.os_build) {
        return Err("当前 Windows 版本过低，不支持暂停更新注册表机制".into());
    }
    if !is_admin() {
        return Err("暂停 Windows 更新需要管理员权限".into());
    }
    let start = now_utc_iso();
    for (name, val) in pause_pairs(&start) {
        set_string_backup(state, RegRoot::HKLM, UX_KEY, name, &val, &format!("暂停 Windows 更新：{name}"))?;
    }
    set_dword_backup(
        state,
        RegRoot::HKLM,
        UX_KEY,
        "FlightSettingsMaxPauseDays",
        FLIGHT_MAX_PAUSE_DAYS,
        "延长 Windows 更新最大暂停天数",
    )?;
    if is_legacy_build(state.caps.os_build) && !is_home_edition(&state.caps.os_edition) {
        set_dword_backup(
            state,
            RegRoot::HKLM,
            POLICY_AU_KEY,
            "NoAutoUpdate",
            1,
            "禁用 Windows 自动更新策略 (NoAutoUpdate)",
        )?;
    }
    let mut s = state.settings_snapshot();
    s.windows_update_paused = true;
    state.save_settings(&s);
    Ok(info(state))
}

pub fn resume(state: &AppState) -> Result<Value, String> {
    if !is_admin() {
        return Err("恢复 Windows 更新需要管理员权限".into());
    }
    for name in PAUSE_VALUE_NAMES {
        winreg::delete_value(RegRoot::HKLM, UX_KEY, name)?;
        mark_latest_restored(state, UX_KEY, name);
    }
    winreg::delete_value(RegRoot::HKLM, UX_KEY, "FlightSettingsMaxPauseDays")?;
    mark_latest_restored(state, UX_KEY, "FlightSettingsMaxPauseDays");
    winreg::delete_value(RegRoot::HKLM, POLICY_AU_KEY, "NoAutoUpdate")?;
    mark_latest_restored(state, POLICY_AU_KEY, "NoAutoUpdate");
    let mut s = state.settings_snapshot();
    s.windows_update_paused = false;
    state.save_settings(&s);
    Ok(info(state))
}

/// 自动续期：启动时与每小时检查一次，若系统重置或缩短了暂停日期则重新写回 9999-12-31。
/// 仅直接修复注册表，不重复制造还原记录（首次开启时已备份原值）。
pub fn auto_renew(state: &AppState) -> Result<bool, String> {
    if !state.settings_snapshot().windows_update_paused {
        return Ok(false);
    }
    if !supported(state.caps.os_build) {
        return Err("当前 Windows 版本过低，不支持暂停更新注册表机制".into());
    }
    if !is_admin() {
        return Err("自动续期 Windows 更新暂停需要管理员权限".into());
    }
    let now = now_utc_iso();
    let existing_start = winreg::get_string(RegRoot::HKLM, UX_KEY, "PauseUpdatesStartTime");
    let start = match existing_start {
        Some(ref s) if s.len() >= 20 && s.as_str() <= now.as_str() => s.clone(),
        _ => now,
    };
    let mut changed = false;
    for (name, val) in pause_pairs(&start) {
        if winreg::get_string(RegRoot::HKLM, UX_KEY, name).as_deref() != Some(val.as_str()) {
            winreg::set_string(RegRoot::HKLM, UX_KEY, name, &val)?;
            changed = true;
        }
    }
    if winreg::get_dword(RegRoot::HKLM, UX_KEY, "FlightSettingsMaxPauseDays") != Some(FLIGHT_MAX_PAUSE_DAYS) {
        winreg::set_dword(RegRoot::HKLM, UX_KEY, "FlightSettingsMaxPauseDays", FLIGHT_MAX_PAUSE_DAYS)?;
        changed = true;
    }
    if is_legacy_build(state.caps.os_build) && !is_home_edition(&state.caps.os_edition) {
        if winreg::get_dword(RegRoot::HKLM, POLICY_AU_KEY, "NoAutoUpdate") != Some(1) {
            winreg::set_dword(RegRoot::HKLM, POLICY_AU_KEY, "NoAutoUpdate", 1)?;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_format_known_dates() {
        assert_eq!(iso_from_unix_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix_secs(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(iso_from_unix_secs(4_102_444_799), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn strategy_selection_covers_win10_and_win11() {
        assert_eq!(strategy_for(19045, "Professional"), "pause-legacy-policy");
        assert_eq!(strategy_for(19045, "Core"), "pause-legacy-home");
        assert_eq!(strategy_for(22000, "Professional"), "pause-legacy-policy");
        assert_eq!(strategy_for(22621, "Professional"), "pause");
        assert_eq!(strategy_for(26200, "Professional"), "pause");
        assert_eq!(strategy_for(26200, "Core"), "pause");
    }

    #[test]
    fn home_edition_detection() {
        assert!(is_home_edition("Core"));
        assert!(is_home_edition("CoreSingleLanguage"));
        assert!(is_home_edition("Home"));
        assert!(!is_home_edition("Professional"));
        assert!(!is_home_edition("Enterprise"));
        assert!(!is_home_edition("Education"));
    }

    #[test]
    fn pause_pairs_target_far_future() {
        let pairs = pause_pairs("2026-12-27T00:00:00Z");
        assert_eq!(pairs.len(), 6);
        for (name, val) in pairs {
            if name.ends_with("ExpiryTime") || name.ends_with("EndTime") {
                assert_eq!(val, FAR_FUTURE);
            } else {
                assert_eq!(val, "2026-12-27T00:00:00Z");
            }
        }
    }
}
