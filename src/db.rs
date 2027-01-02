//! 本地 SQLite：设置、更改记录、会话、日志。
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;

use crate::util::{app_data_dir, now_secs};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRecord {
    pub id: i64,
    pub ts: u64,
    pub kind: String,
    pub target: String,
    pub label: String,
    pub before: Value,
    pub after: Value,
    pub restored: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: i64,
    pub ts: u64,
    pub level: String,
    pub module: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSession {
    pub id: i64,
    pub game: String,
    pub exe: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub duration_sec: u64,
    pub avg_cpu: f32,
    pub avg_gpu: f32,
    pub max_cpu: f32,
    pub max_gpu: f32,
    pub max_temp: f32,
    pub power_w: f32,
    pub stutters: u32,
    pub samples: u32,
    pub auto_detected: bool,
}

/// 游戏会话记录保留上限与保留天数
const GAME_SESSION_LIMIT: i64 = 100;
const GAME_SESSION_RETENTION_SECS: u64 = 90 * 24 * 3600;
/// 日志仅保留最近 7 天且最多 300 条
const LOG_LIMIT: i64 = 300;
const LOG_RETENTION_SECS: u64 = 7 * 24 * 3600;
/// 已还原的备份记录保留最近 7 天且最多 200 条
const RESTORED_CHANGE_LIMIT: i64 = 200;
const RESTORED_CHANGE_RETENTION_SECS: u64 = 7 * 24 * 3600;

fn prune_logs_conn(conn: &Connection) {
    let cutoff = now_secs().saturating_sub(LOG_RETENTION_SECS) as i64;
    let _ = conn.execute("DELETE FROM logs WHERE ts < ?1", params![cutoff]);
    let _ = conn.execute(
        "DELETE FROM logs WHERE id NOT IN (SELECT id FROM logs ORDER BY id DESC LIMIT ?1)",
        params![LOG_LIMIT],
    );
}

fn prune_game_sessions_conn(conn: &Connection) {
    let cutoff = now_secs().saturating_sub(GAME_SESSION_RETENTION_SECS) as i64;
    let _ = conn.execute("DELETE FROM game_sessions WHERE started_at < ?1", params![cutoff]);
    let _ = conn.execute(
        "DELETE FROM game_sessions WHERE id NOT IN (SELECT id FROM game_sessions ORDER BY id DESC LIMIT ?1)",
        params![GAME_SESSION_LIMIT],
    );
}

fn prune_restored_changes_conn(conn: &Connection, keep_secs: u64) {
    let cutoff = now_secs().saturating_sub(keep_secs) as i64;
    let _ = conn.execute("DELETE FROM changes WHERE restored = 1 AND ts < ?1", params![cutoff]);
    let _ = conn.execute(
        "DELETE FROM changes WHERE restored = 1 AND id NOT IN (SELECT id FROM changes WHERE restored = 1 ORDER BY id DESC LIMIT ?1)",
        params![RESTORED_CHANGE_LIMIT],
    );
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -1024;
         PRAGMA journal_size_limit = 4194304;
         CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS changes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts INTEGER NOT NULL,
            kind TEXT NOT NULL,
            target TEXT NOT NULL,
            label TEXT NOT NULL,
            before TEXT NOT NULL,
            after TEXT NOT NULL,
            restored INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS idx_changes_target ON changes(kind, target, restored);
         CREATE TABLE IF NOT EXISTS logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts INTEGER NOT NULL,
            level TEXT NOT NULL,
            module TEXT NOT NULL,
            message TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS game_sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            game TEXT NOT NULL,
            exe TEXT NOT NULL,
            started_at INTEGER NOT NULL,
            ended_at INTEGER NOT NULL,
            duration_sec INTEGER NOT NULL,
            avg_cpu REAL NOT NULL,
            avg_gpu REAL NOT NULL,
            max_cpu REAL NOT NULL,
            max_gpu REAL NOT NULL,
            max_temp REAL NOT NULL,
            power_w REAL NOT NULL,
            stutters INTEGER NOT NULL,
            samples INTEGER NOT NULL,
            auto_detected INTEGER NOT NULL DEFAULT 1
         );",
    )
    .map_err(|e| format!("初始化数据库失败: {e}"))?;
    // 启动时清理过期日志、过期游戏会话与过期还原记录，避免数据库无限增长
    prune_logs_conn(conn);
    prune_game_sessions_conn(conn);
    prune_restored_changes_conn(conn, RESTORED_CHANGE_RETENTION_SECS);
    Ok(())
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open() -> Result<Db, String> {
        let dir = app_data_dir();
        let path = dir.join("minima.db");
        let legacy = dir.join("nexus.db");
        if !path.exists() && legacy.exists() {
            let _ = std::fs::copy(&legacy, &path);
        }
        let conn = Connection::open(&path).map_err(|e| format!("无法打开数据库: {e}"))?;
        init_schema(&conn)?;
        // 启动时收缩 WAL 文件，避免长期运行后 -wal 无限增长
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(Db { conn: Mutex::new(conn) })
    }

    /// 清理超过保留期的已还原备份记录，避免 changes 表只增不减
    pub fn prune_changes(&self, keep_secs: u64) {
        let Ok(conn) = self.conn.lock() else { return };
        prune_restored_changes_conn(&conn, keep_secs);
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get::<_, String>(0)).ok()
    }

    pub fn put_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        conn.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_change(&self, kind: &str, target: &str, label: &str, before: &Value, after: &Value) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        conn.execute(
            "INSERT INTO changes(ts, kind, target, label, before, after, restored) VALUES(?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![now_secs() as i64, kind, target, label, before.to_string(), after.to_string()],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    fn row_to_change(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChangeRecord> {
        let before: String = row.get(5)?;
        let after: String = row.get(6)?;
        Ok(ChangeRecord {
            id: row.get(0)?,
            ts: row.get::<_, i64>(1)? as u64,
            kind: row.get(2)?,
            target: row.get(3)?,
            label: row.get(4)?,
            before: serde_json::from_str(&before).unwrap_or(Value::Null),
            after: serde_json::from_str(&after).unwrap_or(Value::Null),
            restored: row.get::<_, i64>(7)? != 0,
        })
    }

    pub fn list_changes(&self, limit: usize) -> Vec<ChangeRecord> {
        let Ok(conn) = self.conn.lock() else { return vec![] };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, ts, kind, target, label, before, after, restored FROM changes ORDER BY id DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        let rows = stmt.query_map(params![limit as i64], Self::row_to_change);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn list_unrestored(&self) -> Vec<ChangeRecord> {
        let Ok(conn) = self.conn.lock() else { return vec![] };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, ts, kind, target, label, before, after, restored FROM changes WHERE restored = 0 ORDER BY id DESC",
        ) else {
            return vec![];
        };
        let rows = stmt.query_map([], Self::row_to_change);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn count_unrestored(&self) -> usize {
        let Ok(conn) = self.conn.lock() else { return 0 };
        conn.query_row("SELECT COUNT(*) FROM changes WHERE restored = 0", [], |r| r.get::<_, i64>(0))
            .map(|v| v as usize)
            .unwrap_or(0)
    }

    pub fn find_latest_change(&self, kind: &str, target: &str) -> Option<ChangeRecord> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT id, ts, kind, target, label, before, after, restored FROM changes WHERE kind = ?1 AND target = ?2 AND restored = 0 ORDER BY id DESC LIMIT 1",
            params![kind, target],
            Self::row_to_change,
        )
        .ok()
    }

    pub fn get_change(&self, id: i64) -> Option<ChangeRecord> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT id, ts, kind, target, label, before, after, restored FROM changes WHERE id = ?1",
            params![id],
            Self::row_to_change,
        )
        .ok()
    }

    pub fn mark_restored(&self, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        conn.execute("UPDATE changes SET restored = 1 WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_log(&self, level: &str, module: &str, message: &str) -> LogEntry {
        let ts = now_secs();
        let conn = self.conn.lock();
        if let Ok(conn) = conn {
            let _ = conn.execute(
                "INSERT INTO logs(ts, level, module, message) VALUES(?1, ?2, ?3, ?4)",
                params![ts as i64, level, module, message],
            );
            let id = conn.last_insert_rowid();
            prune_logs_conn(&conn);
            return LogEntry { id, ts, level: level.into(), module: module.into(), message: message.into() };
        }
        LogEntry { id: 0, ts, level: level.into(), module: module.into(), message: message.into() }
    }

    pub fn recent_logs(&self, limit: usize) -> Vec<LogEntry> {
        let Ok(conn) = self.conn.lock() else { return vec![] };
        let Ok(mut stmt) = conn.prepare("SELECT id, ts, level, module, message FROM logs ORDER BY id DESC LIMIT ?1") else {
            return vec![];
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(LogEntry {
                id: r.get(0)?,
                ts: r.get::<_, i64>(1)? as u64,
                level: r.get(2)?,
                module: r.get(3)?,
                message: r.get(4)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn add_game_session(&self, s: &GameSession) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        conn.execute(
            "INSERT INTO game_sessions(game, exe, started_at, ended_at, duration_sec, avg_cpu, avg_gpu, max_cpu, max_gpu, max_temp, power_w, stutters, samples, auto_detected)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                s.game, s.exe, s.started_at as i64, s.ended_at as i64, s.duration_sec as i64,
                s.avg_cpu, s.avg_gpu, s.max_cpu, s.max_gpu, s.max_temp, s.power_w, s.stutters, s.samples, s.auto_detected as i64
            ],
        )
        .map_err(|e| e.to_string())?;
        let id = conn.last_insert_rowid();
        // 游戏会话仅保留最近 90 天且最多 100 条，避免长期使用后数据库无限增长
        prune_game_sessions_conn(&conn);
        Ok(id)
    }

    pub fn list_game_sessions(&self, limit: usize) -> Vec<GameSession> {
        let Ok(conn) = self.conn.lock() else { return vec![] };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, game, exe, started_at, ended_at, duration_sec, avg_cpu, avg_gpu, max_cpu, max_gpu, max_temp, power_w, stutters, samples, auto_detected
             FROM game_sessions ORDER BY id DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(GameSession {
                id: r.get(0)?,
                game: r.get(1)?,
                exe: r.get(2)?,
                started_at: r.get::<_, i64>(3)? as u64,
                ended_at: r.get::<_, i64>(4)? as u64,
                duration_sec: r.get::<_, i64>(5)? as u64,
                avg_cpu: r.get(6)?,
                avg_gpu: r.get(7)?,
                max_cpu: r.get(8)?,
                max_gpu: r.get(9)?,
                max_temp: r.get(10)?,
                power_w: r.get(11)?,
                stutters: r.get::<_, i64>(12)? as u32,
                samples: r.get::<_, i64>(13)? as u32,
                auto_detected: r.get::<_, i64>(14)? != 0,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn logs_are_pruned_by_days_and_count() {
        let conn = mem_db();
        let now = now_secs() as i64;
        conn.execute(
            "INSERT INTO logs(ts, level, module, message) VALUES(?1, 'info', 'test', 'old')",
            params![now - LOG_RETENTION_SECS as i64 - 10],
        )
        .unwrap();
        for i in 0..(LOG_LIMIT + 20) {
            conn.execute(
                "INSERT INTO logs(ts, level, module, message) VALUES(?1, 'info', 'test', ?2)",
                params![now - i, format!("m{i}")],
            )
            .unwrap();
        }
        prune_logs_conn(&conn);
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM logs", [], |r| r.get(0)).unwrap();
        assert_eq!(count, LOG_LIMIT);
        let old: i64 = conn.query_row("SELECT COUNT(*) FROM logs WHERE message = 'old'", [], |r| r.get(0)).unwrap();
        assert_eq!(old, 0);
    }

    #[test]
    fn game_sessions_are_pruned_by_days_and_count() {
        let conn = mem_db();
        let now = now_secs() as i64;
        let insert = |started_at: i64, game: &str| {
            conn.execute(
                "INSERT INTO game_sessions(game, exe, started_at, ended_at, duration_sec, avg_cpu, avg_gpu, max_cpu, max_gpu, max_temp, power_w, stutters, samples, auto_detected)
                 VALUES(?1, 'game.exe', ?2, ?2, 60, 10, 20, 30, 40, 50, 60, 0, 10, 1)",
                params![game, started_at],
            )
            .unwrap();
        };
        insert(now - GAME_SESSION_RETENTION_SECS as i64 - 10, "expired");
        for i in 0..(GAME_SESSION_LIMIT + 5) {
            insert(now - i, &format!("g{i}"));
        }
        prune_game_sessions_conn(&conn);
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM game_sessions", [], |r| r.get(0)).unwrap();
        assert_eq!(count, GAME_SESSION_LIMIT);
        let old: i64 = conn.query_row("SELECT COUNT(*) FROM game_sessions WHERE game = 'expired'", [], |r| r.get(0)).unwrap();
        assert_eq!(old, 0);
    }
}
