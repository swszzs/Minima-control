//! 规则库加载、云端同步与本地缓存。
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Deserializer, Serialize};

use crate::util::{app_data_dir, app_dir, atomic_write, http_get_https};

/// 云端规则文件名：本地规则目录与云端保持一致，首次安装不内置任何规则文件
pub const GAME_FILE: &str = "game.json";
pub const APPS_FILE: &str = "apps.json";
pub const SERVICES_FILE: &str = "services.json";
const LEGACY_GAME_FILE: &str = "games.json";
pub const RULE_FILES: [&str; 3] = [GAME_FILE, APPS_FILE, SERVICES_FILE];

const REMOTE_SCHEMA: u32 = 1;
const MAX_REMOTE_RULES_BYTES: usize = 2 * 1024 * 1024;
const MAX_REMOTE_GAMES: usize = 5000;

const EMPTY_GAMES_NOTE: &str = "尚未下载云端规则，请在「设置还原 → 规则库与本地数据」下载或等待自动同步";
const EMPTY_APPS_NOTE: &str = "尚未下载云端应用目录规则";
const EMPTY_SERVICES_NOTE: &str = "尚未下载云端服务白名单规则";

fn remote_rule_url(file: &str) -> String {
    crate::endpoints::rules_file_url(file)
}

/// 云端规则同步结果（供设置还原中的规则库与本地数据展示）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleFileResult {
    pub file: String,
    pub label: String,
    /// updated | upToDate | error
    pub status: String,
    pub version: u32,
    pub previous_version: u32,
    pub updated: String,
    pub count: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesSyncReport {
    pub changed: bool,
    pub all_ok: bool,
    pub results: Vec<RuleFileResult>,
    pub updated_files: Vec<String>,
    pub failed_files: Vec<String>,
    pub errors: Vec<String>,
}

/// 云端 JSON 可能把可选字符串写成 null，这里把 null 视为缺省值，避免反序列化失败
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn null_as_caution<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_else(default_caution))
}

fn null_as_keep<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_else(default_keep))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRule {
    pub exe: String,
    pub name: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub short: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub genre: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub publisher: String,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamesRules {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, deserialize_with = "null_as_default")]
    pub updated: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub note: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub heuristic_dirs: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub heuristic_deny: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub games: Vec<GameRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCatalogItem {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub category: String,
    #[serde(default = "default_risk", deserialize_with = "null_as_caution")]
    pub risk: String,
    #[serde(default = "default_keep", deserialize_with = "null_as_keep")]
    pub recommend: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub desc: String,
}

fn default_version() -> u32 {
    0
}

impl GamesRules {
    pub fn empty() -> Self {
        GamesRules {
            version: 0,
            updated: String::new(),
            note: EMPTY_GAMES_NOTE.into(),
            heuristic_dirs: Vec::new(),
            heuristic_deny: Vec::new(),
            games: Vec::new(),
        }
    }
}

impl AppsRules {
    pub fn empty() -> Self {
        AppsRules {
            version: 0,
            updated: String::new(),
            note: EMPTY_APPS_NOTE.into(),
            critical: Vec::new(),
            critical_patterns: Vec::new(),
            catalog: Vec::new(),
        }
    }
}

impl ServicesRules {
    pub fn empty() -> Self {
        ServicesRules {
            version: 0,
            updated: String::new(),
            note: EMPTY_SERVICES_NOTE.into(),
            whitelist: Vec::new(),
            known: HashMap::new(),
            driver_whitelist_prefixes: Vec::new(),
        }
    }
}

fn strip_bom(text: &str) -> &str {
    text.trim_start_matches('\u{feff}')
}

fn parse_apps_rules(text: &str) -> Result<AppsRules, String> {
    let text = strip_bom(text).trim();
    if text.is_empty() {
        return Err("云端应用目录规则为空".into());
    }
    let apps: AppsRules = serde_json::from_str(text).map_err(|e| format!("云端应用目录规则解析失败：{e}"))?;
    if apps.version == 0 {
        return Err("云端应用目录规则 version 无效".into());
    }
    if apps.catalog.is_empty() {
        return Err("云端应用目录规则没有有效条目".into());
    }
    Ok(apps)
}

fn parse_services_rules(text: &str) -> Result<ServicesRules, String> {
    let text = strip_bom(text).trim();
    if text.is_empty() {
        return Err("云端服务规则为空".into());
    }
    let services: ServicesRules = serde_json::from_str(text).map_err(|e| format!("云端服务规则解析失败：{e}"))?;
    if services.version == 0 {
        return Err("云端服务规则 version 无效".into());
    }
    if services.whitelist.is_empty() && services.known.is_empty() {
        return Err("云端服务规则没有有效条目".into());
    }
    Ok(services)
}
fn default_risk() -> String {
    "caution".into()
}
fn default_keep() -> String {
    "keep".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppsRules {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, deserialize_with = "null_as_default")]
    pub updated: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub note: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub critical: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub critical_patterns: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub catalog: Vec<AppCatalogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceKnown {
    #[serde(default, deserialize_with = "null_as_default")]
    pub desc: String,
    #[serde(default = "default_caution", deserialize_with = "null_as_caution")]
    pub risk: String,
}

fn default_caution() -> String {
    "caution".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicesRules {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, deserialize_with = "null_as_default")]
    pub updated: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub note: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub whitelist: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub known: HashMap<String, ServiceKnown>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub driver_whitelist_prefixes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Rules {
    pub games: GamesRules,
    pub apps: AppsRules,
    pub services: ServicesRules,
    pub fingerprint: String,
    /// 小写 exe -> games.games 下标，避免每次进程对账线性扫描整个规则库
    game_index: HashMap<String, usize>,
    /// 小写 id -> apps.catalog 下标
    catalog_index: HashMap<String, usize>,
}

impl Rules {
    fn build(games: GamesRules, apps: AppsRules, services: ServicesRules, fingerprint: String) -> Rules {
        let mut game_index = HashMap::with_capacity(games.games.len());
        for (i, g) in games.games.iter().enumerate() {
            game_index.entry(g.exe.to_lowercase()).or_insert(i);
        }
        let mut catalog_index = HashMap::with_capacity(apps.catalog.len());
        for (i, c) in apps.catalog.iter().enumerate() {
            catalog_index.entry(c.id.to_lowercase()).or_insert(i);
        }
        Rules { games, apps, services, fingerprint, game_index, catalog_index }
    }

    /// 测试与离线场景使用：根据已加载的规则数据重建索引
    #[cfg(test)]
    pub fn from_parts(games: GamesRules, apps: AppsRules, services: ServicesRules, fingerprint: String) -> Rules {
        Self::build(games, apps, services, fingerprint)
    }
}

/// 云端规则清单：格式类似软件更新清单，version 递增触发客户端自动更新
#[derive(Debug, Clone)]
pub struct RemoteGamesFeed {
    pub version: u32,
    pub updated: String,
    #[allow(dead_code)]
    pub release_time: String,
    #[allow(dead_code)]
    pub notes: Vec<String>,
    pub rules: GamesRules,
}

fn clean_text(s: &str, max_chars: usize) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(max_chars).collect()
}

fn valid_rule_exe(exe: &str) -> bool {
    let e = exe.trim();
    !e.is_empty()
        && e.len() <= 128
        && e.to_ascii_lowercase().ends_with(".exe")
        && !e.chars().any(|c| c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

fn parse_remote_games(text: &str) -> Result<RemoteGamesFeed, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("远程规则文件为空".into());
    }
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("远程规则 JSON 解析失败：{e}"))?;
    let schema = v.get("schema").and_then(|x| x.as_u64()).unwrap_or(REMOTE_SCHEMA as u64);
    if schema != REMOTE_SCHEMA as u64 {
        return Err(format!("不支持的规则格式版本：{schema}"));
    }
    let version_raw = v.get("version").and_then(|x| x.as_u64()).ok_or_else(|| "远程规则缺少 version 字段".to_string())?;
    if version_raw == 0 || version_raw > u32::MAX as u64 {
        return Err("远程规则 version 字段无效".into());
    }
    let version = version_raw as u32;
    let updated = clean_text(v.get("updated").and_then(|x| x.as_str()).unwrap_or(""), 40);
    let release_time = clean_text(
        v.get("release_time").or_else(|| v.get("releaseTime")).and_then(|x| x.as_str()).unwrap_or(""),
        64,
    );
    let notes: Vec<String> = match v.get("notes") {
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| clean_text(s, 200))
            .filter(|s| !s.is_empty())
            .take(50)
            .collect(),
        Some(serde_json::Value::String(s)) => s
            .lines()
            .map(|l| clean_text(l.trim().trim_start_matches(['-', '*', '·']), 200))
            .filter(|s| !s.is_empty())
            .take(50)
            .collect(),
        _ => Vec::new(),
    };
    // 兼容新版（rules 包裹）与直接平铺的旧格式
    let rules_src = match v.get("rules") {
        Some(r) if r.is_object() => r,
        _ if v.get("games").is_some() => &v,
        _ => return Err("远程规则缺少 rules 字段".into()),
    };
    let mut heuristic_dirs: Vec<String> = Vec::new();
    if let Some(arr) = rules_src.get("heuristicDirs").and_then(|x| x.as_array()) {
        for item in arr.iter().filter_map(|x| x.as_str()) {
            let dir = clean_text(item, 200);
            if !dir.is_empty() && !heuristic_dirs.iter().any(|x: &String| x.eq_ignore_ascii_case(&dir)) {
                heuristic_dirs.push(dir);
                if heuristic_dirs.len() >= 300 {
                    break;
                }
            }
        }
    }
    let mut heuristic_deny: Vec<String> = Vec::new();
    if let Some(arr) = rules_src.get("heuristicDeny").and_then(|x| x.as_array()) {
        for item in arr.iter().filter_map(|x| x.as_str()) {
            let exe = clean_text(item, 128).to_lowercase();
            if !exe.is_empty() && !heuristic_deny.iter().any(|x| x.eq_ignore_ascii_case(&exe)) {
                heuristic_deny.push(exe);
                if heuristic_deny.len() >= 1000 {
                    break;
                }
            }
        }
    }
    let mut games: Vec<GameRule> = Vec::new();
    if let Some(arr) = rules_src.get("games").and_then(|x| x.as_array()) {
        for item in arr {
            if games.len() >= MAX_REMOTE_GAMES {
                break;
            }
            let Some(obj) = item.as_object() else { continue };
            let exe = obj.get("exe").and_then(|x| x.as_str()).map(|s| clean_text(s, 128).to_lowercase()).unwrap_or_default();
            if !valid_rule_exe(&exe) || games.iter().any(|g| g.exe.eq_ignore_ascii_case(&exe)) {
                continue;
            }
            let name = clean_text(obj.get("name").and_then(|x| x.as_str()).unwrap_or(""), 80);
            let name = if name.is_empty() { exe.clone() } else { name };
            games.push(GameRule {
                exe,
                name,
                short: clean_text(obj.get("short").and_then(|x| x.as_str()).unwrap_or(""), 40),
                genre: clean_text(obj.get("genre").and_then(|x| x.as_str()).unwrap_or(""), 40),
                publisher: clean_text(obj.get("publisher").and_then(|x| x.as_str()).unwrap_or(""), 60),
                custom: false,
            });
        }
    }
    if games.is_empty() {
        return Err("远程规则中没有有效的游戏条目".into());
    }
    let note = {
        let raw = clean_text(rules_src.get("note").and_then(|x| x.as_str()).unwrap_or(""), 200);
        if !raw.is_empty() {
            raw
        } else if !notes.is_empty() {
            clean_text(&notes.join("；"), 200)
        } else {
            "游戏识别规则：由云端自动同步更新".into()
        }
    };
    let rules = GamesRules {
        version,
        updated: updated.clone(),
        note,
        heuristic_dirs,
        heuristic_deny,
        games,
    };
    Ok(RemoteGamesFeed { version, updated, release_time, notes, rules })
}

/// 下载并解析云端游戏规则（失败时由调用方保留本地已有规则）
pub fn fetch_remote_games() -> Result<RemoteGamesFeed, String> {
    let bytes = http_get_https(&remote_rule_url(GAME_FILE), MAX_REMOTE_RULES_BYTES)
        .map_err(|e| format!("获取云端游戏规则失败：{e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    parse_remote_games(&text)
}

fn fetch_remote_apps() -> Result<AppsRules, String> {
    let bytes = http_get_https(&remote_rule_url(APPS_FILE), MAX_REMOTE_RULES_BYTES)
        .map_err(|e| format!("获取云端应用目录规则失败：{e}"))?;
    parse_apps_rules(&String::from_utf8_lossy(&bytes))
}

fn fetch_remote_services() -> Result<ServicesRules, String> {
    let bytes = http_get_https(&remote_rule_url(SERVICES_FILE), MAX_REMOTE_RULES_BYTES)
        .map_err(|e| format!("获取云端服务规则失败：{e}"))?;
    parse_services_rules(&String::from_utf8_lossy(&bytes))
}

/// 合并云端规则与本地自定义规则（保留 custom 条目，云端同名规则优先）
fn merge_remote_games(current: Option<&GamesRules>, feed: &RemoteGamesFeed) -> GamesRules {
    let mut merged = feed.rules.clone();
    merged.version = feed.version;
    merged.updated = feed.updated.clone();
    if let Some(cur) = current {
        for g in &cur.games {
            if g.custom && !merged.games.iter().any(|x| x.exe.eq_ignore_ascii_case(&g.exe)) {
                merged.games.push(g.clone());
            }
        }
    }
    merged
}

pub fn rules_dir_path() -> PathBuf {
    app_data_dir().join("rules")
}

pub fn rules_dir() -> PathBuf {
    let dir = app_dir("rules");
    // 旧版本本地规则文件名为 games.json，迁移为与云端一致的 game.json（保留用户已有与自定义条目）
    let game = dir.join(GAME_FILE);
    let legacy = dir.join(LEGACY_GAME_FILE);
    if !game.exists() && legacy.exists() {
        if std::fs::rename(&legacy, &game).is_err() {
            if let Ok(bytes) = std::fs::read(&legacy) {
                let _ = atomic_write(&game, &bytes);
                let _ = std::fs::remove_file(&legacy);
            }
        }
    }
    // 不再写入任何内置默认规则；规则文件由云端下载或用户自行提供
    dir
}

pub fn game_rules_path() -> PathBuf {
    rules_dir().join(GAME_FILE)
}

pub fn any_rule_downloaded() -> bool {
    let dir = rules_dir();
    RULE_FILES.iter().any(|name| dir.join(name).is_file())
}

pub fn all_rules_downloaded() -> bool {
    let dir = rules_dir();
    RULE_FILES.iter().all(|name| dir.join(name).is_file())
}

/// 读取本地游戏规则用于添加/删除自定义项；规则文件尚未下载时返回空规则
pub fn load_games_for_edit() -> Result<GamesRules, String> {
    let path = game_rules_path();
    if !path.exists() {
        return Ok(GamesRules::empty());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("无法读取游戏规则: {e}"))?;
    serde_json::from_str::<GamesRules>(strip_bom(&text)).map_err(|e| format!("游戏规则解析失败: {e}"))
}

pub fn write_games_rules(rules: &GamesRules) -> Result<(), String> {
    let path = game_rules_path();
    let pretty = serde_json::to_string_pretty(rules).map_err(|e| format!("序列化游戏规则失败：{e}"))?;
    atomic_write(&path, pretty.as_bytes()).map_err(|e| format!("写入规则失败: {e}"))
}

fn normalize_rule_file(input: &str) -> Option<&'static str> {
    let s = input.trim().to_ascii_lowercase();
    match s.as_str() {
        "game" | "game.json" => Some(GAME_FILE),
        "apps" | "apps.json" => Some(APPS_FILE),
        "services" | "services.json" => Some(SERVICES_FILE),
        _ => None,
    }
}

fn error_result(file: &str, label: &str, previous_version: u32, updated: String, count: usize, message: String) -> RuleFileResult {
    RuleFileResult {
        file: file.to_string(),
        label: label.to_string(),
        status: "error".into(),
        version: previous_version,
        previous_version,
        updated,
        count,
        message,
    }
}

fn sync_game(dir: &Path) -> RuleFileResult {
    let label = "游戏识别规则";
    let current = read_rule_opt::<GamesRules>(&dir.join(GAME_FILE)).ok().flatten();
    let prev_ver = current.as_ref().map(|x| x.version).unwrap_or(0);
    let prev_updated = current.as_ref().map(|x| x.updated.clone()).unwrap_or_default();
    let prev_count = current.as_ref().map(|x| x.games.len()).unwrap_or(0);
    let feed = match fetch_remote_games() {
        Ok(f) => f,
        Err(e) => return error_result(GAME_FILE, label, prev_ver, prev_updated, prev_count, e),
    };
    if prev_ver >= feed.version {
        return RuleFileResult {
            file: GAME_FILE.into(),
            label: label.into(),
            status: "upToDate".into(),
            version: prev_ver,
            previous_version: prev_ver,
            updated: prev_updated,
            count: prev_count,
            message: "已是最新".into(),
        };
    }
    let merged = merge_remote_games(current.as_ref(), &feed);
    let pretty = match serde_json::to_string_pretty(&merged) {
        Ok(s) => s,
        Err(e) => return error_result(GAME_FILE, label, prev_ver, prev_updated, prev_count, format!("序列化游戏规则失败：{e}")),
    };
    if let Err(e) = atomic_write(&dir.join(GAME_FILE), pretty.as_bytes()) {
        return error_result(GAME_FILE, label, prev_ver, prev_updated, prev_count, format!("写入游戏规则失败：{e}"));
    }
    RuleFileResult {
        file: GAME_FILE.into(),
        label: label.into(),
        status: "updated".into(),
        version: merged.version,
        previous_version: prev_ver,
        updated: merged.updated.clone(),
        count: merged.games.len(),
        message: "已从云端下载并合并自定义规则".into(),
    }
}

fn sync_apps(dir: &Path) -> RuleFileResult {
    let label = "应用目录规则";
    let current = read_rule_opt::<AppsRules>(&dir.join(APPS_FILE)).ok().flatten();
    let prev_ver = current.as_ref().map(|x| x.version).unwrap_or(0);
    let prev_updated = current.as_ref().map(|x| x.updated.clone()).unwrap_or_default();
    let prev_count = current.as_ref().map(|x| x.catalog.len()).unwrap_or(0);
    let apps = match fetch_remote_apps() {
        Ok(a) => a,
        Err(e) => return error_result(APPS_FILE, label, prev_ver, prev_updated, prev_count, e),
    };
    if prev_ver >= apps.version {
        return RuleFileResult {
            file: APPS_FILE.into(),
            label: label.into(),
            status: "upToDate".into(),
            version: prev_ver,
            previous_version: prev_ver,
            updated: prev_updated,
            count: prev_count,
            message: "已是最新".into(),
        };
    }
    let pretty = match serde_json::to_string_pretty(&apps) {
        Ok(s) => s,
        Err(e) => return error_result(APPS_FILE, label, prev_ver, prev_updated, prev_count, format!("序列化应用目录规则失败：{e}")),
    };
    if let Err(e) = atomic_write(&dir.join(APPS_FILE), pretty.as_bytes()) {
        return error_result(APPS_FILE, label, prev_ver, prev_updated, prev_count, format!("写入应用目录规则失败：{e}"));
    }
    RuleFileResult {
        file: APPS_FILE.into(),
        label: label.into(),
        status: "updated".into(),
        version: apps.version,
        previous_version: prev_ver,
        updated: apps.updated.clone(),
        count: apps.catalog.len(),
        message: "已从云端下载".into(),
    }
}

fn sync_services(dir: &Path) -> RuleFileResult {
    let label = "服务白名单规则";
    let current = read_rule_opt::<ServicesRules>(&dir.join(SERVICES_FILE)).ok().flatten();
    let prev_ver = current.as_ref().map(|x| x.version).unwrap_or(0);
    let prev_updated = current.as_ref().map(|x| x.updated.clone()).unwrap_or_default();
    let prev_count = current.as_ref().map(|x| x.whitelist.len()).unwrap_or(0);
    let services = match fetch_remote_services() {
        Ok(s) => s,
        Err(e) => return error_result(SERVICES_FILE, label, prev_ver, prev_updated, prev_count, e),
    };
    if prev_ver >= services.version {
        return RuleFileResult {
            file: SERVICES_FILE.into(),
            label: label.into(),
            status: "upToDate".into(),
            version: prev_ver,
            previous_version: prev_ver,
            updated: prev_updated,
            count: prev_count,
            message: "已是最新".into(),
        };
    }
    let pretty = match serde_json::to_string_pretty(&services) {
        Ok(s) => s,
        Err(e) => return error_result(SERVICES_FILE, label, prev_ver, prev_updated, prev_count, format!("序列化服务规则失败：{e}")),
    };
    if let Err(e) = atomic_write(&dir.join(SERVICES_FILE), pretty.as_bytes()) {
        return error_result(SERVICES_FILE, label, prev_ver, prev_updated, prev_count, format!("写入服务规则失败：{e}"));
    }
    RuleFileResult {
        file: SERVICES_FILE.into(),
        label: label.into(),
        status: "updated".into(),
        version: services.version,
        previous_version: prev_ver,
        updated: services.updated.clone(),
        count: services.whitelist.len(),
        message: "已从云端下载".into(),
    }
}

/// 同步云端规则：仅下载缺失或版本更高的文件；`only` 为空时同步全部三个文件
pub fn sync_rules(only: Option<&str>) -> Result<RulesSyncReport, String> {
    let dir = rules_dir();
    let targets: Vec<&'static str> = match only {
        Some(s) => vec![normalize_rule_file(s).ok_or_else(|| "未知的规则文件".to_string())?],
        None => RULE_FILES.to_vec(),
    };
    let mut results = Vec::new();
    for file in targets {
        let res = match file {
            GAME_FILE => sync_game(&dir),
            APPS_FILE => sync_apps(&dir),
            SERVICES_FILE => sync_services(&dir),
            _ => unreachable!(),
        };
        results.push(res);
    }
    let changed = results.iter().any(|r| r.status == "updated");
    let updated_files: Vec<String> = results.iter().filter(|r| r.status == "updated").map(|r| r.file.clone()).collect();
    let failed_files: Vec<String> = results.iter().filter(|r| r.status == "error").map(|r| r.file.clone()).collect();
    let errors: Vec<String> = results
        .iter()
        .filter(|r| r.status == "error")
        .map(|r| format!("{}：{}", r.file, r.message))
        .collect();
    let all_ok = failed_files.is_empty();
    Ok(RulesSyncReport { changed, all_ok, results, updated_files, failed_files, errors })
}

/// 只读取文件 stat 指纹（mtime + 大小），用于每秒轮询时避免读取和解析全部规则 JSON
pub fn fingerprint() -> String {
    let dir = rules_dir_path();
    let mut fp = String::with_capacity(256);
    for name in RULE_FILES {
        let path = dir.join(name);
        match std::fs::metadata(&path) {
            Ok(m) => {
                let stamp = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let _ = std::fmt::Write::write_fmt(&mut fp, format_args!("{}:{}:{};", path.display(), m.len(), stamp));
            }
            Err(_) => {
                let _ = std::fmt::Write::write_fmt(&mut fp, format_args!("{}:missing;", path.display()));
            }
        }
    }
    fp
}

/// 读取规则文件；文件不存在返回 None（首次安装未下载规则时使用空规则），存在但解析失败则返回错误
fn read_rule_opt<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} 读取失败: {e}", path.display()))?;
    serde_json::from_str::<T>(strip_bom(&text))
        .map(Some)
        .map_err(|e| format!("{} 解析失败: {e}", path.display()))
}

impl Rules {
    /// 严格加载：缺失文件按空规则处理（初始不内置规则）；已存在文件解析失败返回错误，由调用方保留上一份有效规则
    pub fn load_checked() -> Result<Rules, String> {
        let dir = rules_dir();
        let fp = fingerprint();
        let games = read_rule_opt::<GamesRules>(&dir.join(GAME_FILE))?.unwrap_or_else(GamesRules::empty);
        let apps = read_rule_opt::<AppsRules>(&dir.join(APPS_FILE))?.unwrap_or_else(AppsRules::empty);
        let services = read_rule_opt::<ServicesRules>(&dir.join(SERVICES_FILE))?.unwrap_or_else(ServicesRules::empty);
        Ok(Rules::build(games, apps, services, fp))
    }

    pub fn load() -> Rules {
        Self::load_checked().unwrap_or_else(|_| {
            let fp = fingerprint();
            Rules::build(GamesRules::empty(), AppsRules::empty(), ServicesRules::empty(), fp)
        })
    }

    pub fn find_game(&self, exe: &str) -> Option<&GameRule> {
        if exe.is_empty() {
            return None;
        }
        // 进程名通常已是小写，避免重复分配；含大写时再规范化
        if exe.chars().any(|c| c.is_uppercase()) {
            let lower = exe.to_lowercase();
            self.game_index.get(&lower).and_then(|i| self.games.games.get(*i))
        } else {
            self.game_index.get(exe).and_then(|i| self.games.games.get(*i))
        }
    }

    pub fn find_catalog(&self, name: &str) -> Option<&AppCatalogItem> {
        if name.is_empty() {
            return None;
        }
        if name.chars().any(|c| c.is_uppercase()) {
            let lower = name.to_lowercase();
            self.catalog_index.get(&lower).and_then(|i| self.apps.catalog.get(*i))
        } else {
            self.catalog_index.get(name).and_then(|i| self.apps.catalog.get(*i))
        }
    }

    pub fn is_critical_app(&self, name: &str, family: &str) -> bool {
        let n = name.to_lowercase();
        let f = family.to_lowercase();
        if self.apps.critical.iter().any(|c| c.eq_ignore_ascii_case(name)) {
            return true;
        }
        for pat in &self.apps.critical_patterns {
            let p = pat.to_lowercase();
            let core = p.trim_matches('*');
            if p.starts_with('*') && p.ends_with('*') {
                if n.contains(core) || f.contains(core) {
                    return true;
                }
            } else if p.starts_with('*') {
                if n.ends_with(core) || f.ends_with(core) {
                    return true;
                }
            } else if p.ends_with('*') {
                if n.starts_with(core) || f.starts_with(core) {
                    return true;
                }
            } else if n == core || f == core {
                return true;
            }
        }
        false
    }

    pub fn service_whitelisted(&self, name: &str) -> bool {
        self.services.whitelist.iter().any(|w| w.eq_ignore_ascii_case(name))
    }

    pub fn driver_whitelisted(&self, name: &str) -> bool {
        let n = name.to_lowercase();
        self.services.driver_whitelist_prefixes.iter().any(|p| n.starts_with(&p.to_lowercase()))
    }

    pub fn service_known(&self, name: &str) -> Option<&ServiceKnown> {
        self.services.known.get(&name.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 仅测试编译时引用仓库样例数据，运行时不内置任何规则文件
    const FIXTURE_GAMES: &str = include_str!("../rules/games.json");
    const FIXTURE_APPS: &str = include_str!("../rules/apps.json");
    const FIXTURE_SERVICES: &str = include_str!("../rules/services.json");

    #[test]
    fn fixture_games_rules_are_valid_and_unique() {
        let g: GamesRules = serde_json::from_str(FIXTURE_GAMES).expect("样例游戏规则必须为合法 JSON");
        assert!(g.version >= 5);
        let mut seen = std::collections::HashSet::new();
        for rule in &g.games {
            assert!(!rule.exe.is_empty());
            assert!(seen.insert(rule.exe.to_lowercase()), "重复的游戏 exe: {}", rule.exe);
        }
        assert!(g.heuristic_dirs.iter().any(|d| d == "\\wegameapps\\"));
        assert!(g.heuristic_dirs.iter().any(|d| d == "\\netease\\"));
        assert!(g.games.iter().any(|x| x.exe == "escapefromtarkov.exe"));
    }

    #[test]
    fn parse_remote_apps_and_services_rules() {
        let apps = parse_apps_rules(FIXTURE_APPS).expect("应用目录规则应可解析");
        assert!(apps.version > 0 && !apps.catalog.is_empty());
        let services = parse_services_rules(FIXTURE_SERVICES).expect("服务规则应可解析");
        assert!(services.version > 0 && !services.whitelist.is_empty());
        assert!(parse_apps_rules("{}").is_err());
        assert!(parse_apps_rules(r#"{"version":1,"catalog":[]}"#).is_err());
        assert!(parse_services_rules("{}").is_err());
        assert!(parse_services_rules(r#"{"version":1,"whitelist":[],"known":{}}"#).is_err());
        // 云端可能把 note / 可选字段写成 null，必须按缺省值处理
        let apps_null = parse_apps_rules(r#"{"version":1,"updated":null,"note":null,"critical":null,"criticalPatterns":null,"catalog":[{"id":"x","name":"X","category":null,"risk":null,"recommend":null,"desc":null}]}"#).expect("null 字段应可解析");
        assert_eq!(apps_null.note, "");
        assert_eq!(apps_null.catalog[0].risk, "caution");
        assert_eq!(apps_null.catalog[0].recommend, "keep");
        let services_null = parse_services_rules(r#"{"version":1,"updated":null,"note":null,"whitelist":["windefend"],"known":{"fax":{"desc":null,"risk":null}},"driverWhitelistPrefixes":null}"#).expect("null 字段应可解析");
        assert_eq!(services_null.note, "");
        assert_eq!(services_null.known["fax"].risk, "caution");
        // 云端 apps/services 现在带 schema / release_time / notes 包装字段且没有 note，本地应忽略多余字段正常解析
        let apps_wrapped = parse_apps_rules(r#"{"schema":1,"version":4,"updated":"2026-12-27","release_time":"2026-12-27","notes":["更新"],"critical":["Microsoft.WindowsStore"],"criticalPatterns":["*vclibs*"],"catalog":[{"id":"Microsoft.BingNews","name":"MSN 新闻","category":"资讯","risk":"safe","recommend":"uninstall","desc":"测试"}]}"#).expect("包装格式应用目录规则应可解析");
        assert_eq!(apps_wrapped.version, 4);
        assert_eq!(apps_wrapped.note, "");
        assert_eq!(apps_wrapped.catalog.len(), 1);
        let services_wrapped = parse_services_rules(r#"{"schema":1,"version":5,"updated":"2026-12-27","release_time":"2026-12-27","notes":["更新"],"whitelist":["windefend"],"known":{"fax":{"desc":"传真服务","risk":"safe"}},"driverWhitelistPrefixes":["disk"]}"#).expect("包装格式服务规则应可解析");
        assert_eq!(services_wrapped.version, 5);
        assert_eq!(services_wrapped.note, "");
        assert_eq!(services_wrapped.whitelist.len(), 1);
    }

    #[test]
    fn empty_rules_are_safe_defaults() {
        let g = GamesRules::empty();
        assert_eq!(g.version, 0);
        assert!(g.games.is_empty());
        let a = AppsRules::empty();
        assert_eq!(a.version, 0);
        assert!(a.catalog.is_empty());
        let s = ServicesRules::empty();
        assert_eq!(s.version, 0);
        assert!(s.whitelist.is_empty());
    }

    #[test]
    fn parse_remote_rules_wrapper_and_validation() {
        let text = r#"{
          "schema": 1, "version": 6, "updated": "2026-12-28",
          "release_time": "2026-12-28T10:00:00+08:00",
          "notes": ["新增游戏"],
          "rules": {
            "heuristicDirs": ["\\steamapps\\common\\"],
            "heuristicDeny": ["steam.exe"],
            "games": [
              {"exe": "TEST.EXE", "name": "Test Game", "genre": "FPS", "publisher": "Demo"},
              {"exe": "test.exe", "name": "Dup"},
              {"exe": "bad/path.exe", "name": "Bad"},
              {"exe": "ok2.exe", "name": ""}
            ]
          }
        }"#;
        let feed = parse_remote_games(text).expect("合法远程规则应解析成功");
        assert_eq!(feed.version, 6);
        assert_eq!(feed.rules.games.len(), 2);
        assert_eq!(feed.rules.games[0].exe, "test.exe");
        assert_eq!(feed.rules.games[1].name, "ok2.exe");
        assert!(!feed.rules.games[0].custom);
        assert_eq!(feed.rules.note, "新增游戏");
        assert!(parse_remote_games("").is_err());
        assert!(parse_remote_games("{}").is_err());
        assert!(parse_remote_games(r#"{"version":1,"schema":2,"rules":{"games":[{"exe":"a.exe"}]}}"#).is_err());
        assert!(parse_remote_games(r#"{"version":1,"rules":{"games":[]}}"#).is_err());
    }

    #[test]
    fn merge_remote_keeps_custom_rules() {
        let feed = parse_remote_games(
            r#"{"version":9,"updated":"2026-12-28","notes":["x"],"rules":{"heuristicDirs":["\\games\\"],"games":[{"exe":"new.exe","name":"New"}]}}"#,
        )
        .unwrap();
        let cur = GamesRules {
            version: 5,
            updated: String::new(),
            note: String::new(),
            heuristic_dirs: vec![],
            heuristic_deny: vec![],
            games: vec![
                GameRule { exe: "custom.exe".into(), name: "Custom".into(), short: String::new(), genre: String::new(), publisher: String::new(), custom: true },
                GameRule { exe: "old.exe".into(), name: "Old".into(), short: String::new(), genre: String::new(), publisher: String::new(), custom: false },
            ],
        };
        let merged = merge_remote_games(Some(&cur), &feed);
        assert_eq!(merged.version, 9);
        assert!(merged.games.iter().any(|g| g.exe == "new.exe"));
        assert!(merged.games.iter().any(|g| g.exe == "custom.exe" && g.custom));
        assert!(!merged.games.iter().any(|g| g.exe == "old.exe"));
    }

    #[test]
    fn normalize_rule_file_accepts_builtin_names_only() {
        assert_eq!(normalize_rule_file("game.json"), Some(GAME_FILE));
        assert_eq!(normalize_rule_file("apps"), Some(APPS_FILE));
        assert_eq!(normalize_rule_file("SERVICES.JSON"), Some(SERVICES_FILE));
        assert_eq!(normalize_rule_file("../game.json"), None);
        assert_eq!(normalize_rule_file("other.json"), None);
    }

    #[test]
    fn rule_indexes_are_case_insensitive() {
        let games: GamesRules = serde_json::from_str(FIXTURE_GAMES).unwrap();
        let apps: AppsRules = serde_json::from_str(FIXTURE_APPS).unwrap();
        let services: ServicesRules = serde_json::from_str(FIXTURE_SERVICES).unwrap();
        let first_id = apps.catalog[0].id.clone();
        let game_exe = games.games[0].exe.clone();
        let rules = Rules::from_parts(games, apps, services, String::new());
        let found = rules.find_game(&game_exe.to_uppercase()).expect("应能按大写 exe 命中规则");
        assert_eq!(found.exe, game_exe);
        assert!(rules.find_game("definitely-not-in-rules.exe").is_none());
        assert_eq!(rules.find_catalog(&first_id.to_uppercase()).map(|c| c.id.as_str()), Some(first_id.as_str()));
        assert!(rules.find_catalog("not-a-real-app-id").is_none());
    }
}
