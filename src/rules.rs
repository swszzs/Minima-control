use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::util::{app_data_dir, app_dir};

const DEFAULT_GAMES: &str = include_str!("../rules/games.json");
const DEFAULT_APPS: &str = include_str!("../rules/apps.json");
const DEFAULT_SERVICES: &str = include_str!("../rules/services.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRule {
    pub exe: String,
    pub name: String,
    #[serde(default)]
    pub short: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamesRules {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub heuristic_dirs: Vec<String>,
    #[serde(default)]
    pub heuristic_deny: Vec<String>,
    #[serde(default)]
    pub games: Vec<GameRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCatalogItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_risk")]
    pub risk: String,
    #[serde(default = "default_keep")]
    pub recommend: String,
    #[serde(default)]
    pub desc: String,
}

fn default_version() -> u32 {
    1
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
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub critical: Vec<String>,
    #[serde(default)]
    pub critical_patterns: Vec<String>,
    #[serde(default)]
    pub catalog: Vec<AppCatalogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceKnown {
    #[serde(default)]
    pub desc: String,
    #[serde(default = "default_caution")]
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
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub whitelist: Vec<String>,
    #[serde(default)]
    pub known: HashMap<String, ServiceKnown>,
    #[serde(default)]
    pub driver_whitelist_prefixes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Rules {
    pub games: GamesRules,
    pub apps: AppsRules,
    pub services: ServicesRules,
    pub fingerprint: String,
}

pub fn rules_dir_path() -> PathBuf {
    app_data_dir().join("rules")
}

pub fn rules_dir() -> PathBuf {
    let dir = app_dir("rules");
    // 仅当文件不存在时写入默认规则，避免覆盖用户自定义内容
    for (name, content) in [
        ("games.json", DEFAULT_GAMES),
        ("apps.json", DEFAULT_APPS),
        ("services.json", DEFAULT_SERVICES),
    ] {
        let p = dir.join(name);
        if !p.exists() {
            let _ = crate::util::atomic_write(&p, content.as_bytes());
        }
    }
    dir
}

/// 只读取文件 stat 指纹（mtime + 大小），用于每秒轮询时避免读取和解析全部规则 JSON
pub fn fingerprint() -> String {
    let dir = rules_dir_path();
    let mut fp = String::new();
    for name in ["games.json", "apps.json", "services.json"] {
        let path = dir.join(name);
        match std::fs::metadata(&path) {
            Ok(m) => {
                let stamp = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                fp.push_str(&format!("{}:{}:{};", path.display(), m.len(), stamp));
            }
            Err(_) => fp.push_str(&format!("{}:missing;", path.display())),
        }
    }
    fp
}

fn read_rule<T: for<'de> Deserialize<'de>>(path: &Path, default_json: &str) -> Result<T, String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| default_json.to_string());
    serde_json::from_str::<T>(&text).map_err(|e| format!("{} 解析失败: {e}", path.display()))
}

impl Rules {
    /// 严格加载：任一规则文件解析失败都会返回错误，由调用方保留上一份有效规则
    pub fn load_checked() -> Result<Rules, String> {
        let dir = rules_dir();
        let fp = fingerprint();
        let games = read_rule::<GamesRules>(&dir.join("games.json"), DEFAULT_GAMES)?;
        let apps = read_rule::<AppsRules>(&dir.join("apps.json"), DEFAULT_APPS)?;
        let services = read_rule::<ServicesRules>(&dir.join("services.json"), DEFAULT_SERVICES)?;
        Ok(Rules { games, apps, services, fingerprint: fp })
    }

    pub fn load() -> Rules {
        Self::load_checked().unwrap_or_else(|_| {
            let fp = fingerprint();
            let games = serde_json::from_str(DEFAULT_GAMES).unwrap_or(GamesRules {
                version: default_version(),
                updated: String::new(),
                note: String::new(),
                heuristic_dirs: Vec::new(),
                heuristic_deny: Vec::new(),
                games: Vec::new(),
            });
            let apps = serde_json::from_str(DEFAULT_APPS).unwrap_or(AppsRules {
                version: default_version(),
                updated: String::new(),
                note: String::new(),
                critical: Vec::new(),
                critical_patterns: Vec::new(),
                catalog: Vec::new(),
            });
            let services = serde_json::from_str(DEFAULT_SERVICES).unwrap_or(ServicesRules {
                version: default_version(),
                updated: String::new(),
                note: String::new(),
                whitelist: Vec::new(),
                known: HashMap::new(),
                driver_whitelist_prefixes: Vec::new(),
            });
            Rules { games, apps, services, fingerprint: fp }
        })
    }

    pub fn find_game(&self, exe: &str) -> Option<&GameRule> {
        let lower = exe.to_lowercase();
        self.games.games.iter().find(|g| g.exe.eq_ignore_ascii_case(&lower))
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
