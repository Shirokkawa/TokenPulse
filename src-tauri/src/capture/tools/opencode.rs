//! OpenCode capture (best-effort).
//!
//! OpenCode stores its local data in a SQLite database. The exact schema
//! varies between versions and OpenCode is not installed on every machine, so
//! this module probes the database defensively: it only reports
//! `can_capture = true` when it actually finds token-bearing message parts.
//! It never copies the database — it only reads metadata columns.

use std::path::{Path, PathBuf};

use rusqlite::{Connection as SqlConnection, OpenFlags};
use serde_json::Value;

use super::{get_i64, insert_transcript_record};
use crate::capture::models::{ScanResult, ToolDetection};
use crate::capture::registry::CaptureTool;
use crate::logging;
use crate::models::UsageRecordInput;

pub const TOOL_ID: &str = "opencode";
pub const DISPLAY_NAME: &str = "OpenCode";
pub const PROVIDER_ID: &str = "opencode";

const MAX_ROWS: i64 = 500;

pub struct OpenCodeTool;

impl CaptureTool for OpenCodeTool {
    fn id(&self) -> &'static str {
        TOOL_ID
    }
    fn display(&self) -> &'static str {
        DISPLAY_NAME
    }
    fn detect(&self, home: &Path, conn: &rusqlite::Connection) -> ToolDetection {
        detect(home, conn)
    }
    fn scan(
        &self,
        home: &Path,
        conn: &rusqlite::Connection,
        _proxy_running: bool,
    ) -> Result<ScanResult, String> {
        scan(home, conn)
    }
}

pub fn config_dir(home: &Path) -> PathBuf {
    // Windows: %APPDATA%\opencode ; otherwise ~/.config/opencode
    if cfg!(windows) {
        dirs::config_dir()
            .unwrap_or_else(|| home.to_path_buf())
            .join("opencode")
    } else {
        home.join(".config/opencode")
    }
}

pub fn data_dir(home: &Path) -> PathBuf {
    if cfg!(windows) {
        config_dir(home)
    } else {
        home.join(".local/share/opencode")
    }
}

pub fn config_path(home: &Path) -> PathBuf {
    config_dir(home).join("opencode.json")
}

pub fn db_path(home: &Path) -> PathBuf {
    data_dir(home).join("storage/opencode.db")
}

pub fn detect(home: &Path, _conn: &rusqlite::Connection) -> ToolDetection {
    let cfg = config_path(home);
    let db = db_path(home);
    let installed = cfg.exists() || db.exists();
    let mut det = ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed,
        detection_method: "opencode.json / storage/opencode.db".into(),
        data_path: db.exists().then(|| db.to_string_lossy().into_owned()),
        config_path: cfg.exists().then(|| cfg.to_string_lossy().into_owned()),
        capture_method: "local_transcript".into(),
        local_capture: if installed {
            "unverified".into()
        } else {
            "not_installed".into()
        },
        // Provider wire protocol is not verified on this machine => never
        // auto-configure until it is confirmed as OpenAI-compatible chat.
        proxy_configuration: if installed {
            "unverified".into()
        } else {
            "not_installed".into()
        },
        preferred_method: "unavailable".into(),
        protocol: None,
        configuration_supported: false,
        currently_configured: false,
        can_capture: false,
        status: "not_detected".into(),
        detail: "未检测到 OpenCode".into(),
        last_activity_at: None,
    };
    if !installed {
        return det;
    }

    // Probe: can we read token usage from the local DB right now?
    if probe_db(&db) {
        det.can_capture = true;
        det.local_capture = "supported".into();
        det.preferred_method = "local_transcript".into();
        det.status = "capturing".into();
        det.detail = "正在从 OpenCode 本地数据库读取用量元数据".into();
        det.last_activity_at = db_last_activity(&db);
    } else {
        det.status = "detected".into();
        det.detail =
            "已检测到 OpenCode，但本地数据库结构未验证，暂不能可靠捕获（可手动配置 Proxy）".into();
    }
    det
}

/// Quick read-only probe: does the messages table expose token usage?
fn probe_db(db: &Path) -> bool {
    if !db.exists() {
        return false;
    }
    let Ok(conn) = SqlConnection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return false;
    };
    let has_messages: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='messages'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !has_messages {
        return false;
    }
    // Look at a sample row for token fields.
    let mut stmt = match conn.prepare("SELECT data FROM messages LIMIT 20") {
        Ok(s) => s,
        Err(_) => return false,
    };
    let rows = match stmt.query_map([], |r| r.get::<_, String>(0)) {
        Ok(rows) => rows,
        Err(_) => return false,
    };
    for row in rows.flatten() {
        if let Ok(v) = serde_json::from_str::<Value>(&row) {
            if v.get("tokens").is_some() || v.get("usage").is_some() {
                return true;
            }
        }
    }
    false
}

fn db_last_activity(db: &Path) -> Option<String> {
    let conn = SqlConnection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let ts: Option<String> = conn
        .query_row(
            "SELECT MAX(createdAt) FROM messages",
            [],
            |r| r.get(0),
        )
        .ok();
    ts
}

pub fn scan(home: &Path, conn: &rusqlite::Connection) -> Result<ScanResult, String> {
    let db = db_path(home);
    if !db.exists() {
        return Ok(ScanResult {
            tool_id: TOOL_ID.into(),
            scanned: false,
            new_records: 0,
            message: "未找到 OpenCode 数据库".into(),
        });
    }
    let db_conn = match SqlConnection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(e) => {
            return Ok(ScanResult {
                tool_id: TOOL_ID.into(),
                scanned: false,
                new_records: 0,
                message: format!("无法读取 OpenCode 数据库（可能被占用）: {e}"),
            });
        }
    };

    let mut stmt = match db_conn.prepare(
        "SELECT id, sessionID, data, createdAt FROM messages ORDER BY createdAt DESC LIMIT ?1",
    ) {
        Ok(s) => s,
        Err(_) => {
            return Ok(ScanResult {
                tool_id: TOOL_ID.into(),
                scanned: false,
                new_records: 0,
                message: "OpenCode 数据库结构未识别（无 messages 表）".into(),
            });
        }
    };
    let rows = stmt
        .query_map([MAX_ROWS], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut new_records = 0i64;
    for row in rows.flatten() {
        let (id, session_id, data, created_at) = row;
        let Ok(v) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let tokens = match v.get("tokens").or_else(|| v.get("usage")) {
            Some(t) if t.is_object() => t,
            _ => continue,
        };
        let input = get_i64(tokens, "input");
        let output = get_i64(tokens, "output");
        let total = get_i64(tokens, "total");
        let reasoning = get_i64(tokens, "reasoning");
        let cache_read = tokens
            .get("cache")
            .and_then(|c| c.get("read"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        let cache_write = tokens
            .get("cache")
            .and_then(|c| c.get("write"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        if total <= 0 && input <= 0 && output <= 0 {
            continue;
        }
        let model = v
            .get("model")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let cwd = v.get("cwd").and_then(|x| x.as_str()).map(|s| s.to_string());
        let rec = UsageRecordInput {
            timestamp: super::normalize_timestamp(&created_at),
            request_id: format!("opencode:{id}"),
            model: if model.is_empty() { "opencode".into() } else { model },
            cwd,
            model_canonical: None,
            provider_resolved: None,
            provider_confidence: None,
            provider_evidence: None,
            project_id: None,
            project_name: None,
            workspace_root: None,
            repository_root: None,
            attribution_confidence: None,
            attribution_source: None,
            prompt_tokens: input + cache_write,
            completion_tokens: output,
            total_tokens: if total > 0 { total } else { input + output },
            prompt_cache_hit_tokens: cache_read,
            prompt_cache_miss_tokens: input + cache_write,
            reasoning_tokens: reasoning,
            estimated_cost: None,
            currency: None,
            status: "ok".into(),
            provider_id: PROVIDER_ID.into(),
            account_id: "default".into(),
        session_id: (!session_id.is_empty()).then_some(session_id),
        session_title: None,
            usage_source: "local_transcript".into(),
            cost_source: String::new(),
        };
        if insert_transcript_record(conn, &rec)? {
            new_records += 1;
        }
    }

    if new_records > 0 {
        logging::info(&format!("opencode transcript scan: {new_records} new usage records"));
    }
    Ok(ScanResult {
        tool_id: TOOL_ID.into(),
        scanned: true,
        new_records,
        message: if new_records > 0 {
            format!("导入 {new_records} 条 OpenCode 用量记录")
        } else {
            "没有新的 OpenCode 用量".into()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn probe_detects_tokens_in_sample_db() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-opencode-test-{}-{}", std::process::id(), ts));
        let _ = fs::create_dir_all(dir.join("storage"));
        let db = dir.join("storage/opencode.db");
        let conn = SqlConnection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE messages (id TEXT PRIMARY KEY, sessionID TEXT, data TEXT, createdAt TEXT, error TEXT);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages(id, sessionID, data, createdAt) VALUES
             ('m1','s1', '{\"type\":\"step-finish\",\"tokens\":{\"input\":100,\"output\":50,\"total\":150,\"reasoning\":10,\"cache\":{\"read\":20,\"write\":5}},\"model\":\"deepseek-chat\"}', '2026-08-14T03:00:00.000Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages(id, sessionID, data, createdAt) VALUES
             ('m2','s1', '{\"type\":\"text\",\"text\":\"hello\"}', '2026-08-14T03:00:01.000Z')",
            [],
        )
        .unwrap();
        drop(conn);
        assert!(probe_db(&db));
        let _ = fs::remove_dir_all(&dir);
    }
}
