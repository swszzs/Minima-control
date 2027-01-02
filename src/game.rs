//! 游戏识别、游戏模式切换与帧率采集。
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Power::{PowerGetActiveScheme, PowerReadFriendlyName, PowerSetActiveScheme};
use windows_sys::Win32::System::Threading::OpenProcess;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::UI::WindowsAndMessaging::IsHungAppWindow;
use windows_sys::Win32::Foundation::HWND;

use crate::core::set_dword_backup;
use crate::db::GameSession;
use crate::events::{js_event, AppEvent};
use crate::processes::{apply_background_eco, apply_background_memory_control, clear_all_eco, restore_memory_priorities, set_eco_qos, set_priority};
use crate::rules::{GameRule, Rules};
use crate::state::AppState;
use crate::util::{exe_name, is_admin, now_ms, now_secs};

pub const HIGH_PERF_GUID: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE_GUID: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlanInfo {
    pub guid: String,
    pub name: String,
}

/// 持久化的待恢复电源方案记录：previous 为进入游戏模式前的方案，target 为本程序切换到的方案
const PENDING_POWER_KEY: &str = "pending_power_plan_restore";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PendingPowerRestore {
    #[serde(default)]
    previous: String,
    #[serde(default)]
    target: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub name: String,
    pub short: String,
    pub exe: String,
    pub pid: u32,
    pub genre: String,
    pub publisher: String,
    pub started_at: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SceneState {
    pub game_mode: bool,
    pub manual: bool,
    pub auto_detected: bool,
    pub game: GameInfo,
    pub started_at: u64,
    pub previous_power_plan: String,
    pub power_plan_switched: bool,
    pub notifications_muted: bool,
    pub gpu_pref_applied: bool,
    pub fso_applied: bool,
    pub eco_applied: bool,
    /// 后台内存管控接管的进程：(pid, 进程名, 原始内存优先级)
    pub memory_managed: Vec<(u32, String, u32)>,
    pub last_memory_trim_at: u64,
    pub boosted_pids: Vec<(u32, String)>,
    pub grace_since: u64,
    pub maintenance_paused: bool,
    pub sum_cpu: f64,
    pub sum_gpu: f64,
    pub sum_temp: f64,
    pub temp_n: u32,
    pub sum_power: f64,
    pub power_n: u32,
    pub max_cpu: f32,
    pub max_gpu: f32,
    pub max_temp: f32,
    pub power_w: f32,
    pub samples: u32,
    pub stutters: u32,
    pub last_stutter_at: u64,
    pub last_sample_fg: bool,
}

pub fn guid_from_str(s: &str) -> Option<GUID> {
    let s = s.trim().trim_matches(|c| c == '{' || c == '}');
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let data1 = u32::from_str_radix(parts[0], 16).ok()?;
    let data2 = u16::from_str_radix(parts[1], 16).ok()?;
    let data3 = u16::from_str_radix(parts[2], 16).ok()?;
    let p3 = parts[3].as_bytes();
    let p4 = parts[4].as_bytes();
    if p3.len() != 4 || p4.len() != 12 {
        return None;
    }
    let hex = |b: u8| -> Option<u8> { (b as char).to_digit(16).map(|v| v as u8) };
    let mut data4 = [0u8; 8];
    for i in 0..2 {
        data4[i] = (hex(p3[i * 2])? << 4) | hex(p3[i * 2 + 1])?;
    }
    for i in 0..6 {
        data4[2 + i] = (hex(p4[i * 2])? << 4) | hex(p4[i * 2 + 1])?;
    }
    Some(GUID { data1, data2, data3, data4 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_roundtrip() {
        let g = guid_from_str("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c").expect("valid guid");
        assert_eq!(guid_to_string(&g), "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        assert!(guid_from_str("not-a-guid").is_none());
        assert_eq!(guid_from_str("{8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c}").map(|g| guid_to_string(&g)), Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into()));
    }

    fn test_rules() -> Rules {
        Rules::from_parts(
            serde_json::from_str(include_str!("../rules/games.json")).unwrap(),
            serde_json::from_str(include_str!("../rules/apps.json")).unwrap(),
            serde_json::from_str(include_str!("../rules/services.json")).unwrap(),
            String::new(),
        )
    }

    #[test]
    fn heuristic_recognizes_steam_and_ue_games() {
        let rules = test_rules();
        // Steam 游戏目录自动识别
        let g = match_game_exe(&rules, "D:\\SteamLibrary\\steamapps\\common\\SomeGame\\SomeGame.exe", "somegame.exe", "", true)
            .expect("Steam 目录应识别为游戏");
        assert_eq!(g.publisher, "Steam");
        assert_eq!(g.name, "Somegame");
        // 自定义目录下的 UE 游戏：用上一级有意义的目录名作为显示名
        let g = match_game_exe(
            &rules,
            "D:\\MyGames\\Wuthering Waves Game\\Client\\Binaries\\Win64\\Client-Win64-Shipping.exe",
            "client-win64-shipping.exe",
            "",
            true,
        )
        .expect("UE 游戏应识别");
        assert_eq!(g.name, "Wuthering Waves");
        // 启动器/反作弊进程不得误判为游戏
        assert!(match_game_exe(&rules, "C:\\Program Files (x86)\\Steam\\steam.exe", "steam.exe", "", true).is_none());
        assert!(match_game_exe(&rules, "D:\\SteamLibrary\\steamapps\\common\\Game\\launcher.exe", "launcher.exe", "", true).is_none());
        // 微信/QQ 等聊天软件位于 Tencent 目录下，也不得被误判为游戏
        assert!(match_game_exe(&rules, "C:\\Program Files\\Tencent\\Weixin\\Weixin.exe", "Weixin.exe", "", true).is_none());
        assert!(match_game_exe(&rules, "C:\\Program Files\\Tencent\\QQNT\\QQ.exe", "QQ.exe", "", true).is_none());
        // 微信小程序容器 / 视频播放等组件同样属于聊天软件，不得被 Tencent 目录规则误判为游戏
        assert!(match_game_exe(
            &rules,
            "C:\\Program Files\\Tencent\\QQNT\\versions\\9.9.25\\wmpfsdk\\runtime\\WeChatAppEx.exe",
            "WeChatAppEx.exe",
            "",
            true
        )
        .is_none());
        assert!(match_game_exe(&rules, "C:\\Program Files\\Tencent\\Weixin\\WeChatPlayer.exe", "WeChatPlayer.exe", "", true).is_none());
        assert!(match_game_exe(&rules, "C:\\Program Files\\WXWork\\WXWork.exe", "WXWork.exe", "", true).is_none());
    }

    #[test]
    fn match_game_uses_title_for_minecraft_java() {
        let rules = test_rules();
        let g = match_game_exe(&rules, "C:\\Program Files\\Java\\bin\\javaw.exe", "javaw.exe", "Minecraft* 1.21.4", true)
            .expect("Minecraft Java 应通过窗口标题识别");
        assert_eq!(g.name, "Minecraft (Java)");
        assert!(match_game_exe(&rules, "C:\\Windows\\System32\\notepad.exe", "notepad.exe", "Minecraft 攻略.txt", true).is_none());
    }

    #[test]
    fn pending_power_restore_validates_previous_and_target() {
        let ok = PendingPowerRestore { previous: BALANCED_GUID.into(), target: HIGH_PERF_GUID.into() };
        assert!(pending_power_valid(&ok));
        // 原方案与目标相同或为空时视为无效，避免退出时“恢复”成高性能自身
        assert!(!pending_power_valid(&PendingPowerRestore { previous: HIGH_PERF_GUID.into(), target: HIGH_PERF_GUID.into() }));
        assert!(!pending_power_valid(&PendingPowerRestore::default()));
        assert!(!pending_power_valid(&PendingPowerRestore { previous: BALANCED_GUID.into(), target: String::new() }));
    }
}

pub fn guid_to_string(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3], g.data4[4], g.data4[5], g.data4[6], g.data4[7]
    )
}

fn plan_friendly_name(guid: &GUID, guid_str: &str) -> String {
    unsafe {
        let mut size: u32 = 0;
        PowerReadFriendlyName(std::ptr::null_mut(), guid, std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), &mut size);
        if size > 0 {
            let mut buf = vec![0u16; (size as usize) / 2 + 2];
            let mut size2 = (buf.len() * 2) as u32;
            if PowerReadFriendlyName(std::ptr::null_mut(), guid, std::ptr::null(), std::ptr::null(), buf.as_mut_ptr() as *mut u8, &mut size2) == 0 {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let name = String::from_utf16_lossy(&buf[..end]);
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    match guid_str {
        BALANCED_GUID => "平衡".into(),
        HIGH_PERF_GUID => "高性能".into(),
        ULTIMATE_GUID => "卓越性能".into(),
        _ => format!("电源方案 {}", &guid_str[..8.min(guid_str.len())]),
    }
}

pub fn get_active_power_plan() -> PowerPlanInfo {
    unsafe {
        let mut ptr: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut ptr) == 0 && !ptr.is_null() {
            let g = *ptr;
            let s = guid_to_string(&g);
            let name = plan_friendly_name(&g, &s);
            return PowerPlanInfo { guid: s, name };
        }
    }
    PowerPlanInfo { guid: BALANCED_GUID.into(), name: "平衡".into() }
}

fn set_power_plan_guid(guid_str: &str) -> Result<(), String> {
    let g = guid_from_str(guid_str).ok_or_else(|| "无效的电源方案 GUID".to_string())?;
    unsafe {
        let rc = PowerSetActiveScheme(std::ptr::null_mut(), &g);
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("切换电源方案失败（错误 {rc}，可能需要管理员权限）"))
        }
    }
}

fn ensure_high_perf_plan(state: &AppState) -> Option<String> {
    // 优先使用已保存的自建方案
    let saved = state.settings_snapshot().created_power_plan;
    if !saved.is_empty() && guid_from_str(&saved).is_some() {
        return Some(saved);
    }
    Some(HIGH_PERF_GUID.to_string())
}

fn create_high_perf_plan() -> Option<String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new(crate::util::system32_exe("powercfg.exe"))
        .args(["-duplicatescheme", HIGH_PERF_GUID])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    // 输出示例：电源方案 GUID: xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx  (高性能)
    for token in text.split_whitespace() {
        let t = token.trim_matches(|c: char| !c.is_ascii_hexdigit() && c != '-');
        if t.len() == 36 && guid_from_str(t).is_some() {
            return Some(t.to_string());
        }
    }
    None
}

fn pending_power_valid(p: &PendingPowerRestore) -> bool {
    !p.previous.is_empty() && !p.target.is_empty() && !p.previous.eq_ignore_ascii_case(&p.target)
}

fn load_pending_power_restore(db: &crate::db::Db) -> Option<PendingPowerRestore> {
    let raw = db.get_setting(PENDING_POWER_KEY)?;
    let p: PendingPowerRestore = serde_json::from_str(&raw).ok()?;
    if pending_power_valid(&p) {
        Some(p)
    } else {
        None
    }
}

fn write_pending_power_restore(state: &AppState, previous: &str, target: &str) {
    let p = PendingPowerRestore { previous: previous.to_string(), target: target.to_string() };
    if !pending_power_valid(&p) {
        return;
    }
    if let Ok(text) = serde_json::to_string(&p) {
        let _ = state.db.put_setting(PENDING_POWER_KEY, &text);
    }
}

fn clear_pending_power_restore(db: &crate::db::Db) {
    let _ = db.delete_setting(PENDING_POWER_KEY);
}

/// 按持久化记录恢复进入游戏模式前的电源方案。
/// 若当前方案已不是本程序切换到的目标方案（例如用户手动改过），只清理记录、不覆盖用户选择。
fn restore_pending_power_restore(db: &crate::db::Db, ok_msg: &str) -> Result<bool, String> {
    let Some(p) = load_pending_power_restore(db) else { return Ok(false) };
    let active = get_active_power_plan();
    if !active.guid.eq_ignore_ascii_case(&p.target) {
        clear_pending_power_restore(db);
        return Ok(false);
    }
    match set_power_plan_guid(&p.previous) {
        Ok(()) => {
            clear_pending_power_restore(db);
            db.add_log("info", "game", ok_msg);
            Ok(true)
        }
        Err(e) => Err(e),
    }
}

/// 启动时调用：上次在游戏模式下关闭/异常退出导致高性能方案未还原时自动恢复。
pub fn recover_pending_power_plan_on_startup(db: &crate::db::Db) {
    if let Err(e) = restore_pending_power_restore(db, "检测到上次游戏模式未还原高性能电源方案，已恢复原电源方案") {
        db.add_log("warn", "game", &format!("启动时恢复电源方案失败: {e}"));
    }
}

/// 程序退出时调用：若仍处于游戏模式或存在未还原记录，把电源方案恢复为进入前的方案。
pub fn restore_power_plan_on_shutdown(state: &AppState) {
    let memory_managed = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        s.memory_managed.clone()
    };
    if !memory_managed.is_empty() && restore_memory_priorities(&memory_managed) > 0 {
        if let Ok(mut s) = state.scene.lock() {
            s.memory_managed.clear();
        }
    }
    let scene_prev = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        if s.power_plan_switched && !s.previous_power_plan.is_empty() {
            Some(s.previous_power_plan.clone())
        } else {
            None
        }
    };
    if let Some(prev) = scene_prev {
        match set_power_plan_guid(&prev) {
            Ok(()) => {
                clear_pending_power_restore(&state.db);
                state.db.add_log("info", "game", "程序退出时已恢复游戏模式前的电源方案");
            }
            Err(e) => {
                state.db.add_log("warn", "game", &format!("程序退出时恢复电源方案失败: {e}"));
            }
        }
        return;
    }
    let _ = restore_pending_power_restore(&state.db, "程序退出时已恢复游戏模式前的电源方案");
}

/// 关闭「切换高性能电源方案」策略时调用：游戏模式已切换过电源方案时立即恢复原方案。
pub fn restore_power_plan_after_strategy_disabled(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>) {
    let scene_prev = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        if s.game_mode && s.power_plan_switched && !s.previous_power_plan.is_empty() {
            Some(s.previous_power_plan.clone())
        } else {
            None
        }
    };
    if let Some(prev) = scene_prev {
        match set_power_plan_guid(&prev) {
            Ok(()) => {
                clear_pending_power_restore(&state.db);
                if let Ok(mut s) = state.scene.lock() {
                    s.power_plan_switched = false;
                    s.previous_power_plan.clear();
                }
                log(state, proxy, "info", "已关闭高性能电源策略，恢复原电源方案");
                emit_scene(state, proxy);
            }
            Err(e) => log(state, proxy, "warn", &format!("恢复电源方案失败: {e}")),
        }
        return;
    }
    match restore_pending_power_restore(&state.db, "已关闭高性能电源策略，恢复原电源方案") {
        Ok(true) => {
            if let Ok(mut s) = state.scene.lock() {
                s.power_plan_switched = false;
                s.previous_power_plan.clear();
            }
            emit_scene(state, proxy);
        }
        Ok(false) => {}
        Err(e) => log(state, proxy, "warn", &format!("恢复电源方案失败: {e}")),
    }
}

pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let h = OpenProcess(0x1000 /* PROCESS_QUERY_LIMITED_INFORMATION */, 0, pid);
        if h.is_null() {
            false
        } else {
            CloseHandle(h);
            true
        }
    }
}

const GENERIC_STEMS: &[&str] = &[
    "client", "game", "b1", "shipping", "win64", "wingdk", "main", "bin", "launcher", "play", "app", "ue4", "ue5", "start", "run",
];
const GENERIC_DIRS: &[&str] = &[
    "win64", "win32", "binaries", "client", "game", "bin", "x64", "x86", "content", "shipping", "engine", "pkg", "build", "release", "saved",
];

fn pretty_name(raw: &str) -> String {
    raw.split(|c: char| c == '-' || c == '_' || c == ' ')
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("win64")
                && !s.eq_ignore_ascii_case("wingdk")
                && !s.eq_ignore_ascii_case("win32")
                && !s.eq_ignore_ascii_case("shipping")
                && !s.eq_ignore_ascii_case("client")
        })
        .map(|s| {
            let mut ch = s.chars();
            match ch.next() {
                Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn guess_publisher(exe_l: &str) -> &'static str {
    let table: &[(&str, &str)] = &[
        ("\\steamapps\\", "Steam"),
        ("\\steamlibrary\\", "Steam"),
        ("\\steam\\", "Steam"),
        ("\\epic games\\", "Epic Games"),
        ("\\wegame", "腾讯 WeGame"),
        ("\\tencent", "腾讯"),
        ("\\netease", "网易"),
        ("\\battle.net", "暴雪战网"),
        ("\\blizzard", "暴雪战网"),
        ("\\riot games", "Riot Games"),
        ("\\xboxgames\\", "Xbox"),
        ("\\gog games\\", "GOG"),
        ("\\gog galaxy\\", "GOG"),
        ("\\ea games\\", "EA"),
        ("\\origin games\\", "EA"),
        ("\\ubisoft", "Ubisoft"),
        ("\\rockstar games\\", "Rockstar Games"),
        ("\\hoyoverse", "HoYoverse"),
        ("\\mihoyo", "HoYoverse"),
        ("\\kuro games", "库洛游戏"),
        ("\\battlestate games", "Battlestate Games"),
        ("\\perfectworld", "完美世界"),
        ("\\arena breakout", "腾讯 MoreFun"),
        ("\\games\\", "游戏目录"),
        ("\\game\\", "游戏目录"),
    ];
    table
        .iter()
        .find(|(k, _)| exe_l.contains(k))
        .map(|(_, v)| *v)
        .unwrap_or("游戏目录")
}

fn heuristic_game(rules: &Rules, exe: &str, name: &str) -> Option<GameRule> {
    let exe_l = exe.to_lowercase();
    if exe_l.is_empty() {
        return None;
    }
    // 微信、QQ、浏览器等已知非游戏程序即使位于 \tencent\ 等目录下也不得按启发式识别为游戏
    if crate::metrics::is_non_game_process(name, exe) {
        return None;
    }
    let base = exe_name(&exe_l);
    if base.is_empty() {
        return None;
    }
    if rules.games.heuristic_deny.iter().any(|d| d.eq_ignore_ascii_case(&base)) {
        return None;
    }
    let in_game_dir = rules.games.heuristic_dirs.iter().any(|d| {
        let d = d.to_lowercase();
        !d.is_empty() && exe_l.contains(&d)
    });
    // 虚幻引擎（UE4/UE5）游戏：可执行文件名或路径带固定特征，即使安装在自定义目录也能自动识别
    let ue_binary = base.ends_with("-win64-shipping.exe")
        || base.ends_with("-wingdk-shipping.exe")
        || base.ends_with("-shipping.exe")
        || exe_l.contains("\\binaries\\win64\\")
        || exe_l.contains("\\binaries\\win32\\");
    if !in_game_dir && !ue_binary {
        return None;
    }
    let stem = std::path::Path::new(&exe_l)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let generic = GENERIC_STEMS.contains(&stem.as_str())
        || stem.contains("-win64-shipping")
        || stem.contains("-wingdk-shipping")
        || stem.ends_with("-shipping");
    let mut display = if generic { String::new() } else { pretty_name(&stem) };
    // 通用进程名（如 Client-Win64-Shipping.exe）优先使用上一级有意义的目录名作为游戏名
    if display.is_empty() {
        let mut cur = std::path::Path::new(&exe_l).parent();
        while let Some(dir) = cur {
            let d = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let dl = d.to_lowercase();
            if !dl.is_empty() && !GENERIC_DIRS.contains(&dl.as_str()) {
                let cleaned = d
                    .trim_end_matches(" game")
                    .trim_end_matches(" client")
                    .trim_end_matches(" binaries")
                    .trim();
                let p = pretty_name(cleaned);
                if !p.is_empty() {
                    display = p;
                    break;
                }
            }
            cur = dir.parent();
        }
    }
    if display.is_empty() {
        display = base.clone();
    }
    Some(GameRule {
        exe: base,
        name: display.clone(),
        short: display,
        genre: "自动识别".into(),
        publisher: guess_publisher(&exe_l).into(),
        custom: false,
    })
}

/// 判断某进程是否为游戏：先匹配规则库，再对前台进程使用游戏目录 / UE 引擎启发式。
pub fn match_game_exe(rules: &Rules, exe: &str, name: &str, title: &str, is_foreground: bool) -> Option<GameRule> {
    let base = if exe.is_empty() { name.to_lowercase() } else { exe_name(exe) };
    if let Some(g) = rules.find_game(&base) {
        return Some(g.clone());
    }
    // Minecraft Java 版进程名为 javaw.exe，借助窗口标题补充识别
    if (base == "javaw.exe" || base == "java.exe") && title.to_lowercase().contains("minecraft") {
        return Some(GameRule {
            exe: base,
            name: "Minecraft (Java)".into(),
            short: "我的世界".into(),
            genre: "Sandbox".into(),
            publisher: "Mojang".into(),
            custom: false,
        });
    }
    if is_foreground {
        heuristic_game(rules, exe, name)
    } else {
        None
    }
}

fn rule_to_game_info(rule: &GameRule, exe: &str, pid: u32) -> GameInfo {
    GameInfo {
        name: rule.name.clone(),
        short: if rule.short.is_empty() { rule.name.clone() } else { rule.short.clone() },
        exe: exe.to_string(),
        pid,
        genre: rule.genre.clone(),
        publisher: rule.publisher.clone(),
        started_at: now_secs(),
    }
}

pub fn scene_snapshot(state: &AppState) -> Value {
    let scene = state.scene.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
    let plan = get_active_power_plan();
    let eco_managed = state.process_cache.lock().map(|c| c.eco_managed.len() as u32).unwrap_or(0);
    let settings = state.settings_snapshot();
    json!({
        "gameMode": scene.game_mode,
        "manual": scene.manual,
        "autoDetected": scene.auto_detected,
        "game": if scene.game_mode { serde_json::to_value(&scene.game).unwrap_or(Value::Null) } else { Value::Null },
        "startedAt": scene.started_at,
        "foreground": fg,
        "maintenancePaused": scene.maintenance_paused,
        "powerPlan": { "guid": plan.guid, "name": plan.name, "switched": scene.power_plan_switched },
        "notificationsMuted": scene.notifications_muted,
        "ecoManaged": eco_managed,
        "memoryTrimmed": scene.memory_managed.len(),
        "autoDetect": settings.auto_game_mode && settings.modules.game,
        "strategy": settings.game,
        "fps": Value::Null,
    })
}

fn emit_scene(state: &AppState, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>) {
    let snap = scene_snapshot(state);
    proxy(AppEvent::Eval(js_event("scene", &snap)));
    let health = crate::commands::compute_health(state);
    proxy(AppEvent::Eval(js_event("health", &health)));
}

fn log(state: &AppState, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>, level: &str, msg: &str) {
    let entry = state.db.add_log(level, "game", msg);
    if let Ok(v) = serde_json::to_value(&entry) {
        proxy(AppEvent::Eval(js_event("log", &v)));
    }
}

pub fn enter_game_mode(
    state: &Arc<AppState>,
    proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>,
    game: Option<GameInfo>,
    manual: bool,
) -> Result<Value, String> {
    let already = state.scene.lock().map(|s| s.game_mode).unwrap_or(false);
    if already {
        let mut scene = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        if manual {
            scene.manual = true;
            scene.auto_detected = false;
        }
        drop(scene);
        emit_scene(state, proxy);
        return Ok(scene_snapshot(state));
    }
    let settings = state.settings_snapshot();
    let strategy = settings.game.clone();
    let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
    let info = match game {
        Some(g) => g,
        None => GameInfo {
            name: "手动游戏模式".into(),
            short: "GAME MODE".into(),
            exe: fg.exe.clone(),
            pid: fg.pid,
            genre: "手动".into(),
            publisher: String::new(),
            started_at: now_secs(),
        },
    };
    let now = now_ms();
    {
        let mut scene = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        *scene = SceneState {
            game_mode: true,
            manual,
            auto_detected: !manual,
            game: info.clone(),
            started_at: now,
            maintenance_paused: strategy.pause_maintenance,
            grace_since: 0,
            ..Default::default()
        };
    }

    // 1) 后台进程 EcoQoS，让出 CPU/GPU 调度资源给前台游戏
    if strategy.ecoqos_background {
        if is_admin() {
            let (count, delta) = apply_background_eco(state, true);
            if let Ok(v) = serde_json::to_value(&delta) {
                proxy(AppEvent::Eval(js_event("processes", &v)));
            }
            if let Ok(mut scene) = state.scene.lock() {
                scene.eco_applied = true;
            }
            log(state, proxy, "info", &format!("已为 {count} 个后台进程开启效率模式（EcoQoS）"));
        } else {
            log(state, proxy, "warn", "未以管理员身份运行，跳过后台进程 EcoQoS");
        }
    }
    // 游戏进程本身清除 EcoQoS 并提升优先级
    if info.pid > 0 && info.pid != std::process::id() && process_alive(info.pid) {
        let _ = set_eco_qos(info.pid, false);
        if strategy.boost_foreground {
            let cache = state.process_cache.lock().unwrap_or_else(|e| e.into_inner());
            let old = cache.items.get(&info.pid).map(|p| p.priority.clone()).unwrap_or_else(|| "normal".into());
            drop(cache);
            if set_priority(info.pid, "high").is_ok() {
                if let Ok(mut scene) = state.scene.lock() {
                    scene.boosted_pids.push((info.pid, old));
                }
            }
        }
    }

    // 1b) 后台内存管控：降低第三方后台进程内存优先级并回收工作集（不挂起、不结束进程）
    if strategy.memory_trim {
        let mut tracked: Vec<(u32, String, u32)> = Vec::new();
        let (lowered, trimmed) = apply_background_memory_control(state, &mut tracked);
        if let Ok(mut scene) = state.scene.lock() {
            scene.memory_managed = tracked;
            scene.last_memory_trim_at = now;
        }
        if lowered > 0 || trimmed > 0 {
            log(state, proxy, "info", &format!("后台内存管控：降低 {lowered} 个进程内存优先级、回收 {trimmed} 个进程工作集"));
        } else {
            log(state, proxy, "info", "后台内存管控：当前没有符合条件的第三方后台进程");
        }
    }

    // 2) 切换高性能电源方案
    if strategy.high_perf_power {
        let active = get_active_power_plan();
        let mut target = ensure_high_perf_plan(state).unwrap_or_else(|| HIGH_PERF_GUID.into());
        // 当前已是高性能（含本程序自建的高性能副本）时不再重复切换，但要继承上次未还原的原方案记录
        let already_high = active.guid == HIGH_PERF_GUID || active.guid == ULTIMATE_GUID || active.guid.eq_ignore_ascii_case(&target);
        if already_high {
            if let Some(p) = load_pending_power_restore(&state.db) {
                if p.target.eq_ignore_ascii_case(&active.guid) {
                    if let Ok(mut scene) = state.scene.lock() {
                        scene.previous_power_plan = p.previous;
                        scene.power_plan_switched = true;
                    }
                }
            }
        } else {
            if let Ok(mut scene) = state.scene.lock() {
                scene.previous_power_plan = active.guid.clone();
            }
            let mut switched = set_power_plan_guid(&target).is_ok();
            if !switched {
                // 高性能方案可能不存在，尝试创建（需要管理员）
                if let Some(created) = create_high_perf_plan() {
                    target = created.clone();
                    switched = set_power_plan_guid(&target).is_ok();
                    if switched {
                        let mut s = state.settings_snapshot();
                        s.created_power_plan = created;
                        state.save_settings(&s);
                    }
                }
            }
            if switched {
                if let Ok(mut scene) = state.scene.lock() {
                    scene.power_plan_switched = true;
                }
                // 持久化原方案，避免在游戏模式中关闭/重启程序后无法还原
                write_pending_power_restore(state, &active.guid, &target);
                log(state, proxy, "info", "已切换至高性能电源方案");
            } else {
                log(state, proxy, "warn", "无法切换高性能电源方案（可能缺少管理员权限或系统未提供该方案），其余策略继续生效");
            }
        }
    }

    // 3) 静音通知（可逆）
    if strategy.mute_notifications {
        match set_dword_backup(state, crate::winreg::RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications", "ToastEnabled", 0, "游戏模式：静音系统通知") {
            Ok(_) => {
                if let Ok(mut scene) = state.scene.lock() {
                    scene.notifications_muted = true;
                }
            }
            Err(e) => log(state, proxy, "warn", &format!("静音通知失败: {e}")),
        }
    }

    // 4) 为游戏设置 GPU 高性能偏好 / 关闭全屏优化
    let real_exe = !info.exe.is_empty() && info.exe.to_lowercase().ends_with(".exe") && info.exe.contains('\\');
    if real_exe {
        let latest_change = || state.db.list_changes(1).first().map(|c| c.id).unwrap_or(0);
        if strategy.gpu_preference {
            let before = latest_change();
            match crate::gpu::apply_gpu_preference(state, &info.exe, "high", &format!("GPU 高性能偏好：{}", info.name)) {
                Ok(_) => {
                    // 只有实际写入/覆盖了注册表时才记录，退出游戏时据此还原
                    if latest_change() > before {
                        if let Ok(mut scene) = state.scene.lock() {
                            scene.gpu_pref_applied = true;
                        }
                    }
                }
                Err(e) => log(state, proxy, "warn", &format!("设置 GPU 偏好失败: {e}")),
            }
        }
        if strategy.disable_fso {
            let before = latest_change();
            match crate::gpu::apply_fso(state, &info.exe, true, &format!("关闭全屏优化：{}", info.name)) {
                Ok(_) => {
                    if latest_change() > before {
                        if let Ok(mut scene) = state.scene.lock() {
                            scene.fso_applied = true;
                        }
                    }
                }
                Err(e) => log(state, proxy, "warn", &format!("关闭全屏优化失败: {e}")),
            }
        }
    }

    log(state, proxy, "success", &format!("进入游戏模式：{}", info.name));
    emit_scene(state, proxy);
    Ok(scene_snapshot(state))
}

pub fn exit_game_mode(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>, reason: &str) -> Result<Value, String> {
    let scene = {
        let mut guard = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.game_mode {
            drop(guard);
            let _ = restore_pending_power_restore(&state.db, "已恢复游戏模式前的电源方案");
            return Ok(scene_snapshot(state));
        }
        std::mem::take(&mut *guard)
    };
    let now = now_secs();

    // 恢复被提升优先级的进程：严格按记录的原始优先级还原，不做猜测替代
    for (pid, old) in &scene.boosted_pids {
        if process_alive(*pid) {
            if let Err(e) = set_priority(*pid, old) {
                log(state, proxy, "warn", &format!("恢复进程 {pid} 原始优先级（{old}）失败: {e}"));
            }
        }
    }
    // 恢复后台内存管控降级过的进程内存优先级
    if !scene.memory_managed.is_empty() {
        let restored = restore_memory_priorities(&scene.memory_managed);
        if restored > 0 {
            log(state, proxy, "info", &format!("已恢复 {restored} 个后台进程的内存优先级"));
        }
    }
    // 恢复电源方案
    if scene.power_plan_switched && !scene.previous_power_plan.is_empty() {
        match set_power_plan_guid(&scene.previous_power_plan) {
            Ok(()) => clear_pending_power_restore(&state.db),
            Err(e) => log(state, proxy, "warn", &format!("恢复电源方案失败: {e}")),
        }
    } else if let Err(e) = restore_pending_power_restore(&state.db, "已恢复游戏模式前的电源方案") {
        log(state, proxy, "warn", &format!("恢复电源方案失败: {e}"));
    }
    // 恢复通知
    if scene.notifications_muted {
        let _ = crate::core::restore_reg_target(state, crate::winreg::RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications", "ToastEnabled");
    }
    // 恢复游戏进程的 GPU 偏好 / 全屏优化（仅当进入游戏模式时确实写入过备份）
    if !scene.game.exe.is_empty() {
        if scene.gpu_pref_applied {
            if let Err(e) = crate::core::restore_reg_target(state, crate::winreg::RegRoot::HKCU, "Software\\Microsoft\\DirectX\\UserGpuPreferences", &scene.game.exe) {
                log(state, proxy, "warn", &format!("恢复 GPU 偏好失败: {e}"));
            }
        }
        if scene.fso_applied {
            if let Err(e) = crate::core::restore_reg_target(state, crate::winreg::RegRoot::HKCU, "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers", &scene.game.exe) {
                log(state, proxy, "warn", &format!("恢复全屏优化失败: {e}"));
            }
        }
    }
    // 恢复 EcoQoS：若启用了“后台能效”，回到桌面后继续只对后台进程开启
    if scene.eco_applied {
        clear_all_eco(state);
        if state.settings_snapshot().background_ecoqos && is_admin() {
            let (_count, delta) = apply_background_eco(state, true);
            if let Ok(v) = serde_json::to_value(&delta) {
                proxy(AppEvent::Eval(js_event("processes", &v)));
            }
        }
    }

    // 结算本次游戏会话
    let mut session_id: Option<i64> = None;
    if scene.samples > 0 {
        let avg_power = if scene.power_n > 0 { (scene.sum_power / scene.power_n as f64) as f32 } else { 0.0 };
        let session = GameSession {
            id: 0,
            game: scene.game.name.clone(),
            exe: scene.game.exe.clone(),
            started_at: scene.started_at / 1000,
            ended_at: now,
            duration_sec: now.saturating_sub(scene.started_at / 1000),
            avg_cpu: (scene.sum_cpu / scene.samples as f64) as f32,
            avg_gpu: (scene.sum_gpu / scene.samples as f64) as f32,
            max_cpu: scene.max_cpu,
            max_gpu: scene.max_gpu,
            max_temp: scene.max_temp,
            power_w: avg_power,
            stutters: scene.stutters,
            samples: scene.samples,
            auto_detected: scene.auto_detected,
        };
        match state.db.add_game_session(&session) {
            Ok(id) => {
                session_id = Some(id);
                if let Ok(v) = serde_json::to_value(&session) {
                    proxy(AppEvent::Eval(js_event("game.session", &json!({ "id": id, "session": v }))));
                }
            }
            Err(e) => log(state, proxy, "warn", &format!("保存游戏会话失败: {e}")),
        }
    }
    let reason_text = match reason {
        "foreground" => "前台已切离游戏",
        "process-exit" => "游戏进程已退出",
        "manual" => "手动退出",
        "switch" => "前台切换到其他游戏",
        _ => "退出游戏模式",
    };
    log(state, proxy, "info", &format!("退出游戏模式（{}），本次采样 {} 次，记录 {} 次卡顿事件", reason_text, scene.samples, scene.stutters));
    emit_scene(state, proxy);
    let _ = session_id;
    Ok(scene_snapshot(state))
}

/// 前台窗口变化后的场景评估：自动进入游戏模式，或启动离开宽限计时。
pub fn evaluate_foreground(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>) {
    let settings = state.settings_snapshot();
    if !settings.modules.game {
        return;
    }
    let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
    let matched = {
        let rules = state.rules.read().unwrap_or_else(|e| e.into_inner());
        match_game_exe(&rules, &fg.exe, &fg.name, &fg.title, true)
    };

    let (active, manual, auto) = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        (s.game_mode, s.manual, s.auto_detected)
    };
    if let Some(rule) = matched {
        let game = rule_to_game_info(&rule, &fg.exe, fg.pid);
        if !active {
            if settings.auto_game_mode {
                let _ = enter_game_mode(state, proxy, Some(game), false);
            }
        } else if auto && !manual {
            let current_exe = state.scene.lock().map(|s| s.game.exe.clone()).unwrap_or_default();
            if !current_exe.eq_ignore_ascii_case(&game.exe) {
                // 前台从旧游戏/误识别的程序切换到另一个游戏：先完整退出旧模式并恢复策略，再进入新游戏
                let _ = exit_game_mode(state, proxy, "switch");
                if settings.auto_game_mode {
                    let _ = enter_game_mode(state, proxy, Some(game), false);
                }
            } else {
                let mut scene = state.scene.lock().unwrap_or_else(|e| e.into_inner());
                scene.grace_since = 0;
                // 同一游戏重启后更新 PID
                if scene.game.pid != game.pid && process_alive(game.pid) {
                    scene.game.pid = game.pid;
                }
            }
        }
    } else if active && auto && !manual {
        let mut scene = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        if scene.grace_since == 0 {
            scene.grace_since = now_ms();
        }
    }
    // 规则变化时同步进程缓存中的游戏标记
    let _ = fg;
}

pub fn tick(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>) {
    let (active, manual, auto, game_pid, grace) = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        (s.game_mode, s.manual, s.auto_detected, s.game.pid, s.grace_since)
    };
    if active {
        retrim_background_memory(state, proxy);
    }
    if !active || manual || !auto {
        return;
    }
    let fg = state.foreground.lock().map(|f| f.pid).unwrap_or(0);
    let game_alive = process_alive(game_pid);
    if !game_alive {
        let _ = exit_game_mode(state, proxy, "process-exit");
        return;
    }
    if fg == game_pid {
        if let Ok(mut scene) = state.scene.lock() {
            scene.grace_since = 0;
        }
        return;
    }
    // 前台不是游戏：宽限 20 秒，避免 Alt-Tab 频繁切换策略
    if grace > 0 && now_ms().saturating_sub(grace) > 20_000 {
        let _ = exit_game_mode(state, proxy, "foreground");
    }
}

/// 游戏模式下每 3 分钟复检一次后台内存管控，覆盖游戏期间新启动或内存重新增长的第三方后台进程。
fn retrim_background_memory(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>) {
    let due = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        s.last_memory_trim_at > 0 && now_ms().saturating_sub(s.last_memory_trim_at) >= 180_000
    };
    if !due || !state.settings_snapshot().game.memory_trim {
        return;
    }
    let mut tracked = {
        let mut s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        s.last_memory_trim_at = now_ms();
        std::mem::take(&mut s.memory_managed)
    };
    let before = tracked.len();
    let (_lowered, _trimmed) = apply_background_memory_control(state, &mut tracked);
    let managed = tracked.len();
    if let Ok(mut s) = state.scene.lock() {
        s.memory_managed = tracked;
    }
    if managed > before {
        log(state, proxy, "info", &format!("后台内存管控复检：新增 {} 个后台进程纳入管控", managed - before));
    }
}

/// 每秒采样一次游戏会话指标（仅累加游戏在前台时的数据）。
pub fn sample_session(state: &Arc<AppState>) {
    let (active, game_pid, game_exe) = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        (s.game_mode, s.game.pid, s.game.exe.clone())
    };
    if !active {
        return;
    }
    let fg = state.foreground.lock().map(|f| f.clone()).unwrap_or_default();
    let is_game_fg = fg.pid == game_pid || (!game_exe.is_empty() && fg.exe.eq_ignore_ascii_case(&game_exe));
    let m = state.metrics.lock().map(|x| x.clone()).unwrap_or_default();
    let mut scene = state.scene.lock().unwrap_or_else(|e| e.into_inner());
    scene.last_sample_fg = is_game_fg;
    if !is_game_fg {
        return;
    }
    scene.samples += 1;
    scene.sum_cpu += m.cpu_usage as f64;
    scene.sum_gpu += m.gpu_usage as f64;
    if let Some(t) = m.temp_c {
        scene.sum_temp += t as f64;
        scene.temp_n += 1;
        scene.max_temp = scene.max_temp.max(t);
    }
    if let Some(p) = m.gpu_power_w {
        scene.sum_power += p as f64;
        scene.power_n += 1;
        scene.power_w = p;
    }
    scene.max_cpu = scene.max_cpu.max(m.cpu_usage);
    scene.max_gpu = scene.max_gpu.max(m.gpu_usage);

    // 卡顿事件：前台游戏窗口无响应，或 PresentMon 帧时间检测到明显掉帧（不再用“高占用”误判为卡顿）
    let hung = if fg.hwnd != 0 {
        unsafe { IsHungAppWindow(fg.hwnd as HWND) != 0 }
    } else {
        false
    };
    let now = now_ms();
    let recent_stutter = m.fps.is_some()
        && now.saturating_sub(state.stutter_ts.load(std::sync::atomic::Ordering::Relaxed)) < 1500;
    if (hung || recent_stutter) && now.saturating_sub(scene.last_stutter_at) > 3000 {
        scene.stutters += 1;
        scene.last_stutter_at = now;
    }
}

pub fn handle_power_change(state: &Arc<AppState>, proxy: &Arc<dyn Fn(AppEvent) + Send + Sync>, ac_online: bool) {
    log(state, proxy, "info", if ac_online { "检测到电源接入（AC）" } else { "检测到电池供电，重新评估场景策略" });
    let (active, switched, manual) = {
        let s = state.scene.lock().unwrap_or_else(|e| e.into_inner());
        (s.game_mode, s.power_plan_switched, s.manual)
    };
    let _ = manual;
    if active && switched {
        // 重新确认高性能方案（某些笔记本在拔插电源时会重置电源方案），优先沿用已记录的切换目标
        let target = load_pending_power_restore(&state.db)
            .map(|p| p.target)
            .unwrap_or_else(|| ensure_high_perf_plan(state).unwrap_or_else(|| HIGH_PERF_GUID.into()));
        let _ = set_power_plan_guid(&target);
    }
    emit_scene(state, proxy);
}
