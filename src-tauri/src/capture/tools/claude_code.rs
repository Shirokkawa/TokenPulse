//! Claude Code capture.
//!
//! Claude Code writes a JSONL transcript per project under
//! `~/.claude/projects/**/*.jsonl`. Assistant messages carry real usage
//! (`message.usage`). We extract ONLY metadata (tokens, model, timestamp,
//! session id, cwd) and never persist message content.
//!
//! Auto-proxy configuration is intentionally NOT supported: Claude Code speaks
//! the Anthropic Messages API, and the TokenPulse local proxy only handles
//! OpenAI-compatible `/chat/completions`. Claiming otherwise would be a lie.

use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::Connection;
use serde_json::Value;

use super::{cursor_key, get_i64, insert_transcript_record, load_cursor, save_cursor};
use crate::capture::models::{ScanResult, ToolDetection};
use crate::capture::registry::CaptureTool;
use crate::logging;
use crate::models::UsageRecordInput;

pub const TOOL_ID: &str = "claude_code";
pub const DISPLAY_NAME: &str = "Claude Code";
pub const PROVIDER_ID: &str = "anthropic";

const MAX_FILES: usize = 30;
const MAX_NEW_LINES_PER_SCAN: usize = 200_000;

pub struct ClaudeCodeTool;

impl CaptureTool for ClaudeCodeTool {
    fn id(&self) -> &'static str {
        TOOL_ID
    }
    fn display(&self) -> &'static str {
        DISPLAY_NAME
    }
    fn detect(&self, home: &Path, conn: &Connection) -> ToolDetection {
        detect(home, conn)
    }
    fn scan(
        &self,
        home: &Path,
        conn: &Connection,
        _proxy_running: bool,
    ) -> Result<ScanResult, String> {
        scan(home, conn)
    }
}

pub fn base_dir(home: &Path) -> PathBuf {
    home.join(".claude")
}

pub fn projects_dir(home: &Path) -> PathBuf {
    base_dir(home).join("projects")
}

pub fn config_path(home: &Path) -> PathBuf {
    base_dir(home).join("settings.json")
}

pub fn detect(home: &Path, conn: &Connection) -> ToolDetection {
    let projects = projects_dir(home);
    let cfg = config_path(home);
    let installed = projects.is_dir();
    let mut det = ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed,
        detection_method: "~/.claude/projects".into(),
        data_path: installed.then(|| projects.to_string_lossy().into_owned()),
        config_path: Some(cfg.to_string_lossy().into_owned()),
        capture_method: "local_transcript".into(),
        local_capture: if installed {
            "unavailable".into()
        } else {
            "not_installed".into()
        },
        // Claude Code speaks the Anthropic Messages API; the TokenPulse proxy
        // does not support it => auto proxy configuration is blocked.
        proxy_configuration: if installed {
            "blocked".into()
        } else {
            "not_installed".into()
        },
        preferred_method: "unavailable".into(),
        protocol: installed.then(|| "anthropic-messages".to_string()),
        configuration_supported: false,
        currently_configured: false,
        can_capture: false,
        status: "not_detected".into(),
        detail: "未检测到 Claude Code（~/.claude/projects 不存在）".into(),
        last_activity_at: None,
    };
    if !installed {
        return det;
    }

    let files = collect_jsonl(&projects);
    if files.is_empty() {
        det.status = "detected".into();
        det.detail = "已检测到 Claude Code，但还没有本地 transcript 文件".into();
        return det;
    }

    det.capture_method = "local_transcript".into();
    det.local_capture = "supported".into();
    det.preferred_method = "local_transcript".into();
    det.can_capture = true;
    det.status = "capturing".into();
    det.last_activity_at = newest_mtime(&files);
    det.currently_configured = crate::capture::config::is_currently_configured(conn, TOOL_ID, &cfg);
    det.detail = format!(
        "正在从本地 transcript 捕获（{} 个 JSONL 文件，最近活动 {})",
        files.len(),
        det.last_activity_at.as_deref().unwrap_or("未知")
    );
    det.detail = format!(
        "{}。TokenPulse 只读取用量元数据，不修改 Claude Code 配置。",
        det.detail
    );
    det
}

pub fn scan(home: &Path, conn: &Connection) -> Result<ScanResult, String> {
    let projects = projects_dir(home);
    let mut files = collect_jsonl(&projects);
    // Newest first — focus on recent sessions.
    files.sort_by(|a, b| mtime(b).cmp(&mtime(a)));

    let mut new_records = 0i64;
    let mut scanned_files = 0usize;
    let mut total_lines = 0usize;

    for path in files.into_iter().take(MAX_FILES) {
        let key = cursor_key(TOOL_ID, &path);
        let cursor = load_cursor(conn, &key);
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        let reader = std::io::BufReader::new(file);
        scanned_files += 1;
        let mut consumed = cursor;
        for (idx, line) in reader.lines().enumerate() {
            let idx = idx as i64;
            if idx < cursor {
                continue;
            }
            total_lines += 1;
            if total_lines > MAX_NEW_LINES_PER_SCAN {
                break;
            }
            let Ok(line) = line else {
                // Read error (file still being written); retry the tail next scan.
                consumed = idx;
                break;
            };
            consumed = idx + 1;
            // Fast reject: only assistant messages carry usage.
            if !line.contains("\"type\":\"assistant\"") || !line.contains("usage") {
                continue;
            }
            match parse_assistant_line(&line) {
                Ok(Some(rec)) => {
                    if insert_transcript_record(conn, &rec)? {
                        new_records += 1;
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    // Line may be mid-write; do not consume so we retry later.
                    consumed = idx;
                    break;
                }
            }
        }
        save_cursor(conn, &key, consumed);
    }

    if new_records > 0 {
        logging::info(&format!(
            "claude_code transcript scan: {scanned_files} files, {new_records} new usage records"
        ));
    }
    Ok(ScanResult {
        tool_id: TOOL_ID.into(),
        scanned: scanned_files > 0,
        new_records,
        message: if new_records > 0 {
            format!("导入 {new_records} 条 Claude Code 用量记录")
        } else {
            "没有新的 Claude Code 用量".into()
        },
    })
}

/// Parse one assistant transcript line into a metadata-only UsageRecordInput.
fn parse_assistant_line(line: &str) -> Result<Option<UsageRecordInput>, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let usage = match v.pointer("/message/usage") {
        Some(u) if u.is_object() => u,
        _ => return Ok(None),
    };
    let message = v
        .get("message")
        .and_then(|m| m.as_object())
        .ok_or_else(|| "message not object".to_string())?;
    let uuid = v
        .get("uuid")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if uuid.is_empty() {
        return Ok(None);
    }

    let input = get_i64(usage, "input_tokens");
    let output = get_i64(usage, "output_tokens");
    let cache_read = get_i64(usage, "cache_read_input_tokens");
    let cache_write = get_i64(usage, "cache_creation_input_tokens");
    let model = message
        .get("model")
        .and_then(|m| m.as_str())
        .unwrap_or("")
        .to_string();
    let ts = v
        .get("timestamp")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let session = v
        .get("sessionId")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let cwd = v
        .get("cwd")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let rec = UsageRecordInput {
        timestamp: super::normalize_timestamp(&ts),
        request_id: format!("claude:{uuid}"),
        model,
        cwd,
        model_canonical: None,
        provider_resolved: Some("anthropic".to_string()),
        provider_confidence: Some("high".to_string()),
        provider_evidence: Some("tool provider = anthropic".to_string()),
        project_id: None,
        project_name: None,
        workspace_root: None,
        repository_root: None,
        attribution_confidence: None,
        attribution_source: None,
        prompt_tokens: input + cache_write,
        completion_tokens: output,
        total_tokens: input + output + cache_read + cache_write,
        prompt_cache_hit_tokens: cache_read,
        prompt_cache_miss_tokens: input + cache_write,
        reasoning_tokens: 0,
        estimated_cost: None,
        currency: None,
        status: "ok".into(),
        provider_id: PROVIDER_ID.into(),
        account_id: "default".into(),
        session_id: (!session.is_empty()).then_some(session),
        session_title: None,
        usage_source: "local_transcript".into(),
        cost_source: String::new(),
    };
    Ok(Some(rec))
}

pub fn collect_jsonl(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"))
            {
                out.push(p);
            }
        }
    }
    walk(dir, &mut out);
    out
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn newest_mtime(files: &[PathBuf]) -> Option<String> {
    let newest = files.iter().max_by_key(|p| mtime(p))?;
    let t: chrono::DateTime<chrono::Local> = mtime(newest).into();
    Some(t.format("%Y-%m-%d %H:%M").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_assistant_line_extracts_usage_only() {
        let line = r#"{"parentUuid":null,"type":"assistant","cwd":"C:\\proj\\demo","sessionId":"sess-123","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":20,"cache_creation_input_tokens":10},"content":[{"type":"text","text":"SECRET BODY"}],"stop_reason":"end_turn"},"uuid":"u-1","timestamp":"2026-08-14T03:33:22.869Z","requestId":"req-1"}"#;
        let rec = parse_assistant_line(line).unwrap().unwrap();
        assert_eq!(rec.request_id, "claude:u-1");
        assert_eq!(rec.model, "claude-sonnet-4-5");
        assert_eq!(rec.prompt_tokens, 110);
        assert_eq!(rec.completion_tokens, 50);
        assert_eq!(rec.total_tokens, 180);
        assert_eq!(rec.prompt_cache_hit_tokens, 20);
        assert_eq!(rec.prompt_cache_miss_tokens, 110);
        assert_eq!(rec.session_id.as_deref(), Some("sess-123"));
        assert_eq!(rec.usage_source, "local_transcript");
        assert_eq!(rec.provider_id, "anthropic");
        // The transcript body must never be stored.
        let ser = serde_json::to_string(&rec).unwrap();
        assert!(!ser.contains("SECRET BODY"));
        assert!(!ser.contains("content"));
    }

    #[test]
    fn parse_skips_user_lines() {
        let line = r#"{"type":"user","message":{"role":"user","content":"hi"},"uuid":"u-2","timestamp":"2026-08-14T03:00:00Z"}"#;
        assert!(parse_assistant_line(line).unwrap().is_none());
    }

    #[test]
    fn parse_ignores_unparseable_line() {
        assert!(parse_assistant_line("{not json").is_err());
    }
}
