//! Per-tool detection / transcript scanning / auto-configuration.

pub mod claude_code;
pub mod codex;
pub mod cursor;
pub mod gemini_cli;
pub mod generic_openai;
pub mod opencode;

use std::path::Path;

use rusqlite::Connection;

use crate::models::UsageRecordInput;

/// Resolve the user home directory. `dirs::home_dir()` can return None in
/// odd environments (e.g. sandboxed test processes); fall back to the
/// standard HOME / USERPROFILE environment variables.
pub fn home_dir() -> std::path::PathBuf {
    dirs::home_dir()
        .or_else(|| std::env::var_os("USERPROFILE").map(std::path::PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
        .unwrap_or_default()
}

/// Insert a transcript record only when it does not already exist.
/// Dedup key: (usage_source = local_transcript, request_id).
/// Returns true when a new record was inserted.
pub fn insert_transcript_record(conn: &Connection, rec: &UsageRecordInput) -> Result<bool, String> {
    // Every transcript insert now flows through the unified ingest pipeline
    // (dedup → model canonicalize → pricing → usage_records).
    let nu = crate::capture::registry::NormalizedUsage {
        tool_id: "transcript".into(),
        cwd: rec.cwd.clone(),
        timestamp: rec.timestamp.clone(),
        request_id: rec.request_id.clone(),
        model: rec.model.clone(),
        model_canonical: rec.model_canonical.clone(),
        provider_id: rec.provider_id.clone(),
        provider_resolved: rec.provider_resolved.clone(),
        provider_confidence: rec.provider_confidence.clone(),
        provider_evidence: rec.provider_evidence.clone(),
        account_id: rec.account_id.clone(),
        session_id: rec.session_id.clone(),
        session_title: rec.session_title.clone(),
        prompt_tokens: rec.prompt_tokens,
        completion_tokens: rec.completion_tokens,
        total_tokens: rec.total_tokens,
        prompt_cache_hit_tokens: rec.prompt_cache_hit_tokens,
        prompt_cache_miss_tokens: rec.prompt_cache_miss_tokens,
        reasoning_tokens: rec.reasoning_tokens,
        usage_source: rec.usage_source.clone(),
    };
    crate::capture::registry::ingest(conn, nu)
}

/// Per-file incremental cursor (number of fully-consumed lines).
pub fn load_cursor(conn: &Connection, key: &str) -> i64 {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        [key],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
}

pub fn save_cursor(conn: &Connection, key: &str, value: i64) {
    let _ = conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![key, value.to_string()],
    );
}

/// Stable per-file cursor key: `capture_cursor_<tool>_<hash-of-path>`.
pub fn cursor_key(tool_id: &str, path: &Path) -> String {
    let h = crate::capture::backup::file_hash(path.to_string_lossy().as_bytes());
    format!("capture_cursor_{tool_id}_{h:016x}")
}

/// Convert an RFC3339/UTC timestamp to local "YYYY-MM-DDTHH:MM:SS" (the DB
/// format). Returns None when the string is not parseable.
pub fn normalize_timestamp(ts: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(ts).ok()?;
    Some(
        t.with_timezone(&chrono::Local)
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string(),
    )
}

pub fn get_i64(v: &serde_json::Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_timestamp_handles_utc_z() {
        assert_eq!(
            normalize_timestamp("2026-08-14T03:33:22.869Z").is_some(),
            true
        );
        assert_eq!(normalize_timestamp("not-a-date"), None);
    }

    #[test]
    fn cursor_key_is_stable() {
        let p = Path::new("C:\\Users\\me\\.codex\\sessions\\x.jsonl");
        assert_eq!(cursor_key("codex", p), cursor_key("codex", p));
        assert_ne!(cursor_key("codex", p), cursor_key("claude_code", p));
    }
}
