//! Generic OpenAI-compatible chat configuration workflow.
//!
//! Layering (kept deliberately light, no traits / plugin registry):
//! - "which protocols the TokenPulse proxy supports + proxy address + how to
//!   verify" is GLOBAL: capture::protocol.
//! - "where a specific tool's config file is and how to safely edit it" is
//!   TOOL-SPECIFIC: capture::tools/*.
//! - this module is the SHARED SAFE WORKFLOW every tool uses:
//!     proxy running? -> backup -> write -> verify -> rollback -> marker.
//!
//! It never reads API keys / OAuth tokens, never touches unrelated settings,
//! and always refuses to overwrite a file the user changed after TokenPulse
//! last modified it (hash protection lives in capture::backup).

use std::path::Path;

use rusqlite::Connection;
use serde_json::Value;

use crate::capture::backup::{read_config, BackupMeta, BackupStore};
use crate::capture::models::ConfigureResult;
use crate::logging;

/// Everything `apply()` needs to perform one confirmed config change.
pub struct ApplyConfigChange<'a> {
    pub tool_id: &'a str,
    pub config_path: &'a Path,
    pub proxy_port: u16,
    pub proxy_running: bool,
    pub backup: &'a BackupStore,
    pub original_content: String,
    pub modified_content: String,
    /// Verifies the written file matches expectations for this tool.
    pub verify: fn(&str, u16) -> bool,
}

/// Shared safe workflow: backup -> write -> verify -> rollback -> marker.
/// The caller is responsible for user confirmation BEFORE calling this.
pub fn apply(conn: &Connection, change: &ApplyConfigChange) -> Result<ConfigureResult, String> {
    if !change.proxy_running {
        return Ok(ConfigureResult {
            tool_id: change.tool_id.into(),
            ok: false,
            message: "Proxy 未运行。请先在设置中开启 Local Usage Proxy，再自动配置。".into(),
            backup_path: None,
            verified: false,
        });
    }
    if !change.config_path.exists() {
        return Ok(ConfigureResult {
            tool_id: change.tool_id.into(),
            ok: false,
            message: format!(
                "未找到配置文件 {}",
                change.config_path.display()
            ),
            backup_path: None,
            verified: false,
        });
    }
    if change.modified_content == change.original_content {
        return Ok(ConfigureResult {
            tool_id: change.tool_id.into(),
            ok: false,
            message: "配置已经是最新（已指向 TokenPulse）".into(),
            backup_path: None,
            verified: true,
        });
    }

    let meta = BackupMeta {
        tool_id: change.tool_id.into(),
        config_path: change.config_path.to_string_lossy().into_owned(),
        original_hash: crate::capture::backup::file_hash(change.original_content.as_bytes()),
        modified_hash: crate::capture::backup::file_hash(change.modified_content.as_bytes()),
        original_content: change.original_content.clone(),
        modified_content: change.modified_content.clone(),
        created_at: crate::database::now_iso(),
    };
    let backup_path = change.backup.create(&meta)?;

    std::fs::write(change.config_path, &change.modified_content)
        .map_err(|e| format!("写入 {} 失败: {e}", change.config_path.display()))?;

    let verified = read_config(change.config_path)
        .map(|c| (change.verify)(&c, change.proxy_port))
        .unwrap_or(false);
    if !verified {
        let _ = std::fs::write(change.config_path, &change.original_content);
        return Ok(ConfigureResult {
            tool_id: change.tool_id.into(),
            ok: false,
            message: "修改后验证失败，已自动回滚原配置".into(),
            backup_path: Some(backup_path.to_string_lossy().into_owned()),
            verified: false,
        });
    }

    save_configured_marker(conn, change.tool_id, &meta)?;
    logging::info(&format!(
        "{} auto-configured to TokenPulse proxy (backup {})",
        change.tool_id,
        backup_path.display()
    ));
    Ok(ConfigureResult {
        tool_id: change.tool_id.into(),
        ok: true,
        message: format!(
            "已连接 TokenPulse（base_url {}）。原配置已备份，可随时恢复。",
            crate::capture::protocol::proxy_base_url(change.proxy_port)
        ),
        backup_path: Some(backup_path.to_string_lossy().into_owned()),
        verified: true,
    })
}

// ---------- TokenPulse-configured marker (app_settings) ----------

/// True when TokenPulse previously configured this tool AND the current file
/// still matches exactly what TokenPulse wrote.
pub fn is_currently_configured(conn: &Connection, tool_id: &str, config_path: &Path) -> bool {
    let key = format!("capture_configured_{tool_id}");
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [&key],
            |r| r.get(0),
        )
        .ok();
    let Some(json) = json else {
        return false;
    };
    let Ok(meta) = serde_json::from_str::<BackupMeta>(&json) else {
        return false;
    };
    let Ok(current) = std::fs::read(config_path) else {
        return false;
    };
    crate::capture::backup::file_hash(&current) == meta.modified_hash
}

/// Persist the "TokenPulse configured this tool" marker in app_settings.
pub fn save_configured_marker(
    conn: &Connection,
    tool_id: &str,
    meta: &BackupMeta,
) -> Result<(), String> {
    let key = format!("capture_configured_{tool_id}");
    let json = serde_json::to_string(meta).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![key, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear_configured_marker(conn: &Connection, tool_id: &str) -> Result<(), String> {
    let key = format!("capture_configured_{tool_id}");
    conn.execute("DELETE FROM app_settings WHERE key = ?1", [&key])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Generic JSON config editor ----------

/// Generic, dependency-free helpers for tools whose config is JSON with a
/// base-URL field. Recognizes common spellings: baseURL / base_url / baseUrl.
///
/// Currently no shipped adapter calls these yet (OpenCode etc. will use them
/// once their provider protocol is verified) — kept small and fully tested.
#[allow(dead_code)]
pub mod json {
    use super::*;

    /// Set the TOP-LEVEL base URL on a generic JSON config, preserving every
    /// other key (including apiKey / auth fields). Nested provider blocks are
    /// intentionally NOT touched here — picking the active provider is
    /// tool-specific and belongs in the tool module.
    pub fn set_base_url(config: &Value, url: &str) -> Value {
        let mut out = config.clone();
        if let Some(obj) = out.as_object_mut() {
            let mut replaced = false;
            for key in ["baseURL", "base_url", "baseUrl"] {
                if let Some(v) = obj.get_mut(key) {
                    *v = Value::String(url.to_string());
                    replaced = true;
                    break;
                }
            }
            if !replaced {
                obj.insert("baseURL".to_string(), Value::String(url.to_string()));
            }
        }
        out
    }

    /// Read the current base URL from a generic JSON config (best effort).
    pub fn get_base_url(config: &Value) -> Option<String> {
        let obj = config.as_object()?;
        for key in ["baseURL", "base_url", "baseUrl"] {
            if let Some(v) = obj.get(key).and_then(|v| v.as_str()) {
                return Some(v.to_string());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("tp-config-test-{}-{}", std::process::id(), ts))
    }

    fn temp_store(dir: &Path) -> BackupStore {
        BackupStore {
            dir: dir.join("backups"),
        }
    }

    fn verify_url(content: &str, port: u16) -> bool {
        content.contains(&crate::capture::protocol::proxy_base_url(port))
    }

    #[test]
    fn apply_backs_up_modifies_verifies_and_marks() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("tool.json");
        std::fs::write(&cfg, "{\"baseURL\":\"https://old.example/v1\",\"apiKey\":\"sk-keep\"}").unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();

        let v = serde_json::from_str::<Value>(
            &std::fs::read_to_string(&cfg).unwrap(),
        )
        .unwrap();
        let modified = json::set_base_url(&v, &crate::capture::protocol::proxy_base_url(8765));
        let result = apply(
            &conn,
            &ApplyConfigChange {
                tool_id: "generic_test",
                config_path: &cfg,
                proxy_port: 8765,
                proxy_running: true,
                backup: &temp_store(&dir),
                original_content: std::fs::read_to_string(&cfg).unwrap(),
                modified_content: serde_json::to_string(&modified).unwrap(),
                verify: verify_url,
            },
        )
        .unwrap();
        assert!(result.ok && result.verified);
        assert!(result.backup_path.is_some());

        // File now points at TokenPulse; API key untouched.
        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(
            written["baseURL"],
            crate::capture::protocol::proxy_base_url(8765)
        );
        assert_eq!(written["apiKey"], "sk-keep");
        assert!(crate::capture::config::is_currently_configured(
            &conn,
            "generic_test",
            &cfg
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_rolls_back_when_verify_fails() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("tool.json");
        let original = "{\"baseURL\":\"https://old.example/v1\"}";
        std::fs::write(&cfg, original).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();

        // verify always false -> must roll back to the exact original bytes.
        let result = apply(
            &conn,
            &ApplyConfigChange {
                tool_id: "generic_test",
                config_path: &cfg,
                proxy_port: 8765,
                proxy_running: true,
                backup: &temp_store(&dir),
                original_content: original.into(),
                modified_content: "{\"baseURL\":\"http://127.0.0.1:8765/v1\"}".into(),
                verify: |_, _| false,
            },
        )
        .unwrap();
        assert!(!result.ok && !result.verified);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), original);
        assert!(!crate::capture::config::is_currently_configured(
            &conn,
            "generic_test",
            &cfg
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_refuses_when_proxy_not_running() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("tool.json");
        std::fs::write(&cfg, "{\"baseURL\":\"x\"}").unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        let result = apply(
            &conn,
            &ApplyConfigChange {
                tool_id: "generic_test",
                config_path: &cfg,
                proxy_port: 8765,
                proxy_running: false,
                backup: &temp_store(&dir),
                original_content: "{\"baseURL\":\"x\"}".into(),
                modified_content: "{\"baseURL\":\"http://127.0.0.1:8765/v1\"}".into(),
                verify: verify_url,
            },
        )
        .unwrap();
        assert!(!result.ok);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{\"baseURL\":\"x\"}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_is_noop_when_already_configured() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("tool.json");
        let content = "{\"baseURL\":\"http://127.0.0.1:8765/v1\"}";
        std::fs::write(&cfg, content).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        let result = apply(
            &conn,
            &ApplyConfigChange {
                tool_id: "generic_test",
                config_path: &cfg,
                proxy_port: 8765,
                proxy_running: true,
                backup: &temp_store(&dir),
                original_content: content.into(),
                modified_content: content.into(),
                verify: verify_url,
            },
        )
        .unwrap();
        assert!(!result.ok);
        assert!(result.verified);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_editor_preserves_unrelated_keys() {
        let v: Value = serde_json::from_str(
            r#"{"baseURL":"https://api.example/v1","apiKey":"sk-secret","model":"deepseek-chat"}"#,
        )
        .unwrap();
        let edited = json::set_base_url(&v, "http://127.0.0.1:8765/v1");
        assert_eq!(edited["baseURL"], "http://127.0.0.1:8765/v1");
        assert_eq!(edited["apiKey"], "sk-secret");
        assert_eq!(edited["model"], "deepseek-chat");
    }

    #[test]
    fn json_editor_never_touches_nested_provider_blocks() {
        let v: Value = serde_json::from_str(
            r#"{"provider":{"deepseek":{"baseURL":"https://api.example/v1","apiKey":"sk-secret"}}}"#,
        )
        .unwrap();
        let edited = json::set_base_url(&v, "http://127.0.0.1:8765/v1");
        // Top-level absent -> generic editor adds a top-level baseURL, but the
        // nested provider block must remain untouched.
        assert_eq!(edited["provider"]["deepseek"]["baseURL"], "https://api.example/v1");
        assert_eq!(edited["provider"]["deepseek"]["apiKey"], "sk-secret");
        assert_eq!(edited["baseURL"], "http://127.0.0.1:8765/v1");
    }

    #[test]
    fn json_editor_recognizes_spellings() {
        for key in ["baseURL", "base_url", "baseUrl"] {
            let v: Value = serde_json::from_str(&format!(r#"{{"{key}":"https://old/v1"}}"#)).unwrap();
            let edited = json::set_base_url(&v, "http://127.0.0.1:9000/v1");
            assert_eq!(json::get_base_url(&edited).as_deref(), Some("http://127.0.0.1:9000/v1"));
        }
    }
}
