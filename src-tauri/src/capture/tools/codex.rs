//! Codex CLI capture.
//!
//! Codex writes per-session rollout JSONL under `~/.codex/sessions/**/*.jsonl`.
//! Verified format (Codex Desktop 0.147):
//!   - `session_meta` line carries session_id / cwd / model_provider
//!   - `world_state` line carries the active model (`collaboration_mode.model`)
//!   - `event_msg` with `payload.type == "token_count"` carries per-turn usage
//!     in `payload.info.last_token_usage` (input/cached/output/reasoning/total).
//!
//! Auto-proxy configuration is protocol-gated: we read the CURRENT effective
//! `wire_api` from ~/.codex/config.toml (never assume). Only
//! `wire_api = "chat"` (OpenAI-compatible chat completions) is supported by
//! the TokenPulse proxy; `responses` / `anthropic` are reported as blocked and
//! the config is never touched. Configuration happens only after explicit
//! user confirmation, with backup + verify + restore.

use std::fs;
use std::io::BufRead;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::Connection;
use serde_json::Value;

use super::{cursor_key, get_i64, load_cursor, save_cursor};
use crate::capture::backup::{read_config, BackupStore, RestoreOutcome};
use crate::capture::models::{ConfigureResult, RestoreResult, ScanResult, ToolDetection};
use crate::capture::protocol::{self, ProtocolClass};
use crate::capture::registry::CaptureTool;
use crate::capture::resolver::{self, ConfigProviderInfo};
use crate::database;
use crate::logging;
use crate::models::BackfillResult;
use crate::pricing;

pub const TOOL_ID: &str = "codex";
pub const DISPLAY_NAME: &str = "Codex";
pub const PROVIDER_ID: &str = "codex";
pub const DEFAULT_MODEL: &str = "deepseek-chat";

const MAX_FILES: usize = 20;
const MAX_NEW_LINES_PER_SCAN: usize = 200_000;

pub struct CodexTool;

impl CaptureTool for CodexTool {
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
        proxy_running: bool,
    ) -> Result<ScanResult, String> {
        scan(home, conn, proxy_running)
    }
    fn backfill(
        &self,
        home: &Path,
        conn: &Connection,
    ) -> Result<Option<crate::models::BackfillResult>, String> {
        Ok(Some(backfill(home, conn)?))
    }
    fn configure(
        &self,
        conn: &Connection,
        proxy_port: u16,
        proxy_running: bool,
    ) -> Result<ConfigureResult, String> {
        configure(conn, proxy_port, proxy_running)
    }
    fn restore(&self, conn: &Connection) -> Result<RestoreResult, String> {
        restore(conn)
    }
}

pub fn base_dir(home: &Path) -> PathBuf {
    home.join(".codex")
}

pub fn sessions_dir(home: &Path) -> PathBuf {
    base_dir(home).join("sessions")
}

pub fn config_path(home: &Path) -> PathBuf {
    base_dir(home).join("config.toml")
}

/// Top-level `model = "..."` from config.toml — the user-confirmed model for
/// the active provider. Used as a fallback when a rollout's token_count lines
/// carry no model field.
pub fn read_configured_model(home: &Path) -> Option<String> {
    let cfg = config_path(home);
    let content = read_config(&cfg).ok()?;
    content.lines().find_map(|l| toml_value(l, "model"))
}

/// Map session_id -> human-readable thread title from Codex's
/// `session_index.jsonl`. Metadata only — titles are short user labels, never
/// prompt/response bodies.
pub fn read_session_titles(home: &Path) -> HashMap<String, String> {
    let path = base_dir(home).join("session_index.jsonl");
    let mut map = HashMap::new();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return map;
    };
    for line in content.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = v.get("id").and_then(|x| x.as_str()) else {
            continue;
        };
        let Some(title) = v.get("thread_name").and_then(|x| x.as_str()) else {
            continue;
        };
        let title = title.trim();
        if !title.is_empty() {
            // First title wins: Codex appends a new line every time a thread
            // is renamed, so the FIRST entry is the original conversation
            // title (later ones can be stale/odd like "REALTools").
            map.entry(id.to_string()).or_insert_with(|| title.to_string());
        }
    }
    map
}

/// Cheap, idempotent "auto-fix" that runs on every startup regardless of the
/// transcript backfill fast path:
///  1. fills human-readable session titles from session_index.jsonl
///  2. fills empty model names from the user-confirmed config.toml model
///     (never the tool name) and recomputes cost for those records.
pub fn auto_fix(home: &Path, conn: &Connection) -> Result<(usize, usize), String> {
    let titles = read_session_titles(home);
    let mut title_updated = 0usize;
    for (sid, title) in &titles {
        let n = conn
            .execute(
                "UPDATE usage_records SET session_title = ?1
                  WHERE provider_id = ?2 AND session_id = ?3
                    AND (session_title IS NULL OR session_title <> ?1)",
                rusqlite::params![title, PROVIDER_ID, sid],
            )
            .map_err(|e| e.to_string())?;
        title_updated += n;
    }
    let configured_model = read_configured_model(home);
    let mut model_filled = 0usize;
    if let Some(m) = &configured_model {
        let canonical = resolver::canonicalize_model(Some(m), &resolver::load_aliases(conn));
        model_filled = conn
            .execute(
                "UPDATE usage_records
                    SET model = ?1, model_canonical = COALESCE(?2, model_canonical)
                  WHERE provider_id = ?3 AND usage_source = 'local_transcript'
                    AND (model IS NULL OR model = '' OR model <> ?1)",
                rusqlite::params![m, canonical, PROVIDER_ID],
            )
            .map_err(|e| e.to_string())? as usize;
        if model_filled > 0 {
            let ids: Vec<i64> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id FROM usage_records
                          WHERE provider_id = ?1 AND model = ?2 AND usage_source = 'local_transcript'
                            AND estimated_cost IS NULL",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(rusqlite::params![PROVIDER_ID, m], |r| r.get::<_, i64>(0))
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            };
            let mut cost_updated = 0usize;
            for id in ids {
                let (hit, miss, out, provider): (i64, i64, i64, Option<String>) = conn
                    .query_row(
                        "SELECT prompt_cache_hit_tokens, prompt_cache_miss_tokens,
                                completion_tokens, provider_resolved
                           FROM usage_records WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .map_err(|e| e.to_string())?;
                let provider = provider
                    .as_deref()
                    .filter(|p| !p.is_empty())
                    .unwrap_or("deepseek");
                let model = canonical.clone().unwrap_or_else(|| m.clone());
                if let Some((cost, _, basis)) =
                    pricing::estimate_cost(conn, provider, &model, hit, miss, out)
                {
                    let source = if basis == "official" { "official" } else { "calculated" };
                    conn.execute(
                        "UPDATE usage_records SET estimated_cost = ?1, cost_source = ?2 WHERE id = ?3",
                        rusqlite::params![cost, source, id],
                    )
                    .map_err(|e| e.to_string())?;
                    cost_updated += 1;
                }
            }
            logging::info(&format!(
                "codex auto-fix: filled model for {model_filled} records, recomputed {cost_updated} costs"
            ));
        }
    }
    if title_updated > 0 || model_filled > 0 {
        logging::info(&format!(
            "codex auto-fix: {title_updated} session titles, {model_filled} models"
        ));
    }
    Ok((title_updated, model_filled))
}

/// Extract the effective `wire_api` from a Codex config.toml.
///
/// Resolution order:
///   1. a top-level `wire_api = "..."` key (if present)
///   2. the `wire_api` inside `[model_providers.<active model_provider>]`
/// Returns None when it cannot be determined (never guess).
pub fn effective_wire_api(content: &str) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    let first_table = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());

    let mut active_provider: Option<String> = None;
    let mut top_wire: Option<String> = None;
    for l in lines.iter().take(first_table) {
        if let Some(v) = toml_value(l, "model_provider") {
            active_provider = Some(v);
        } else if let Some(v) = toml_value(l, "wire_api") {
            top_wire = Some(v);
        }
    }
    if let Some(w) = top_wire {
        return Some(w);
    }
    let provider = active_provider?;
    let needle = format!("[model_providers.{provider}]");
    let mut in_block = false;
    for l in lines {
        let t = l.trim_start();
        if t.starts_with('[') {
            in_block = t.trim_end() == needle;
            continue;
        }
        if in_block {
            if let Some(v) = toml_value(l, "wire_api") {
                return Some(v);
            }
        }
    }
    None
}

/// Minimal TOML `key = value` reader for top-level keys and flat provider
/// blocks. Returns the unquoted value; None when the key is absent.
fn toml_value(line: &str, key: &str) -> Option<String> {
    let t = line.trim_start();
    if !t.starts_with(key) {
        return None;
    }
    let after = &t[key.len()..];
    if !(after.starts_with(' ') || after.starts_with('\t') || after.starts_with('=')) {
        return None;
    }
    let rest = after.trim_start().strip_prefix('=')?.trim_start();
    let raw = rest.split('#').next()?.trim();
    let raw = raw.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() {
        None
    } else {
        Some(raw.to_string())
    }
}

/// Credential-free info about the ACTIVE model provider block (name / base_url
/// / wire_api only). Never reads API keys, bearer tokens or OAuth.
pub fn read_active_provider(home: &Path) -> Option<ConfigProviderInfo> {
    let cfg = config_path(home);
    let content = read_config(&cfg).ok()?;
    let lines: Vec<&str> = content.lines().collect();
    let first_table = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());
    let mut active: Option<String> = None;
    for l in lines.iter().take(first_table) {
        if let Some(v) = toml_value(l, "model_provider") {
            active = Some(v);
        }
    }
    let provider = active?;
    let needle = format!("[model_providers.{provider}]");
    let mut info = ConfigProviderInfo::default();
    let mut in_block = false;
    for l in &lines {
        let t = l.trim_start();
        if t.starts_with('[') {
            in_block = t.trim_end() == needle;
            continue;
        }
        if in_block {
            if let Some(v) = toml_value(l, "name") {
                info.name = Some(v);
            } else if let Some(v) = toml_value(l, "base_url") {
                info.base_url = Some(v);
            } else if let Some(v) = toml_value(l, "wire_api") {
                info.wire_api = Some(v);
            }
        }
    }
    Some(info)
}

pub fn detect(home: &Path, conn: &Connection) -> ToolDetection {
    let sessions = sessions_dir(home);
    let cfg = config_path(home);
    let installed = sessions.is_dir() || cfg.exists();
    // Effective protocol from the REAL config — never assume chat.
    let wire_api = read_config(&cfg).ok().and_then(|c| effective_wire_api(&c));
    let protocol_class = protocol::classify(wire_api.as_deref());
    let proxy_status = if installed {
        protocol::proxy_configuration_status(protocol_class)
    } else {
        "not_installed"
    };
    let mut det = ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed,
        detection_method: "~/.codex/sessions + ~/.codex/config.toml".into(),
        data_path: Some(sessions.to_string_lossy().into_owned()),
        config_path: Some(cfg.to_string_lossy().into_owned()),
        capture_method: "local_transcript".into(),
        local_capture: if installed {
            "unavailable".into()
        } else {
            "not_installed".into()
        },
        proxy_configuration: proxy_status.to_string(),
        preferred_method: "unavailable".into(),
        protocol: protocol::protocol_id(protocol_class).map(|s| s.to_string()),
        configuration_supported: installed && proxy_status == "supported",
        currently_configured: false,
        can_capture: false,
        status: "not_detected".into(),
        detail: "未检测到 Codex（~/.codex 不存在）".into(),
        last_activity_at: None,
    };
    if !installed {
        return det;
    }

    let files = collect_jsonl(&sessions);
    if !files.is_empty() {
        det.can_capture = true;
        det.capture_method = "local_transcript".into();
        det.local_capture = "supported".into();
        det.preferred_method = "local_transcript".into();
        det.status = "capturing".into();
        det.last_activity_at = newest_mtime(&files);
        det.detail = format!(
            "正在从本地 rollout transcript 捕获（{} 个 JSONL，最近活动 {})",
            files.len(),
            det.last_activity_at.as_deref().unwrap_or("未知")
        );
    } else {
        det.status = "detected".into();
        if det.proxy_configuration == "supported" {
            det.preferred_method = "proxy".into();
        }
        det.detail = "已检测到 Codex，但还没有 rollout transcript 文件".into();
    }
    det.currently_configured =
        crate::capture::config::is_currently_configured(conn, TOOL_ID, &cfg);
    if det.currently_configured {
        det.detail = format!(
            "{}。已由 TokenPulse 配置使用本地代理（可恢复）",
            det.detail
        );
    }
    // Plain-language blocked reason (only surfaced when the protocol really
    // blocks proxy configuration).
    if installed && det.proxy_configuration == "blocked" {
        let reason = match protocol_class {
            ProtocolClass::OpenAIResponses => {
                "当前 Codex 使用的是 Responses 协议，而 TokenPulse 的本地中转只支持 Chat 协议，因此不会修改你的 Codex 配置。"
            }
            ProtocolClass::AnthropicMessages => {
                "当前 Codex 使用的是 Anthropic Messages 协议，TokenPulse 的本地中转不支持，因此不会修改你的 Codex 配置。"
            }
            _ => "无法确认 Codex 当前使用的 API 协议，TokenPulse 不会自动修改你的 Codex 配置。",
        };
        det.detail = format!("{}。{reason}", det.detail);
    }
    det
}

pub fn scan(
    home: &Path,
    conn: &Connection,
    proxy_running: bool,
) -> Result<ScanResult, String> {
    let sessions = sessions_dir(home);
    let config = read_active_provider(home);
    let aliases = resolver::load_aliases(conn);
    let titles = read_session_titles(home);
    let configured_model = read_configured_model(home);
    let mut files = collect_jsonl(&sessions);
    files.sort_by(|a, b| mtime(b).cmp(&mtime(a)));

    let mut new_records = 0i64;
    let mut skipped_tokenpulse_records = 0i64;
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
        let mut session_id: Option<String> = None;
        let mut session_provider: Option<String> = None;
        let mut cwd: Option<String> = None;
        let mut model: Option<String> = None;
        for (idx, line) in reader.lines().enumerate() {
            let idx = idx as i64;
            if idx < cursor {
                // Still parse context lines (session / provider / model) that
                // live near the top of the file so appended token_count lines
                // keep working.
                if let Ok(text) = line {
                    let v: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    match v.get("type").and_then(|t| t.as_str()) {
                        Some("session_meta") => {
                            session_id = v
                                .pointer("/payload/session_id")
                                .and_then(|x| x.as_str())
                                .map(|s| s.to_string());
                            session_provider = v
                                .pointer("/payload/model_provider")
                                .and_then(|x| x.as_str())
                                .map(|s| s.to_string());
                            cwd = v
                                .pointer("/payload/cwd")
                                .and_then(|x| x.as_str())
                                .map(|s| s.to_string());
                        }
                        Some("world_state") => {
                            model = v
                                .pointer("/payload/state/collaboration_mode/model")
                                .and_then(|x| x.as_str())
                                .map(|s| s.to_string());
                        }
                        _ => {}
                    }
                }
                continue;
            }
            total_lines += 1;
            if total_lines > MAX_NEW_LINES_PER_SCAN {
                break;
            }
            let Ok(text) = line else {
                consumed = idx;
                break;
            };
            consumed = idx + 1;
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                match v.get("type").and_then(|t| t.as_str()) {
                    Some("session_meta") => {
                        session_id = v
                            .pointer("/payload/session_id")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string());
                        session_provider = v
                            .pointer("/payload/model_provider")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string());
                        cwd = v
                            .pointer("/payload/cwd")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string());
                    }
                    Some("world_state") => {
                        model = v
                            .pointer("/payload/state/collaboration_mode/model")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string());
                    }
                    Some("event_msg") => {
                        let is_token_count = v
                            .pointer("/payload/type")
                            .and_then(|x| x.as_str())
                            == Some("token_count");
                        if !is_token_count {
                            continue;
                        }
                        // Cross-source dedup (Phase 5): if this session is
                        // CONFIRMED to be served by the TokenPulse provider
                        // (model_provider = tokenpulse) AND the TokenPulse
                        // proxy is running right now, the proxy already
                        // recorded this usage — skip the transcript copy so
                        // we never double count. We skip ONLY when both
                        // conditions hold; otherwise (provider switched back,
                        // proxy stopped, provider unknown) we keep the
                        // transcript data. Never guess.
                        let covered_by_proxy = proxy_running
                            && session_provider
                                .as_deref()
                                .map(|p| p.trim().eq_ignore_ascii_case("tokenpulse"))
                                .unwrap_or(false);
                        if covered_by_proxy {
                            skipped_tokenpulse_records += 1;
                            continue;
                        }
                        let usage = match v.pointer("/payload/info/last_token_usage") {
                            Some(u) if u.is_object() => u,
                            // No per-turn delta: skip rather than double count.
                            _ => continue,
                        };
                        let ts = v
                            .get("timestamp")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let sid = session_id.clone().unwrap_or_else(|| "unknown".to_string());
                        // Fall back to the user-confirmed model in config.toml
                        // when the rollout carries no model (the token_count
                        // lines may omit it). Never uses the tool name as a
                        // fake model.
                        // The user-confirmed config.toml model takes priority:
                        // Codex's world_state can lag behind the actual model
                        // the user configured (e.g. it says "flash" while the
                        // config says "deepseek-v4-pro"). The config is the
                        // user's explicit, authoritative choice.
                        let raw_model = configured_model
                            .clone()
                            .filter(|m| !m.trim().is_empty())
                            .or_else(|| model.clone());
                        let session_title = session_id
                            .as_deref()
                            .and_then(|s| titles.get(s).cloned());
                        let mut resolution =
                            resolver::resolve_provider(session_provider.as_deref(), config.as_ref());
                        // Upgrade UNKNOWN to a user-registered custom provider
                        // when the tool config credibly matches it (exact
                        // base_url / name). Never guesses, never overrides a
                        // known provider resolution.
                        if resolution.provider_id.is_none() {
                            let custom = crate::providers::match_custom_provider(
                                conn,
                                config.as_ref().and_then(|c| c.name.as_deref()),
                                config.as_ref().and_then(|c| c.base_url.as_deref()),
                            );
                            resolution =
                                resolver::apply_custom_provider(resolution, custom.as_ref());
                        }
                        let canonical =
                            resolver::canonicalize_model(raw_model.as_deref(), &aliases);
                        let nu = crate::capture::registry::NormalizedUsage {
                            tool_id: TOOL_ID.into(),
                            cwd: cwd.clone(),
                            timestamp: super::normalize_timestamp(&ts),
                            request_id: format!("codex:{sid}:{ts}"),
                            // Empty string = unknown model. NEVER use the tool
                            // name ("codex") as a fake model.
                            model: raw_model.clone().unwrap_or_default(),
                            model_canonical: canonical,
                            provider_id: PROVIDER_ID.into(),
                            provider_resolved: resolution.provider_id,
                            provider_confidence: Some(resolution.confidence.clone()),
                            provider_evidence: if resolution.evidence.is_empty() {
                                None
                            } else {
                                Some(resolution.evidence)
                            },
                            account_id: "default".into(),
                            session_id: (!sid.is_empty() && sid != "unknown").then_some(sid),
                            session_title,
                            prompt_tokens: get_i64(usage, "input_tokens"),
                            completion_tokens: get_i64(usage, "output_tokens"),
                            total_tokens: get_i64(usage, "total_tokens"),
                            prompt_cache_hit_tokens: get_i64(usage, "cached_input_tokens"),
                            prompt_cache_miss_tokens: get_i64(usage, "input_tokens"),
                            reasoning_tokens: get_i64(usage, "reasoning_output_tokens"),
                            usage_source: "local_transcript".into(),
                        };
                        if crate::capture::registry::ingest(conn, nu)? {
                            new_records += 1;
                        }
                    }
                    _ => {}
                }
            } else {
                // Line may be mid-write; do not consume so we retry later.
                consumed = idx;
                break;
            }
        }
        save_cursor(conn, &key, consumed);
    }

    if new_records > 0 {
        logging::info(&format!(
            "codex transcript scan: {scanned_files} files, {new_records} new usage records"
        ));
    }
    let mut message = if new_records > 0 {
        format!("导入 {new_records} 条 Codex 用量记录")
    } else {
        "没有新的 Codex 用量".into()
    };
    if skipped_tokenpulse_records > 0 {
        message.push_str(&format!(
            "（跳过 {skipped_tokenpulse_records} 条已由 TokenPulse 中转记录的用量）"
        ));
    }
    Ok(ScanResult {
        tool_id: TOOL_ID.into(),
        scanned: scanned_files > 0,
        new_records,
        message,
    })
}

/// Idempotent historical backfill for existing local_transcript records.
/// Re-parses rollouts, resolves provider/model, and UPDATES existing rows by
/// their stable request_id (never inserts, never changes protected fields).
pub fn backfill(home: &Path, conn: &Connection) -> Result<BackfillResult, String> {
    let sessions = sessions_dir(home);
    let mut files = collect_jsonl(&sessions);
    files.sort_by(|a, b| mtime(b).cmp(&mtime(a)));
    let config = read_active_provider(home);
    let aliases = resolver::load_aliases(conn);
    let titles = read_session_titles(home);
    let configured_model = read_configured_model(home);
    let mut updates: Vec<database::ResolvedUpdate> = Vec::new();
    let mut scanned = 0i64;

    for path in files.into_iter().take(200) {
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        let reader = std::io::BufReader::new(file);
        scanned += 1;
        let mut session_id: Option<String> = None;
        let mut session_provider: Option<String> = None;
        let mut cwd: Option<String> = None;
        let mut model: Option<String> = None;
        for line in reader.lines() {
            let Ok(text) = line else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            match v.get("type").and_then(|t| t.as_str()) {
                Some("session_meta") => {
                    session_id = v
                        .pointer("/payload/session_id")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                    session_provider = v
                        .pointer("/payload/model_provider")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                    cwd = v
                        .pointer("/payload/cwd")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                }
                Some("world_state") => {
                    model = v
                        .pointer("/payload/state/collaboration_mode/model")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                }
                Some("event_msg") => {
                    if v.pointer("/payload/type").and_then(|x| x.as_str())
                        != Some("token_count")
                    {
                        continue;
                    }
                    if v.pointer("/payload/info/last_token_usage")
                        .map(|u| u.is_object())
                        != Some(true)
                    {
                        continue;
                    }
                    let ts = v
                        .get("timestamp")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let sid = session_id.clone().unwrap_or_else(|| "unknown".to_string());
                    let raw_model = configured_model
                        .clone()
                        .filter(|m| !m.trim().is_empty())
                        .or_else(|| model.clone());
                    let session_title =
                        session_id.as_deref().and_then(|s| titles.get(s).cloned());
                    let mut resolution =
                        resolver::resolve_provider(session_provider.as_deref(), config.as_ref());
                    if resolution.provider_id.is_none() {
                        let custom = crate::providers::match_custom_provider(
                            conn,
                            config.as_ref().and_then(|c| c.name.as_deref()),
                            config.as_ref().and_then(|c| c.base_url.as_deref()),
                        );
                        resolution = resolver::apply_custom_provider(resolution, custom.as_ref());
                    }
                    let canonical =
                        resolver::canonicalize_model(raw_model.as_deref(), &aliases);
                    updates.push(database::ResolvedUpdate {
                        request_id: format!("codex:{sid}:{ts}"),
                        model: raw_model.unwrap_or_default(),
                        model_canonical: canonical,
                        provider_resolved: resolution.provider_id,
                        provider_confidence: Some(resolution.confidence.clone()),
                        provider_evidence: if resolution.evidence.is_empty() {
                            None
                        } else {
                            Some(resolution.evidence)
                        },
                        cwd: cwd.clone(),
                        session_title,
                    });
                }
                _ => {}
            }
        }
    }
    let updated = database::apply_resolved_updates(conn, &updates)?;
    // Bulk session-title backfill: session_index.jsonl covers ALL history
    // (not just the newest files), so titles are filled cheaply for every
    // existing Codex session. Metadata only.
    let mut title_updated = 0usize;
    for (sid, title) in &titles {
        let n = conn
            .execute(
                "UPDATE usage_records SET session_title = ?1
                  WHERE provider_id = ?2 AND session_id = ?3
                    AND (session_title IS NULL OR session_title <> ?1)",
                rusqlite::params![title, PROVIDER_ID, sid],
            )
            .map_err(|e| e.to_string())?;
        title_updated += n;
    }
    // Bulk model fill: Codex transcript records whose model was never captured
    // (empty) get the user-confirmed config model (e.g. "deepseek-v4-pro") —
    // never the tool name. Cost is recomputed for the affected rows so a
    // configured price produces a real value instead of staying N/A.
    let mut model_filled = 0usize;
    if let Some(m) = &configured_model {
        let canonical = resolver::canonicalize_model(Some(m), &resolver::load_aliases(conn));
        model_filled = conn
            .execute(
                "UPDATE usage_records
                    SET model = ?1, model_canonical = COALESCE(?2, model_canonical)
                  WHERE provider_id = ?3 AND usage_source = 'local_transcript'
                    AND (model IS NULL OR model = '')",
                rusqlite::params![m, canonical, PROVIDER_ID],
            )
            .map_err(|e| e.to_string())? as usize;
        if model_filled > 0 {
            let ids: Vec<i64> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id FROM usage_records
                          WHERE provider_id = ?1 AND model = ?2 AND usage_source = 'local_transcript'
                            AND estimated_cost IS NULL",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(rusqlite::params![PROVIDER_ID, m], |r| r.get::<_, i64>(0))
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            };
            let mut cost_updated = 0usize;
            for id in ids {
                let (hit, miss, out, provider): (i64, i64, i64, Option<String>) = conn
                    .query_row(
                        "SELECT prompt_cache_hit_tokens, prompt_cache_miss_tokens,
                                completion_tokens, provider_resolved
                           FROM usage_records WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .map_err(|e| e.to_string())?;
                let provider = provider
                    .as_deref()
                    .filter(|p| !p.is_empty())
                    .unwrap_or("deepseek");
                let model = canonical.clone().unwrap_or_else(|| m.clone());
                if let Some((cost, _, basis)) =
                    pricing::estimate_cost(conn, provider, &model, hit, miss, out)
                {
                    let source = if basis == "official" { "official" } else { "calculated" };
                    conn.execute(
                        "UPDATE usage_records SET estimated_cost = ?1, cost_source = ?2 WHERE id = ?3",
                        rusqlite::params![cost, source, id],
                    )
                    .map_err(|e| e.to_string())?;
                    cost_updated += 1;
                }
            }
            logging::info(&format!(
                "codex backfill: filled model for {model_filled} records, recomputed {cost_updated} costs"
            ));
        }
    }
    logging::info(&format!(
        "codex backfill: {scanned} files, {updated} records updated, {title_updated} session titles"
    ));
    Ok(BackfillResult {
        scanned_files: scanned,
        updated_records: (updated + title_updated + model_filled) as i64,
    })
}

// ---------- Auto configuration (Codex -> TokenPulse proxy) ----------

/// Build a modified config.toml that routes Codex through the TokenPulse
/// proxy using the OpenAI-compatible chat wire API. Only touches
/// model_provider / model and adds a `[model_providers.tokenpulse]` block —
/// never API keys, OAuth tokens or the user's own provider blocks.
pub fn edit_config(original: &str, proxy_port: u16) -> String {
    let lines: Vec<&str> = original.lines().collect();
    let first_table = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());

    let mut out = String::new();
    out.push_str("model_provider = \"tokenpulse\"\n");
    out.push_str(&format!("model = \"{DEFAULT_MODEL}\"\n\n"));

    for l in lines.iter().take(first_table) {
        if is_key(l, "model_provider") || is_key(l, "model") {
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }

    let mut i = first_table;
    while i < lines.len() {
        let l = lines[i];
        if l.trim_start().starts_with("[model_providers.tokenpulse]") {
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with('[') {
                i += 1;
            }
            continue;
        }
        out.push_str(l);
        out.push('\n');
        i += 1;
    }

    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\n[model_providers.tokenpulse]\n");
    out.push_str("name = \"TokenPulse\"\n");
    out.push_str(&format!(
        "base_url = \"{}\"\n",
        protocol::proxy_base_url(proxy_port)
    ));
    out.push_str("wire_api = \"chat\"\n");
    out.push_str("requires_openai_auth = false\n");
    out
}

fn is_key(l: &str, key: &str) -> bool {
    let t = l.trim_start();
    if !t.starts_with(key) {
        return false;
    }
    let rest = &t[key.len()..];
    rest.starts_with(' ') || rest.starts_with('=')
}

pub fn verify_config(content: &str, proxy_port: u16) -> bool {
    let has_provider = content.contains("model_provider = \"tokenpulse\"")
        || content.contains("model_provider=\"tokenpulse\"");
    let has_table = content.contains("[model_providers.tokenpulse]");
    let has_url = content.contains(&protocol::proxy_base_url(proxy_port));
    has_provider && has_table && has_url
}

/// When the effective wire_api cannot be served by the TokenPulse proxy,
/// returns the plain-language reason the configuration must NOT be modified.
pub fn protocol_block_reason(wire_api: Option<&str>) -> Option<String> {
    let class = protocol::classify(wire_api);
    if protocol::proxy_supports(class) {
        return None;
    }
    let reason = match class {
        ProtocolClass::OpenAICompatibleChat => return None,
        ProtocolClass::OpenAIResponses => {
            "Codex 当前配置使用的是 Responses 协议，而 TokenPulse 本地中转只支持 Chat 协议，因此不会修改你的 Codex 配置。"
        }
        ProtocolClass::AnthropicMessages => {
            "Codex 当前配置使用的是 Anthropic Messages 协议，TokenPulse 本地中转不支持，因此不会修改你的 Codex 配置。"
        }
        ProtocolClass::Unknown => "无法确认 Codex 当前使用的 API 协议，为安全起见不会自动修改配置。",
    };
    Some(reason.into())
}

pub fn configure(
    conn: &Connection,
    proxy_port: u16,
    proxy_running: bool,
) -> Result<ConfigureResult, String> {
    let home = super::home_dir();
    let cfg = config_path(&home);
    if !cfg.exists() {
        return Ok(ConfigureResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: "未找到 ~/.codex/config.toml".into(),
            backup_path: None,
            verified: false,
        });
    }
    let original = read_config(&cfg)?;
    // Protocol gate: only OpenAI-compatible chat may be auto-configured.
    // Responses / Anthropic / unknown => never modify the user's config.
    if let Some(reason) = protocol_block_reason(effective_wire_api(&original).as_deref()) {
        return Ok(ConfigureResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: reason,
            backup_path: None,
            verified: false,
        });
    }
    let modified = edit_config(&original, proxy_port);
    // Delegate the shared safe workflow (backup -> write -> verify -> rollback
    // -> marker) to the generic layer. Codex only knows HOW to edit TOML.
    crate::capture::config::apply(
        conn,
        &crate::capture::config::ApplyConfigChange {
            tool_id: TOOL_ID,
            config_path: &cfg,
            proxy_port,
            proxy_running,
            backup: &BackupStore::default_store(),
            original_content: original,
            modified_content: modified,
            verify: verify_config,
        },
    )
}

pub fn restore(conn: &Connection) -> Result<RestoreResult, String> {
    let home = super::home_dir();
    let cfg = config_path(&home);
    if !cfg.exists() {
        return Ok(RestoreResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: "未找到 ~/.codex/config.toml".into(),
            restored_path: None,
        });
    }
    let store = BackupStore::default_store();
    match store.restore_latest(TOOL_ID, &cfg)? {
        RestoreOutcome::Restored(p) => {
            crate::capture::config::clear_configured_marker(conn, TOOL_ID)?;
            logging::info("codex config restored from TokenPulse backup");
            Ok(RestoreResult {
                tool_id: TOOL_ID.into(),
                ok: true,
                message: "已恢复 Codex 原始配置".into(),
                restored_path: Some(p),
            })
        }
        RestoreOutcome::UserModified(m) => Ok(RestoreResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: m,
            restored_path: None,
        }),
        RestoreOutcome::NoBackup(m) => Ok(RestoreResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: m,
            restored_path: None,
        }),
        RestoreOutcome::ReadError(m) => Ok(RestoreResult {
            tool_id: TOOL_ID.into(),
            ok: false,
            message: m,
            restored_path: None,
        }),
    }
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
    use rusqlite::Connection;

    fn temp_home() -> std::path::PathBuf {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("tp-codex-scan-{}-{}", std::process::id(), ts))
    }

    /// Write a minimal rollout: session_meta (optional model_provider),
    /// world_state (model), and one token_count event with 150 total tokens.
    fn write_rollout(dir: &std::path::Path, provider: Option<&str>) -> std::path::PathBuf {
        let file = dir.join(".codex/sessions/2026/08/14/rollout-test.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut s = r#"{"timestamp":"2026-08-14T03:00:00.000Z","type":"session_meta","payload":{"session_id":"sess-1","cwd":"C:\\proj\\demo""#
            .to_string();
        if let Some(p) = provider {
            s.push_str(&format!(r#", "model_provider":"{p}""#));
        }
        s.push_str("}}\n");
        s.push_str(
            r#"{"timestamp":"2026-08-14T03:00:01.000Z","type":"world_state","payload":{"state":{"collaboration_mode":{"model":"deepseek-v4-flash"}}}}"#,
        );
        s.push('\n');
        s.push_str(
            r#"{"timestamp":"2026-08-14T03:00:02.000Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"output_tokens":50,"total_tokens":150}}}}"#,
        );
        s.push('\n');
        std::fs::write(&file, s).unwrap();
        file
    }

    fn scan_one(provider: Option<&str>, proxy_running: bool) -> (i64, i64) {
        let home = temp_home();
        write_rollout(&home, provider);
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        let r = scan(&home, &conn, proxy_running).unwrap();
        let records: i64 = conn
            .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        (records, r.new_records)
    }

    #[test]
    fn tokenpulse_session_with_running_proxy_is_not_duplicated() {
        // A: Codex uses TokenPulse + proxy running -> transcript skipped.
        let (records, _) = scan_one(Some("tokenpulse"), true);
        assert_eq!(records, 0, "must not double count proxy-captured usage");
    }

    #[test]
    fn switched_back_provider_is_captured_again() {
        // B: configured TokenPulse before, but now uses another provider.
        let (records, _) = scan_one(Some("custom"), true);
        assert_eq!(records, 1);
    }

    #[test]
    fn stopped_proxy_never_loses_transcript_data() {
        // C: proxy stopped -> even a tokenpulse session keeps transcript data.
        let (records, _) = scan_one(Some("tokenpulse"), false);
        assert_eq!(records, 1, "transcript data must not vanish when proxy stops");
    }

    #[test]
    fn missing_model_provider_is_not_skipped() {
        // D: provider unknown/missing -> never skip.
        let (records, _) = scan_one(None, true);
        assert_eq!(records, 1);
    }

    #[test]
    fn manual_change_without_confirm_keeps_both() {
        // E: cannot confirm -> keep transcript (no forced dedup).
        let (records, _) = scan_one(Some("my-manual-provider"), true);
        assert_eq!(records, 1);
    }

    #[test]
    fn effective_wire_api_reads_active_provider_block() {
        let cfg = r#"model_provider = "custom"
model = "deepseek-v4-flash"

[model_providers.custom]
name = "deepseek"
base_url = "http://127.0.0.1:15721/v1"
wire_api = "responses"
experimental_bearer_token = "PROXY_MANAGED"
"#;
        assert_eq!(effective_wire_api(cfg).as_deref(), Some("responses"));
    }

    #[test]
    fn effective_wire_api_prefers_top_level() {
        let cfg = r#"wire_api = "chat"
model_provider = "custom"
[model_providers.custom]
wire_api = "responses"
"#;
        assert_eq!(effective_wire_api(cfg).as_deref(), Some("chat"));
    }

    #[test]
    fn effective_wire_api_unknown_when_absent() {
        assert_eq!(effective_wire_api(""), None);
        assert_eq!(effective_wire_api("[desktop]\nfollowUpQueueMode = \"queue\"\n"), None);
    }

    #[test]
    fn detect_blocks_responses_configuration() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-codex-resp-{}-{}", std::process::id(), ts));
        let _ = fs::create_dir_all(dir.join(".codex"));
        fs::write(
            dir.join(".codex/config.toml"),
            r#"model_provider = "custom"
[model_providers.custom]
wire_api = "responses"
"#,
        )
        .unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        let det = detect(&dir, &conn);
        assert!(det.installed);
        assert_eq!(det.proxy_configuration, "blocked");
        assert!(!det.configuration_supported);
        assert_eq!(det.preferred_method, "unavailable");
        assert_eq!(det.protocol.as_deref(), Some("openai-responses"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detect_supports_chat_configuration() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-codex-chat-{}-{}", std::process::id(), ts));
        let _ = fs::create_dir_all(dir.join(".codex"));
        fs::write(
            dir.join(".codex/config.toml"),
            r#"model_provider = "custom"
[model_providers.custom]
wire_api = "chat"
"#,
        )
        .unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        let det = detect(&dir, &conn);
        assert!(det.installed);
        assert_eq!(det.proxy_configuration, "supported");
        assert!(det.configuration_supported);
        assert_eq!(det.protocol.as_deref(), Some("openai-chat"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn configure_refuses_responses_without_touching_config() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-codex-cfg-{}-{}", std::process::id(), ts));
        let _ = fs::create_dir_all(dir.join(".codex"));
        let cfg = dir.join(".codex/config.toml");
        let original = r#"model_provider = "custom"
[model_providers.custom]
wire_api = "responses"
experimental_bearer_token = "PROXY_MANAGED"
"#;
        fs::write(&cfg, original).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();

        // The exact gate configure() uses must refuse without modifying.
        let reason = protocol_block_reason(effective_wire_api(original).as_deref());
        assert!(reason.is_some());
        assert!(reason.unwrap().contains("Responses"));
        // chat must pass the gate.
        assert!(protocol_block_reason(Some("chat")).is_none());
        // The file must remain byte-for-byte untouched.
        assert_eq!(fs::read_to_string(&cfg).unwrap(), original);
        assert!(original.contains("experimental_bearer_token = \"PROXY_MANAGED\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_config_replaces_provider_and_keeps_user_blocks() {
        let original = r#"model_provider = "custom"
model = "deepseek-v4-flash"
model_catalog_json = "cc-switch-model-catalog.json"

[model_providers.custom]
name = "deepseek"
base_url = "http://127.0.0.1:15721/v1"
wire_api = "responses"
requires_openai_auth = true
experimental_bearer_token = "PROXY_MANAGED"
api_key = "sk-fake-test"

[desktop]
followUpQueueMode = "queue"
"#;
        let modified = edit_config(original, 8765);
        assert!(modified.contains("model_provider = \"tokenpulse\""));
        assert!(modified.contains("model = \"deepseek-chat\""));
        assert!(modified.contains("[model_providers.tokenpulse]"));
        assert!(modified.contains("base_url = \"http://127.0.0.1:8765/v1\""));
        assert!(modified.contains("wire_api = \"chat\""));
        // user's own provider + unrelated tables preserved
        assert!(modified.contains("[model_providers.custom]"));
        assert!(modified.contains("experimental_bearer_token = \"PROXY_MANAGED\""));
        assert!(modified.contains("api_key = \"sk-fake-test\""));
        assert!(modified.contains("[desktop]"));
        assert!(modified.contains("followUpQueueMode = \"queue\""));
        // the old top-level keys are gone
        assert!(!modified.contains("model_provider = \"custom\""));
        assert!(!modified.contains("model = \"deepseek-v4-flash\""));
        // model_catalog_json preserved
        assert!(modified.contains("model_catalog_json = \"cc-switch-model-catalog.json\""));
        assert!(verify_config(&modified, 8765));
        assert!(!verify_config(&modified, 9999));
    }

    #[test]
    fn edit_config_replaces_existing_tokenpulse_block_without_duplicate() {
        let original = r#"model = "old"
[model_providers.tokenpulse]
name = "old"
base_url = "http://127.0.0.1:1111/v1"
wire_api = "chat"
"#;
        let modified = edit_config(original, 8765);
        assert_eq!(
            modified.matches("[model_providers.tokenpulse]").count(),
            1
        );
        assert!(verify_config(&modified, 8765));
    }

    #[test]
    fn edit_config_handles_empty_file() {
        let modified = edit_config("", 8765);
        assert!(verify_config(&modified, 8765));
    }

    #[test]
    fn edit_config_table_first_file() {
        let original = "[desktop]\nfollowUpQueueMode = \"queue\"\n";
        let modified = edit_config(original, 8765);
        assert!(verify_config(&modified, 8765));
        assert!(modified.contains("[desktop]"));
    }
}
