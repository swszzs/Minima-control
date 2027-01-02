//! IPC 命令分发、事件推送与健康评分。
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::core::{restore_change_inner, Settings};
use crate::events::{js_event, AppEvent};
use crate::state::AppState;
use crate::util::{is_admin, now_ms, now_secs, open_target};
use crate::winreg::{self, RegRoot};

pub type Emit = Arc<dyn Fn(AppEvent) + Send + Sync>;

pub fn emit(proxy: &Emit, name: &str, payload: &Value) {
    proxy(AppEvent::Eval(js_event(name, payload)));
}

pub fn log_emit(state: &AppState, proxy: &Emit, level: &str, module: &str, message: &str) {
    let entry = state.db.add_log(level, module, message);
    if let Ok(v) = serde_json::to_value(&entry) {
        emit(proxy, "log", &v);
    }
}

pub fn compute_health(state: &AppState) -> Value {
    // 健康分需要枚举启动项 / 服务 / 隐私项，开销较大；短时缓存并在系统变更时主动失效
    if let Ok(cache) = state.health_cache.lock() {
        if let Some((ts, v)) = cache.as_ref() {
            // 健康分依赖启动项/服务/隐私枚举，开销较大；10 秒缓存，系统变更时由主动失效保证及时刷新
            if now_ms().saturating_sub(*ts) < 10_000 {
                return v.clone();
            }
        }
    }
    let value = compute_health_uncached(state);
    if let Ok(mut cache) = state.health_cache.lock() {
        *cache = Some((now_ms(), value.clone()));
    }
    value
}

fn compute_health_uncached(state: &AppState) -> Value {
    let settings = state.settings_snapshot();
    let (enabled_startup, auto_services, _total) = crate::startup::counts(state);
    let (privacy_active, privacy_total) = crate::debloat::privacy_summary(state);

    let startup_score = (100 - enabled_startup as i32 * 7).clamp(20, 100);
    let service_score = (100 - (auto_services as i32 - 45).max(0)).clamp(25, 100);
    let privacy_score = if privacy_total > 0 { 30 + (privacy_active as i32 * 70 / privacy_total as i32) } else { 100 };
    // 健康分只衡量系统侧状态；悬浮窗属于本工具自身功能，不作为加减分项
    let mut perf_score = 55i32;
    if settings.background_ecoqos {
        perf_score += 15;
    }
    if settings.auto_game_mode && settings.modules.game {
        perf_score += 10;
    }
    if settings.game.ecoqos_background {
        perf_score += 10;
    }
    if settings.game.memory_trim {
        perf_score += 10;
    }
    if settings.game.high_perf_power {
        perf_score += 10;
    }
    let perf_score = perf_score.clamp(0, 100);
    let total = ((startup_score * 25 + service_score * 15 + privacy_score * 25 + perf_score * 35) as f32 / 100.0).round() as i32;
    json!({
        "score": total.clamp(0, 100),
        "parts": {
            "startup": { "score": startup_score, "enabled": enabled_startup },
            "services": { "score": service_score, "auto": auto_services },
            "privacy": { "score": privacy_score, "active": privacy_active, "total": privacy_total },
            "performance": { "score": perf_score },
        }
    })
}

fn rules_payload(state: &AppState) -> Value {
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let dir = crate::rules::rules_dir();
    let game_exists = dir.join(crate::rules::GAME_FILE).is_file();
    let apps_exists = dir.join(crate::rules::APPS_FILE).is_file();
    let services_exists = dir.join(crate::rules::SERVICES_FILE).is_file();
    let custom_games = rules.games.games.iter().filter(|g| g.custom).count();
    let last_sync_at = state
        .db
        .get_setting("rules_last_sync_at")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    json!({
        "games": rules.games.games,
        "version": rules.games.version,
        "updated": rules.games.updated,
        "note": rules.games.note,
        "rulesDir": dir.to_string_lossy(),
        "appsCount": rules.apps.catalog.len(),
        "servicesWhitelist": rules.services.whitelist.len(),
        "gamesVersion": rules.games.version,
        "gamesUpdated": rules.games.updated,
        "gamesCount": rules.games.games.len(),
        "customGames": custom_games,
        "appsVersion": rules.apps.version,
        "appsUpdated": rules.apps.updated,
        "appsNote": rules.apps.note,
        "servicesVersion": rules.services.version,
        "servicesUpdated": rules.services.updated,
        "servicesNote": rules.services.note,
        "servicesKnown": rules.services.known.len(),
        "allDownloaded": game_exists && apps_exists && services_exists,
        "lastSyncAt": last_sync_at,
        "files": {
            "game": {
                "file": crate::rules::GAME_FILE,
                "label": "游戏识别规则",
                "exists": game_exists,
                "version": rules.games.version,
                "updated": rules.games.updated,
                "count": rules.games.games.len(),
                "customCount": custom_games,
            },
            "apps": {
                "file": crate::rules::APPS_FILE,
                "label": "应用目录规则",
                "exists": apps_exists,
                "version": rules.apps.version,
                "updated": rules.apps.updated,
                "count": rules.apps.catalog.len(),
            },
            "services": {
                "file": crate::rules::SERVICES_FILE,
                "label": "服务白名单规则",
                "exists": services_exists,
                "version": rules.services.version,
                "updated": rules.services.updated,
                "count": rules.services.whitelist.len(),
                "knownCount": rules.services.known.len(),
            },
        },
    })
}

/// 同步云端规则：manual=false 时用于启动后/后台自动检查（失败静默保留本地规则）；
/// manual=true 时由设置页手动触发，可指定单个文件或同步全部三个文件。
fn check_rules_update(state: &Arc<AppState>, proxy: &Emit, manual: bool, only: Option<&str>) -> Result<Value, String> {
    let had_any = crate::rules::any_rule_downloaded();
    let report = crate::rules::sync_rules(only)?;
    let any_success = report.results.iter().any(|r| r.status != "error");
    if any_success {
        let _ = state.db.put_setting("rules_last_sync_at", &now_secs().to_string());
    }
    if report.changed {
        state.reload_rules();
        let delta = crate::processes::reconcile(state);
        emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
        crate::game::evaluate_foreground(state, proxy);
        emit(proxy, "library", &rules_payload(state));
        state.invalidate_health();
        emit(proxy, "health", &compute_health(state));
        let parts: Vec<String> = report
            .results
            .iter()
            .filter(|r| r.status == "updated")
            .map(|r| format!("{} v{}（{} 条）", r.file, r.version, r.count))
            .collect();
        let action = if !had_any { "已自动下载云端规则" } else { "规则已同步更新" };
        log_emit(state, proxy, "success", "rules", &format!("{action}：{}", parts.join("、")));
        if !report.errors.is_empty() {
            log_emit(state, proxy, "warn", "rules", &format!("部分规则同步失败：{}", report.errors.join("；")));
        }
    } else if report.errors.is_empty() {
        if manual {
            let parts: Vec<String> = report
                .results
                .iter()
                .map(|r| format!("{} v{}", r.file, r.version))
                .collect();
            log_emit(state, proxy, "info", "rules", &format!("规则已是最新：{}", parts.join(" / ")));
        }
    } else if manual {
        log_emit(state, proxy, "warn", "rules", &format!("同步云端规则失败：{}", report.errors.join("；")));
    }
    if manual && !any_success {
        return Err(report.errors.join("；"));
    }
    let library = rules_payload(state);
    let version = state.rules.read().map(|r| r.games.version).unwrap_or(0);
    Ok(json!({
        "updated": report.changed,
        "version": version,
        "library": library,
        "results": report.results,
        "updatedFiles": report.updated_files,
        "failedFiles": report.failed_files,
        "errors": report.errors,
    }))
}

fn process_summary(state: &AppState) -> Value {
    let cache = state.process_cache.lock().unwrap_or_else(|e| e.into_inner());
    let fg = state.foreground.lock().map(|f| f.pid).unwrap_or(0);
    let game_pid = state.scene.lock().map(|s| s.game.pid).unwrap_or(0);
    json!({
        "total": cache.items.len(),
        "eco": cache.items.values().filter(|p| p.eco).count(),
        "foregroundPid": fg,
        "gamePid": game_pid,
    })
}

fn bootstrap(state: &Arc<AppState>) -> Value {
    let settings = state.settings_snapshot();
    let metrics = state.metrics.lock().map(|m| m.clone()).unwrap_or_default();
    let metrics_history = state.metrics_history.lock().map(|h| h.clone()).unwrap_or_default();
    let processes = crate::processes::full_process_list(state);
    let logs = state.db.recent_logs(30);
    let sessions = state.db.list_game_sessions(20);
    let changes = state.db.list_changes(40);
    json!({
        "capabilities": state.caps,
        "settings": settings,
        "metrics": metrics,
        "metricsHistory": metrics_history,
        "scene": crate::game::scene_snapshot(state),
        "processes": processes,
        "processSummary": process_summary(state),
        "logs": logs,
        "health": compute_health(state),
        "library": rules_payload(state),
        "sessions": sessions,
        "changes": changes,
        "unrestored": state.db.count_unrestored(),
        "startedAt": state.started_at,
    })
}

fn merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(existing) => merge_json(existing, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

const AUTOSTART_TASK_NAME: &str = "Minima";
const AUTOSTART_RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// 读取计划任务 XML，确认任务已指向当前程序且以最高权限在登录时触发
fn autostart_task_matches(exe: &str) -> bool {
    let path = crate::util::env_path("SystemRoot").join("System32\\Tasks").join(AUTOSTART_TASK_NAME);
    let Ok(bytes) = std::fs::read(&path) else { return false };
    let xml = if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(&bytes).to_string()
    };
    let lower = xml.to_lowercase();
    lower.contains("highestavailable") && lower.contains("<logontrigger") && lower.contains(&exe.to_lowercase())
}

fn register_autostart_task(exe: &str) -> Result<(), String> {
    let exe_esc = ps_quote(exe);
    let dir_esc = ps_quote(
        &std::path::Path::new(exe)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
    );
    let script = format!(
        "$ErrorActionPreference='Stop'; $exe='{exe}'; $dir='{dir}'; \
         $user=[System.Security.Principal.WindowsIdentity]::GetCurrent().Name; \
         $action=New-ScheduledTaskAction -Execute $exe -WorkingDirectory $dir; \
         $trigger=New-ScheduledTaskTrigger -AtLogOn -User $user; \
         $principal=New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest; \
         $settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew; \
         Register-ScheduledTask -TaskName '{task}' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null",
        exe = exe_esc,
        dir = dir_esc,
        task = AUTOSTART_TASK_NAME
    );
    crate::util::run_ps(&script).map(|_| ())
}

fn unregister_autostart_task() -> Result<(), String> {
    let script = format!("Unregister-ScheduledTask -TaskName '{}' -Confirm:$false -ErrorAction SilentlyContinue", AUTOSTART_TASK_NAME);
    crate::util::run_ps(&script).map(|_| ())
}

fn apply_autostart(enable: bool) -> Result<(), String> {
    if enable {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // 仅正式主程序 Minima.exe 同步自启动，避免运行更新包/临时副本时覆盖自启动路径
        let is_main_exe = exe.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("Minima.exe")).unwrap_or(false);
        if !is_main_exe {
            return Ok(());
        }
        let exe_s = exe.to_string_lossy().to_string();
        if !autostart_task_matches(&exe_s) {
            register_autostart_task(&exe_s)?;
        }
    } else {
        let _ = unregister_autostart_task();
    }
    // 旧版本写入当前用户 Run 键，登录时无法提权（会以标准权限启动或被 UAC 拦截），
    // 迁移到计划任务后清理旧 Run 键，避免重复启动
    let _ = winreg::delete_value(RegRoot::HKCU, AUTOSTART_RUN_KEY, "Minima");
    let _ = winreg::delete_value(RegRoot::HKCU, AUTOSTART_RUN_KEY, "NexusControl");
    let _ = winreg::delete_value(RegRoot::HKCU, AUTOSTART_RUN_KEY, "MinimaDisabled__Minima");
    let _ = winreg::delete_value(RegRoot::HKCU, AUTOSTART_RUN_KEY, "NexusDisabled__Minima");
    Ok(())
}

fn apply_recommended_startup(state: &Arc<AppState>, proxy: &Emit) -> Result<Value, String> {
    let items = crate::startup::list_startup(state);
    let mut disabled = 0u32;
    let mut skipped = 0u32;
    let mut errors: Vec<String> = Vec::new();
    for item in items {
        if !item.enabled || !item.can_toggle {
            continue;
        }
        if !matches!(item.kind.as_str(), "run" | "startupFolder" | "uwp") {
            continue;
        }
        if item.risk != "safe" {
            continue;
        }
        // 本工具自身的开机自启动受保护，不参与一键优化
        if crate::startup::is_self_item(&item) {
            continue;
        }
        if item.kind == "uwp" {
            // UWP 启动任务风险偏高，推荐方案只处理传统启动项与启动文件夹
            skipped += 1;
            continue;
        }
        match crate::startup::toggle(state, &item.id, false) {
            Ok(_) => disabled += 1,
            Err(e) => {
                if errors.len() < 5 {
                    errors.push(format!("{}：{}", item.name, e));
                }
                skipped += 1;
            }
        }
    }
    log_emit(state, proxy, "success", "startup", &format!("启动项推荐方案已应用：禁用 {} 项安全启动项，跳过 {} 项", disabled, skipped));
    state.invalidate_health();
    emit(proxy, "health", &compute_health(state));
    Ok(json!({ "disabled": disabled, "skipped": skipped, "errors": errors }))
}

fn recommended_settings(state: &AppState) -> Settings {
    let defaults = Settings::default();
    let mut s = state.settings_snapshot();
    // 一键推荐：显式开启所有推荐开关；自动更新、静音通知、关闭全屏优化等非推荐项保持原状态/关闭
    s.modules = crate::core::Modules {
        monitor: true,
        game: true,
        startup: true,
        cleanup: true,
        debloat: true,
        gpu: true,
        memory: true,
        network: true,
        winupdate: true,
    };
    s.auto_start = true;
    s.auto_game_mode = true;
    s.background_ecoqos = true;
    s.confirm_dangerous = true;
    s.overlay = crate::core::OverlayConfig { enabled: true, ..crate::core::OverlayConfig::default() };
    s.auto_maintenance = true;
    s.maintenance_interval_min = 60;
    s.auto_memory_clean = true;
    s.memory_clean_threshold = defaults.memory_clean_threshold;
    s.memory_clean_interval_min = defaults.memory_clean_interval_min;
    s.memory_clean_methods = crate::memory::DEFAULT_MEMORY_METHODS.iter().map(|x| x.to_string()).collect();
    s.game = crate::core::GameStrategy {
        ecoqos_background: true,
        memory_trim: true,
        high_perf_power: true,
        pause_maintenance: true,
        mute_notifications: false,
        gpu_preference: true,
        disable_fso: false,
        boost_foreground: true,
    };
    s.cleanup_categories = defaults.cleanup_categories;
    s.recommended_applied_at = now_secs();
    s
}

pub fn handle_command(state: &Arc<AppState>, proxy: &Emit, cmd: &str, args: &Value) -> Result<Value, String> {
    let arg_str = |key: &str| -> Option<String> { args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string()) };
    let arg_bool = |key: &str, default: bool| -> bool { args.get(key).and_then(|v| v.as_bool()).unwrap_or(default) };
    match cmd {
        "bootstrap" => Ok(bootstrap(state)),
        "health.get" => Ok(compute_health(state)),
        "metrics.snapshot" => Ok(serde_json::to_value(state.metrics.lock().map(|m| m.clone()).unwrap_or_default()).unwrap_or(Value::Null)),
        "processes.list" => Ok(json!({ "items": crate::processes::full_process_list(state), "summary": process_summary(state) })),
        "processes.reconcile" => {
            let delta = crate::processes::reconcile(state);
            Ok(serde_json::to_value(delta).unwrap_or(Value::Null))
        }
        "process.watch" => {
            let watching = arg_bool("watching", false);
            if let Ok(mut cache) = state.process_cache.lock() {
                cache.watched = watching;
            }
            let delta = crate::processes::reconcile(state);
            Ok(serde_json::to_value(delta).unwrap_or(Value::Null))
        }
        "process.setEco" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let enabled = arg_bool("enabled", false);
            let info = crate::processes::apply_eco_to_pid(state, pid, enabled)?;
            emit(
                proxy,
                "processes",
                &json!({ "updated": [info], "removed": [], "ts": now_ms(), "summary": crate::processes::current_summary(state) }),
            );
            log_emit(state, proxy, "info", "process", &format!("{}进程 {} (PID {}) 的效率模式", if enabled { "开启" } else { "关闭" }, info.name, pid));
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        }
        "process.setPriority" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let priority = arg_str("priority").unwrap_or_else(|| "normal".into());
            {
                let cache = state.process_cache.lock().map_err(|_| "缓存不可用".to_string())?;
                if cache.items.get(&pid).map(|p| p.protected).unwrap_or(true) {
                    return Err("受保护的系统进程不支持调整优先级".into());
                }
            }
            crate::processes::set_priority(pid, &priority)?;
            let updated = if let Ok(mut cache) = state.process_cache.lock() {
                if let Some(p) = cache.items.get_mut(&pid) {
                    p.priority = priority.clone();
                    Some(p.clone())
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(p) = updated.clone() {
                emit(
                    proxy,
                    "processes",
                    &json!({ "updated": [p], "removed": [], "ts": now_ms(), "summary": crate::processes::current_summary(state) }),
                );
            }
            Ok(json!({ "updated": updated }))
        }
        "process.kill" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let (name, protected) = {
                let cache = state.process_cache.lock().map_err(|_| "缓存不可用".to_string())?;
                match cache.items.get(&pid) {
                    Some(p) => (p.name.clone(), p.protected),
                    None => return Err("进程不存在或已退出".into()),
                }
            };
            if protected {
                return Err("受保护的系统进程或本程序自身不可结束".into());
            }
            crate::processes::kill_process(pid)?;
            if let Ok(mut cache) = state.process_cache.lock() {
                cache.items.remove(&pid);
                cache.eco_managed.remove(&pid);
            }
            emit(
                proxy,
                "processes",
                &json!({ "updated": [], "removed": [pid], "ts": now_ms(), "summary": crate::processes::current_summary(state) }),
            );
            log_emit(state, proxy, "warn", "process", &format!("已结束进程 {name} (PID {pid})"));
            Ok(json!({ "ok": true, "pid": pid }))
        }
        "game.enter" => {
            let game = if let Some(exe) = arg_str("exe") {
                let name = arg_str("name").unwrap_or_else(|| exe.clone());
                let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                Some(crate::game::GameInfo {
                    short: name.clone(),
                    name,
                    exe,
                    pid,
                    genre: "手动".into(),
                    publisher: String::new(),
                    started_at: now_secs(),
                })
            } else {
                None
            };
            crate::game::enter_game_mode(state, proxy, game, true)
        }
        "game.exit" => crate::game::exit_game_mode(state, proxy, "manual"),
        "game.history" => Ok(json!({ "sessions": state.db.list_game_sessions(30) })),
        "game.addCustom" => {
            let exe_raw = arg_str("exe").ok_or_else(|| "请填写游戏进程名或 exe 路径".to_string())?;
            let name = arg_str("name").unwrap_or_default().trim().to_string();
            if name.is_empty() || name.chars().count() > 40 {
                return Err("游戏名称长度需为 1-40 个字符".into());
            }
            let exe = std::path::Path::new(&exe_raw)
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !exe.ends_with(".exe") || exe.len() < 5 {
                return Err("进程名需以 .exe 结尾，例如 mygame.exe".into());
            }
            let mut rules = crate::rules::load_games_for_edit()?;
            if let Some(existing) = rules.games.iter_mut().find(|g| g.exe.eq_ignore_ascii_case(&exe)) {
                if existing.custom {
                    existing.name = name.clone();
                    existing.short = name.clone();
                } else {
                    return Err(format!("{} 已在规则库中（{}）", exe, existing.name));
                }
            } else {
                rules.games.push(crate::rules::GameRule { exe, name: name.clone(), short: name.clone(), genre: "自定义".into(), publisher: "用户添加".into(), custom: true });
            }
            crate::rules::write_games_rules(&rules)?;
            state.reload_rules();
            log_emit(state, proxy, "info", "game", &format!("已添加自定义游戏规则：{name}"));
            Ok(rules_payload(state))
        }
        "game.removeCustom" => {
            let exe = arg_str("exe").ok_or_else(|| "缺少进程名".to_string())?;
            let mut rules = crate::rules::load_games_for_edit()?;
            let before = rules.games.len();
            rules.games.retain(|g| !(g.custom && g.exe.eq_ignore_ascii_case(&exe)));
            if rules.games.len() == before {
                return Err("未找到该自定义游戏".into());
            }
            crate::rules::write_games_rules(&rules)?;
            state.reload_rules();
            Ok(rules_payload(state))
        }
        "rules.get" => Ok(rules_payload(state)),
        "rules.reload" => {
            state.reload_rules();
            let delta = crate::processes::reconcile(state);
            crate::game::evaluate_foreground(state, proxy);
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            log_emit(state, proxy, "info", "rules", "已重新加载规则并重新评估场景");
            Ok(json!({ "library": rules_payload(state), "delta": delta }))
        }
        "rules.checkUpdate" | "rules.sync" => check_rules_update(state, proxy, true, arg_str("file").as_deref()),
        "startup.list" => {
            let items = crate::startup::list_all(state);
            let startup_enabled = items
                .iter()
                .filter(|i| i.enabled && matches!(i.kind.as_str(), "run" | "startupFolder" | "uwp") && !crate::startup::is_self_item(i))
                .count();
            let auto_services = items.iter().filter(|i| i.kind == "service" && i.enabled && i.location.contains("自动")).count();
            let drivers = items.iter().filter(|i| i.kind == "driver").count();
            let others = items.iter().filter(|i| matches!(i.kind.as_str(), "winlogon" | "printMonitor" | "explorer")).count();
            Ok(json!({ "items": items, "counts": { "startupEnabled": startup_enabled, "autoServices": auto_services, "drivers": drivers, "others": others, "total": items.len() } }))
        }
        "startup.toggle" => {
            let id = arg_str("id").ok_or_else(|| "缺少项目 ID".to_string())?;
            let enabled = arg_bool("enabled", false);
            let item = crate::startup::toggle(state, &id, enabled)?;
            log_emit(state, proxy, "info", "startup", &format!("{}：{}", if enabled { "启用" } else { "禁用" }, item.name));
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            Ok(serde_json::to_value(item).unwrap_or(Value::Null))
        }
        "cleanup.scan" => {
            let cats = crate::cleanup::scan(state);
            Ok(json!({ "categories": cats }))
        }
        "cleanup.run" => {
            let ids: Vec<String> = args.get("ids").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            let result = crate::cleanup::clean(state, &ids)?;
            log_emit(state, proxy, "success", "cleanup", &format!("清理完成：释放 {:.1} MB，删除 {} 个文件（跳过 {} 个占用文件）", result.freed_bytes as f64 / 1_048_576.0, result.deleted_files, result.skipped_files));
            Ok(serde_json::to_value(result).unwrap_or(Value::Null))
        }
        "debloat.list" => crate::debloat::list_debloat(state, arg_bool("force", false)),
        "debloat.apply" => {
            let actions = args.get("actions").cloned().unwrap_or_else(|| json!([]));
            let result = crate::debloat::apply_actions(state, &actions);
            let ok_count = result.get("results").and_then(|v| v.as_array()).map(|a| a.iter().filter(|r| r.get("ok").and_then(|x| x.as_bool()).unwrap_or(false)).count()).unwrap_or(0);
            log_emit(state, proxy, "info", "debloat", &format!("批量应用完成：成功 {ok_count} 项"));
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            Ok(result)
        }
        "privacy.list" => Ok(json!({ "items": crate::debloat::list_privacy(state) })),
        "privacy.set" => {
            let id = arg_str("id").ok_or_else(|| "缺少隐私项 ID".to_string())?;
            let active = arg_bool("active", false);
            let item = crate::debloat::set_privacy(state, &id, active)?;
            log_emit(state, proxy, "info", "privacy", &format!("{}：{}", if active { "启用" } else { "关闭" }, item.name));
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            Ok(serde_json::to_value(item).unwrap_or(Value::Null))
        }
        "gpu.info" => Ok(crate::gpu::info(state)),
        "gpu.setHags" => {
            let enabled = arg_bool("enabled", false);
            let info = crate::gpu::set_hags(state, enabled)?;
            log_emit(state, proxy, "info", "gpu", &format!("{} HAGS（重启后生效）", if enabled { "开启" } else { "关闭" }));
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        }
        "gpu.openPanel" => {
            let vendor = arg_str("vendor").unwrap_or_default();
            crate::gpu::open_panel(&vendor)
        }
        "gpu.setPreference" => {
            let exe = arg_str("exe").ok_or_else(|| "缺少程序路径".to_string())?;
            let mode = arg_str("mode").unwrap_or_else(|| "system".into());
            crate::gpu::set_preference(state, &exe, &mode)?;
            Ok(crate::gpu::info(state))
        }
        "gpu.setFso" => {
            let exe = arg_str("exe").ok_or_else(|| "缺少程序路径".to_string())?;
            let disabled = arg_bool("disabled", true);
            crate::gpu::set_fso(state, &exe, disabled)?;
            Ok(crate::gpu::info(state))
        }
        "memory.info" => Ok(crate::memory::info(state)),
        "memory.boost" => {
            let opts = crate::memory::BoostOptions {
                trim_working_sets: arg_bool("trimWorkingSets", true),
                empty_working_sets: arg_bool("emptyWorkingSets", false),
                empty_file_cache: arg_bool("emptyFileCache", false),
                flush_modified: arg_bool("flushModified", false),
                purge_low_priority: arg_bool("purgeLowPriority", false),
                purge_standby: arg_bool("purgeStandby", false),
            };
            let result = crate::memory::boost(state, &opts)?;
            let now = now_ms();
            state.last_memory_clean.store(now, Ordering::Relaxed);
            let mut s = state.settings_snapshot();
            s.last_memory_clean = now / 1000;
            state.save_settings(&s);
            let ok_count = result.get("methods").and_then(|v| v.as_array()).map(|a| a.iter().filter(|m| m.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)).count()).unwrap_or(0);
            log_emit(state, proxy, "success", "memory", &format!("内存加速完成：释放约 {:.0} MB，完成 {} 项清理（回收 {} 个后台进程工作集{}）", result.get("freedMb").and_then(|v| v.as_f64()).unwrap_or(0.0), ok_count, result.get("trimmed").and_then(|v| v.as_u64()).unwrap_or(0), if result.get("standbyPurged").and_then(|v| v.as_bool()).unwrap_or(false) { "，已清空待机列表" } else { "" }));
            Ok(result)
        }
        "network.info" => Ok(crate::network::info(state)),
        "network.setDns" => {
            let preset = arg_str("preset").unwrap_or_else(|| "dhcp".into());
            let custom: Option<Vec<String>> = args.get("custom").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
            let custom6: Option<Vec<String>> = args.get("custom6").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
            let info = crate::network::set_dns(state, &preset, custom, custom6)?;
            log_emit(state, proxy, "info", "network", &format!("DNS 设置已应用：{preset}"));
            Ok(info)
        }
        "network.testDns" => {
            let result = crate::network::test_dns();
            Ok(result)
        }
        "startup.applyRecommended" => apply_recommended_startup(state, proxy),
        "update.check" => crate::update::check(state, arg_str("url")),
        // 更新安装不接受渲染层传入的地址/哈希，全部由后端重新校验清单
        "update.install" => crate::update::install(state),
        "client.log" => {
            let msg = arg_str("message").unwrap_or_default();
            let trimmed: String = msg.chars().take(500).collect();
            if !trimmed.is_empty() {
                log_emit(state, proxy, "error", "ui", &format!("界面渲染异常：{trimmed}"));
            }
            Ok(json!({ "ok": true }))
        }
        "network.setTweak" => {
            let id = arg_str("id").ok_or_else(|| "缺少调优项 ID".to_string())?;
            let enabled = arg_bool("enabled", false);
            let info = crate::network::set_tweak(state, &id, enabled)?;
            log_emit(state, proxy, "info", "network", &format!("{}：{}", if enabled { "启用" } else { "关闭" }, id));
            Ok(info)
        }
        "winupdate.info" => Ok(crate::winupdate::info(state)),
        "winupdate.pause" => {
            let info = crate::winupdate::pause(state)?;
            log_emit(state, proxy, "success", "winupdate", "已暂停 Windows 更新至 9999-12-31，并启用启动时与每小时自动续期");
            emit(proxy, "winupdate", &info);
            Ok(info)
        }
        "winupdate.resume" => {
            let info = crate::winupdate::resume(state)?;
            log_emit(state, proxy, "info", "winupdate", "已恢复 Windows 更新（清除暂停日期、最大暂停天数与兼容策略）");
            emit(proxy, "winupdate", &info);
            Ok(info)
        }
        "settings.get" => Ok(serde_json::to_value(state.settings_snapshot()).unwrap_or(Value::Null)),
        "settings.update" => {
            let before = state.settings_snapshot();
            let mut base = serde_json::to_value(&before).map_err(|e| e.to_string())?;
            merge_json(&mut base, args);
            let mut next: Settings = serde_json::from_value(base).map_err(|e| format!("设置数据无效: {e}"))?;
            // Windows 更新暂停只能通过「更新管理」页专用命令修改，避免普通设置更新绕过注册表写入
            next.windows_update_paused = before.windows_update_paused;
            next.clamp();
            // 首次开启自动内存清理/自动维护时从当前时刻开始计时，避免因历史时间戳为 0 而立即触发
            if !before.auto_memory_clean && next.auto_memory_clean {
                let now = now_ms();
                state.last_memory_clean.store(now, Ordering::Relaxed);
                next.last_memory_clean = now / 1000;
            }
            if !before.auto_maintenance && next.auto_maintenance {
                let now = now_ms();
                state.last_maintenance.store(now, Ordering::Relaxed);
                next.last_maintenance = now / 1000;
            }
            state.save_settings(&next);
            if before.auto_start != next.auto_start {
                if let Err(e) = apply_autostart(next.auto_start) {
                    log_emit(state, proxy, "warn", "settings", &format!("设置开机自启失败: {e}"));
                }
            }
            if before.overlay != next.overlay || before.modules.monitor != next.modules.monitor {
                if next.modules.monitor {
                    state.overlay.apply(&next.overlay);
                } else {
                    // 关闭性能监控模块时隐藏并停止悬浮窗
                    let mut hidden = next.overlay.clone();
                    hidden.enabled = false;
                    state.overlay.apply(&hidden);
                }
            }
            if before.background_ecoqos != next.background_ecoqos {
                if is_admin() {
                    let (count, delta) = crate::processes::apply_background_eco(state, next.background_ecoqos);
                    emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
                    log_emit(state, proxy, "info", "process", &format!("{}后台能效（EcoQoS）：影响 {count} 个进程", if next.background_ecoqos { "开启" } else { "关闭" }));
                } else if next.background_ecoqos {
                    log_emit(state, proxy, "warn", "process", "后台能效需要管理员权限");
                }
            }
            if before.auto_game_mode != next.auto_game_mode && next.auto_game_mode {
                crate::game::evaluate_foreground(state, proxy);
            }
            if before.modules.game && !next.modules.game {
                crate::game::exit_game_mode(state, proxy, "manual").ok();
            }
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            if before.game.high_perf_power && !next.game.high_perf_power {
                crate::game::restore_power_plan_after_strategy_disabled(state, proxy);
            }
            if before.game.memory_trim && !next.game.memory_trim {
                let managed = state.scene.lock().map(|s| s.memory_managed.clone()).unwrap_or_default();
                if !managed.is_empty() {
                    let restored = crate::processes::restore_memory_priorities(&managed);
                    if let Ok(mut s) = state.scene.lock() {
                        s.memory_managed.clear();
                        s.last_memory_trim_at = 0;
                    }
                    if restored > 0 {
                        log_emit(state, proxy, "info", "process", &format!("已关闭后台内存管控，恢复 {restored} 个后台进程的内存优先级"));
                    }
                    emit(proxy, "scene", &crate::game::scene_snapshot(state));
                }
            }
            Ok(json!({ "settings": next }))
        }
        "overlay.set" => {
            let mut next = state.settings_snapshot();
            if let Some(v) = args.get("enabled").and_then(|v| v.as_bool()) {
                next.overlay.enabled = v;
            }
            if let Some(v) = args.get("position").and_then(|v| v.as_str()) {
                next.overlay.position = v.to_string();
            }
            if let Some(arr) = args.get("metrics").and_then(|v| v.as_array()) {
                next.overlay.metrics = arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
            }
            if let Some(v) = args.get("opacity").and_then(|v| v.as_f64()) {
                next.overlay.opacity = v as f32;
            }
            next.clamp();
            state.save_settings(&next);
            state.overlay.apply(&next.overlay);
            Ok(json!({ "overlay": next.overlay }))
        }
        "settings.applyRecommended" => {
            let before = state.settings_snapshot();
            let mut next = recommended_settings(state);
            let now = now_ms();
            if !before.auto_maintenance && next.auto_maintenance {
                state.last_maintenance.store(now, Ordering::Relaxed);
                next.last_maintenance = now / 1000;
            }
            if !before.auto_memory_clean && next.auto_memory_clean {
                state.last_memory_clean.store(now, Ordering::Relaxed);
                next.last_memory_clean = now / 1000;
            }
            state.save_settings(&next);
            if let Err(e) = apply_autostart(next.auto_start) {
                log_emit(state, proxy, "warn", "settings", &format!("设置开机自启失败: {e}"));
            }
            state.overlay.apply(&next.overlay);
            if is_admin() {
                let (_count, delta) = crate::processes::apply_background_eco(state, true);
                emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
            }
            // 应用推荐隐私保护（可逆）
            let mut applied = Vec::new();
            let mut skipped = Vec::new();
            let items = crate::debloat::list_privacy(state);
            for item in items.iter().filter(|i| i.recommended && i.supported) {
                if item.active {
                    applied.push(item.id.clone());
                    continue;
                }
                match crate::debloat::set_privacy(state, &item.id, true) {
                    Ok(_) => applied.push(item.id.clone()),
                    Err(e) => skipped.push(format!("{}：{}", item.name, e)),
                }
            }
            if next.background_ecoqos && !is_admin() {
                skipped.push("后台能效（EcoQoS）：需要管理员权限".into());
            }
            next = state.settings_snapshot();
            log_emit(state, proxy, "success", "settings", &format!("已应用推荐配置：{} 项隐私保护生效，{} 项待处理", applied.len(), skipped.len()));
            state.invalidate_health();
            emit(proxy, "health", &compute_health(state));
            Ok(json!({ "settings": next, "privacyApplied": applied, "skipped": skipped }))
        }
        "system.open" => {
            let target = arg_str("target").unwrap_or_default();
            match target.as_str() {
                "rules" => open_target(&crate::rules::rules_dir().to_string_lossy())?,
                "data" => open_target(&crate::util::app_data_dir().to_string_lossy())?,
                "settings" => open_target("ms-settings:")?,
                t if t.starts_with("ms-settings:") => open_target(t)?,
                _ => return Err("不支持打开该目标".into()),
            }
            Ok(json!({ "ok": true }))
        }
        "changes.list" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            Ok(json!({ "changes": state.db.list_changes(limit), "unrestored": state.db.count_unrestored() }))
        }
        "changes.restore" => {
            let id = args.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let change = state.db.get_change(id).ok_or_else(|| "未找到该备份记录".to_string())?;
            if change.restored {
                return Err("该更改已经还原".into());
            }
            restore_change_inner(state, &change)?;
            state.db.mark_restored(id)?;
            log_emit(state, proxy, "success", "changes", &format!("已还原：{}", change.label));
            state.invalidate_health();
            let health = compute_health(state);
            emit(proxy, "health", &health);
            Ok(json!({ "changes": state.db.list_changes(200), "unrestored": state.db.count_unrestored(), "health": health }))
        }
        "changes.restoreAll" => {
            // 不分页，一次取出全部未还原记录，避免记录超过 500 条时漏还原
            let list = state.db.list_unrestored();
            let mut restored = 0;
            let mut errors = Vec::new();
            for change in list {
                match restore_change_inner(state, &change) {
                    Ok(_) => {
                        let _ = state.db.mark_restored(change.id);
                        restored += 1;
                    }
                    Err(e) => errors.push(format!("{}：{}", change.label, e)),
                }
            }
            log_emit(state, proxy, "success", "changes", &format!("批量还原完成：成功 {restored} 项，失败 {} 项", errors.len()));
            state.invalidate_health();
            let health = compute_health(state);
            emit(proxy, "health", &health);
            Ok(json!({ "restored": restored, "errors": errors, "changes": state.db.list_changes(200), "unrestored": state.db.count_unrestored(), "health": health }))
        }
        "app.quit" => {
            let p = proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(160));
                p(AppEvent::Quit);
            });
            Ok(json!({ "ok": true }))
        }
        other => Err(format!("未知命令: {other}")),
    }
}

pub fn on_startup(state: &Arc<AppState>, proxy: &Emit) {
    let settings = state.settings_snapshot();
    // 启动成功后清理旧版本残留：更新备份 .bak、旧版数据库文件与过期备份记录
    if let Ok(exe) = std::env::current_exe() {
        let mut bak = exe.into_os_string();
        bak.push(".bak");
        let _ = std::fs::remove_file(std::path::PathBuf::from(bak));
    }
    let data_dir = crate::util::app_data_dir();
    if data_dir.join("minima.db").exists() {
        for name in ["nexus.db", "nexus.db-wal", "nexus.db-shm"] {
            let _ = std::fs::remove_file(data_dir.join(name));
        }
    }
    state.db.prune_changes(7 * 24 * 3600);
    // 上次自动更新若替换失败或回滚，启动时把原因写入日志并清理标记
    let marker = data_dir.join("updates").join("update_failed.txt");
    if let Ok(text) = std::fs::read_to_string(&marker) {
        let msg = text.trim().to_string();
        if !msg.is_empty() {
            log_emit(state, proxy, "warn", "update", &format!("上次自动更新未成功：{msg}"));
        }
        let _ = std::fs::remove_file(&marker);
    }
    // 已开启开机自启时，启动时同步当前程序路径，确保升级或移动后路径仍正确
    if settings.auto_start {
        if let Err(e) = apply_autostart(true) {
            log_emit(state, proxy, "warn", "settings", &format!("设置开机自启失败: {e}"));
        }
    }
    if settings.modules.monitor {
        state.overlay.apply(&settings.overlay);
    } else {
        let mut hidden = settings.overlay.clone();
        hidden.enabled = false;
        state.overlay.apply(&hidden);
    }
    let delta = crate::processes::reconcile(state);
    emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
    if settings.background_ecoqos && is_admin() {
        let (_count, delta) = crate::processes::apply_background_eco(state, true);
        emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
    }
    // Windows 更新暂停自动续期：启动时立即检查一次，防止系统重置或缩短暂停日期
    if settings.windows_update_paused {
        state.last_win_update_check.store(now_ms(), Ordering::Relaxed);
        match crate::winupdate::auto_renew(state) {
            Ok(true) => {
                let info = crate::winupdate::info(state);
                log_emit(state, proxy, "success", "winupdate", "Windows 更新暂停已自动续期至 9999-12-31");
                emit(proxy, "winupdate", &info);
            }
            Ok(false) => {}
            Err(e) => log_emit(state, proxy, "warn", "winupdate", &format!("Windows 更新暂停自动续期失败：{e}")),
        }
    }
    crate::game::evaluate_foreground(state, proxy);
    log_emit(state, proxy, "info", "app", &format!("Minima 控制台 v{} 已启动{}", state.caps.app_version, if is_admin() { "（管理员）" } else { "（标准权限）" }));
}

/// 每秒调度：所有检查均为时间戳/原子变量判断，只有到期时才执行扫描或清理。
pub fn on_tick(state: &Arc<AppState>, proxy: &Emit) {
    if state.is_shutting_down() {
        return;
    }
    let now = now_ms();
    let settings = state.settings_snapshot();
    // 0) 云端规则自动检查：启动后立即检查一次；规则未下载完整时每 5 分钟重试，完整后每 6 小时检查一次
    let last_rules_check = state.last_rules_check.load(Ordering::Relaxed);
    let rules_due = if last_rules_check == 0 || now.saturating_sub(last_rules_check) >= 6 * 3600 * 1000 {
        true
    } else if now.saturating_sub(last_rules_check) >= 5 * 60 * 1000 {
        !crate::rules::all_rules_downloaded()
    } else {
        false
    };
    if rules_due && !state.rules_check_running.swap(true, Ordering::SeqCst) {
        state.last_rules_check.store(now, Ordering::Relaxed);
        let st = state.clone();
        let em = proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("minima-rules-update".into())
            .spawn(move || {
                let _ = check_rules_update(&st, &em, false, None);
                st.rules_check_running.store(false, Ordering::SeqCst);
            });
        if spawned.is_err() {
            state.rules_check_running.store(false, Ordering::SeqCst);
        }
    }
    // 1) 规则文件变更（轻量读取，仅文件指纹变化时重载并重评估）
    if state.update_rules_if_changed() {
        let delta = crate::processes::reconcile(state);
        emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
        crate::game::evaluate_foreground(state, proxy);
        emit(proxy, "library", &rules_payload(state));
        state.invalidate_health();
        emit(proxy, "health", &compute_health(state));
        log_emit(state, proxy, "info", "rules", "检测到规则文件更新，已重新加载并评估场景");
    }
    // 2) 进程增量对账：性能页可见时 2 秒，其余时间（含窗口隐藏到托盘/最小化）12 秒；不做每秒全量扫描
    let watched = state.process_cache.lock().map(|c| c.watched).unwrap_or(false) && crate::tray::is_main_visible();
    let interval = if watched { 2000 } else { 12_000 };
    let last = state.last_reconcile.load(Ordering::Relaxed);
    if now.saturating_sub(last) >= interval {
        state.last_reconcile.store(now, Ordering::Relaxed);
        let delta = crate::processes::reconcile(state);
        emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
        // 后台能效持续生效：对账后为新出现的后台进程补开 EcoQoS（游戏模式期间由游戏策略接管）
        if settings.background_ecoqos && is_admin() {
            let game_active = state.scene.lock().map(|s| s.game_mode).unwrap_or(false);
            if !game_active {
                let (count, eco_delta) = crate::processes::apply_background_eco(state, true);
                if count > 0 {
                    emit(proxy, "processes", &serde_json::to_value(eco_delta).unwrap_or(Value::Null));
                }
            }
        }
    }
    // 3) 游戏场景自动退出判定
    crate::game::tick(state, proxy);
    // 4) 电源状态变化检测（5 秒一次，仅比较 AC 状态）
    if now.saturating_sub(state.last_power_check_ms()) >= 5000 {
        state.set_last_power_check(now);
        unsafe {
            let mut s: windows_sys::Win32::System::Power::SYSTEM_POWER_STATUS = std::mem::zeroed();
            windows_sys::Win32::System::Power::GetSystemPowerStatus(&mut s);
            let ac = s.ACLineStatus != 0;
            let prev = state.power_ac.swap(ac, Ordering::Relaxed);
            if prev != ac {
                crate::game::handle_power_change(state, proxy, ac);
            }
        }
    }
    // 5) 自动维护（默认推荐开启；游戏模式下暂停）
    if settings.auto_maintenance && settings.modules.cleanup && !settings.cleanup_categories.is_empty() {
        let game_active = state.scene.lock().map(|s| s.game_mode).unwrap_or(false);
        let last_m = state.last_maintenance.load(Ordering::Relaxed);
        if !game_active && now.saturating_sub(last_m) >= settings.maintenance_interval_min * 60_000
            && !state.maintenance_running.swap(true, Ordering::SeqCst)
        {
            state.last_maintenance.store(now, Ordering::Relaxed);
            let mut s = settings.clone();
            s.last_maintenance = now / 1000;
            state.save_settings(&s);
            // 投递到独立低优先级线程执行，避免长时间清理阻塞 Worker 线程导致界面无响应
            let st = state.clone();
            let em = proxy.clone();
            let cats = settings.cleanup_categories.clone();
            let spawned = std::thread::Builder::new()
                .name("minima-maintenance".into())
                .spawn(move || {
                    match crate::cleanup::clean(&st, &cats) {
                        Ok(result) => {
                            log_emit(&st, &em, "success", "maintenance", &format!("自动维护完成：释放 {:.1} MB，删除 {} 个文件", result.freed_bytes as f64 / 1_048_576.0, result.deleted_files));
                            emit(&em, "maintenance", &json!({ "ts": now, "freedBytes": result.freed_bytes, "deletedFiles": result.deleted_files }));
                        }
                        Err(e) => log_emit(&st, &em, "warn", "maintenance", &format!("自动维护跳过：{e}")),
                    }
                    st.maintenance_running.store(false, Ordering::SeqCst);
                });
            if spawned.is_err() {
                state.maintenance_running.store(false, Ordering::SeqCst);
            }
        }
    }
    // 6) 自动内存清理（Mem Reduct 自动模式；默认推荐开启，游戏模式下暂停）
    if settings.auto_memory_clean && settings.modules.memory && !settings.memory_clean_methods.is_empty() {
        let game_active = state.scene.lock().map(|s| s.game_mode).unwrap_or(false);
        if !game_active {
            let last_m = state.last_memory_clean.load(Ordering::Relaxed);
            let percent = state.metrics.lock().map(|m| m.mem_percent).unwrap_or(0.0);
            if let Some(trigger) = crate::memory::auto_clean_trigger(&settings, now, last_m, percent) {
                if !state.memory_clean_running.swap(true, Ordering::SeqCst) {
                    state.last_memory_clean.store(now, Ordering::Relaxed);
                    let mut s = settings.clone();
                    s.last_memory_clean = now / 1000;
                    state.save_settings(&s);
                    let st = state.clone();
                    let em = proxy.clone();
                    let opts = crate::memory::BoostOptions::from_keys(&settings.memory_clean_methods);
                    let spawned = std::thread::Builder::new()
                        .name("minima-memory-clean".into())
                        .spawn(move || {
                            match crate::memory::boost(&st, &opts) {
                                Ok(result) => {
                                    let freed = result.get("freedMb").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                    let ok_count = result.get("methods").and_then(|v| v.as_array()).map(|a| a.iter().filter(|m| m.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)).count()).unwrap_or(0);
                                    log_emit(&st, &em, "success", "memory", &format!("自动内存清理完成（{trigger}）：释放约 {freed:.0} MB，完成 {ok_count} 项清理"));
                                    emit(&em, "memory.autoClean", &json!({ "ts": now, "freedMb": freed, "trigger": trigger, "result": result }));
                                }
                                Err(e) => log_emit(&st, &em, "warn", "memory", &format!("自动内存清理跳过（{trigger}）：{e}")),
                            }
                            st.memory_clean_running.store(false, Ordering::SeqCst);
                        });
                    if spawned.is_err() {
                        state.memory_clean_running.store(false, Ordering::SeqCst);
                    }
                }
            }
        }
    }
    // 7) Windows 更新暂停自动续期：每小时检查一次，系统若重置/缩短暂停日期则写回 9999-12-31
    if settings.windows_update_paused
        && now.saturating_sub(state.last_win_update_check.load(Ordering::Relaxed)) >= 3600 * 1000
    {
        state.last_win_update_check.store(now, Ordering::Relaxed);
        match crate::winupdate::auto_renew(state) {
            Ok(true) => {
                let info = crate::winupdate::info(state);
                log_emit(state, proxy, "success", "winupdate", "Windows 更新暂停已自动续期至 9999-12-31");
                emit(proxy, "winupdate", &info);
            }
            Ok(false) => {}
            Err(e) => log_emit(state, proxy, "warn", "winupdate", &format!("Windows 更新暂停自动续期失败：{e}")),
        }
    }
}

pub fn on_action(state: &Arc<AppState>, proxy: &Emit, action: &str) {
    match action {
        "tick" => on_tick(state, proxy),
        "foreground.changed" => {
            let delta = crate::processes::reconcile(state);
            emit(proxy, "processes", &serde_json::to_value(delta).unwrap_or(Value::Null));
            crate::game::evaluate_foreground(state, proxy);
            emit(proxy, "scene", &crate::game::scene_snapshot(state));
        }
        "game.sample" => crate::game::sample_session(state),
        "power.changed" => {
            let ac = state.power_ac.load(Ordering::Relaxed);
            crate::game::handle_power_change(state, proxy, ac);
        }
        "quit" => {
            state.shutting_down.store(true, Ordering::SeqCst);
            proxy(AppEvent::Quit);
        }
        _ => {}
    }
}
