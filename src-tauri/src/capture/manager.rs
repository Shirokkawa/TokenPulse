//! High-level Capture Manager operations used by Tauri commands.

use rusqlite::Connection;

use super::detector::{detect_all, get_capture_status};
use super::models::{CaptureStatusReport, ConfigureResult, RestoreResult, ScanResult, ToolDetection};
use super::registry;
use crate::logging;
use crate::models::BackfillResult;

pub fn detect_tools(conn: &Connection) -> Result<Vec<ToolDetection>, String> {
    detect_all(conn)
}

pub fn capture_status(conn: &Connection, proxy_running: bool) -> Result<CaptureStatusReport, String> {
    get_capture_status(conn, proxy_running)
}

/// One-shot scan of every tool that can capture from a local transcript.
/// Individual failures are reported per tool instead of aborting the batch.
pub fn scan_transcripts(
    conn: &Connection,
    proxy_running: bool,
) -> Result<Vec<ScanResult>, String> {
    let home = super::tools::home_dir();
    let mut out = Vec::new();
    for tool in registry::TOOLS {
        match tool.scan(&home, conn, proxy_running) {
            Ok(r) if r.scanned || r.new_records > 0 || !r.message.is_empty() => out.push(r),
            Ok(_) => {}
            Err(e) => out.push(ScanResult {
                tool_id: tool.id().into(),
                scanned: false,
                new_records: 0,
                message: format!("扫描失败: {e}"),
            }),
        }
    }
    Ok(out)
}

/// Auto-configure a tool to use the TokenPulse proxy. Requires an already
/// running proxy and explicit user confirmation in the UI (we never modify
/// configuration without it).
pub fn configure_tool(
    conn: &Connection,
    tool_id: &str,
    proxy_port: u16,
    proxy_running: bool,
) -> Result<ConfigureResult, String> {
    // Generic protocol gate: only tools whose DETECTED protocol is
    // OpenAI-compatible chat may be auto-configured. Tool-specific config
    // editing stays in tools/*; this is the global "what the proxy supports".
    let home = super::tools::home_dir();
    let Some(tool) = registry::find(tool_id) else {
        return Ok(ConfigureResult {
            tool_id: tool_id.to_string(),
            ok: false,
            message: "该工具当前不支持自动配置（协议不兼容或未经验证）。".into(),
            backup_path: None,
            verified: false,
        });
    };
    let det = tool.detect(&home, conn);
    if det.proxy_configuration != "supported" {
        let reason = if det.proxy_configuration == "blocked" {
            "TokenPulse 本地中转不支持此工具当前使用的 API 协议，因此不会修改它的配置。"
                .to_string()
        } else {
            "该工具当前不能安全自动配置。".to_string()
        };
        return Ok(ConfigureResult {
            tool_id: tool_id.to_string(),
            ok: false,
            message: reason,
            backup_path: None,
            verified: false,
        });
    }
    tool.configure(conn, proxy_port, proxy_running)
}

/// Restore a tool's configuration from TokenPulse's own backup.
pub fn restore_tool_config(conn: &Connection, tool_id: &str) -> Result<RestoreResult, String> {
    match registry::find(tool_id) {
        Some(tool) => tool.restore(conn),
        None => Ok(RestoreResult {
            tool_id: tool_id.to_string(),
            ok: false,
            message: "该工具没有 TokenPulse 创建的备份".into(),
            restored_path: None,
        }),
    }
}

/// Idempotent historical resolution backfill across all adapters that
/// implement it (currently Codex).
pub fn backfill(conn: &Connection) -> Result<BackfillResult, String> {
    // Always-run lightweight auto-fix (session titles + empty model names from
    // the user's config.toml). Runs BEFORE the fast path so it never gets
    // skipped just because records already have a provider confidence.
    {
        let home = super::tools::home_dir();
        if let Err(e) = super::tools::codex::auto_fix(&home, conn) {
            logging::warn(&format!("codex auto-fix failed: {e}"));
        }
    }

    // Fast path: after the first backfill no record should need resolution.
    // This keeps every subsequent startup O(1) instead of re-parsing all
    // transcripts (which previously blocked the DB for seconds).
    let needs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usage_records
              WHERE usage_source = 'local_transcript'
                AND (provider_confidence IS NULL OR provider_confidence = '')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if needs == 0 {
        return Ok(BackfillResult {
            scanned_files: 0,
            updated_records: 0,
        });
    }
    let home = super::tools::home_dir();
    let mut scanned_files = 0i64;
    let mut updated_records = 0i64;
    for tool in registry::TOOLS {
        if let Some(r) = tool.backfill(&home, conn)? {
            scanned_files += r.scanned_files;
            updated_records += r.updated_records;
        }
    }
    Ok(BackfillResult {
        scanned_files,
        updated_records,
    })
}
