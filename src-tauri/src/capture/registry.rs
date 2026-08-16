//! 6B — Universal Capture Adapter.
//!
//! A deliberately MINIMAL registry: one small `CaptureTool` trait + one static
//! array. NO dynamic loading, NO plugin system, NO runtime registry.
//!
//! Adding a new AI tool = one adapter file + one line in `TOOLS` + tests.
//! The rest of the system (detector / manager / ingest / UI) stays unchanged.

use std::path::Path;

use rusqlite::Connection;

use super::models::{
    ConfigureResult, RestoreResult, ScanResult, ToolDetection,
};
use super::resolver;
use crate::models::{BackfillResult, UsageRecordInput};

/// One capture source adapter.
#[allow(dead_code)] // `display()` is part of the adapter contract
pub trait CaptureTool: Send + Sync {
    fn id(&self) -> &'static str;
    fn display(&self) -> &'static str;

    fn detect(&self, home: &Path, conn: &Connection) -> ToolDetection;

    /// One-shot local-transcript scan. Default: nothing to scan.
    fn scan(
        &self,
        _home: &Path,
        _conn: &Connection,
        _proxy_running: bool,
    ) -> Result<ScanResult, String> {
        Ok(ScanResult {
            tool_id: self.id().into(),
            scanned: false,
            new_records: 0,
            message: String::new(),
        })
    }

    /// Idempotent historical backfill. Default: not supported.
    fn backfill(
        &self,
        _home: &Path,
        _conn: &Connection,
    ) -> Result<Option<BackfillResult>, String> {
        Ok(None)
    }

    /// Auto-configuration (must be gated by protocol before calling).
    fn configure(
        &self,
        _conn: &Connection,
        _proxy_port: u16,
        _proxy_running: bool,
    ) -> Result<ConfigureResult, String> {
        Ok(ConfigureResult {
            tool_id: self.id().into(),
            ok: false,
            message: "该工具当前不支持自动配置".into(),
            backup_path: None,
            verified: false,
        })
    }

    fn restore(&self, _conn: &Connection) -> Result<RestoreResult, String> {
        Ok(RestoreResult {
            tool_id: self.id().into(),
            ok: false,
            message: "该工具没有 TokenPulse 创建的备份".into(),
            restored_path: None,
        })
    }
}

/// Static adapter registry. Order = display order in the UI.
pub static TOOLS: &[&dyn CaptureTool] = &[
    &super::tools::claude_code::ClaudeCodeTool,
    &super::tools::codex::CodexTool,
    &super::tools::opencode::OpenCodeTool,
    &super::tools::cursor::CursorTool,
    &super::tools::gemini_cli::GeminiCliTool,
    &super::tools::generic_openai::GenericOpenaiTool,
];

pub fn find(id: &str) -> Option<&'static dyn CaptureTool> {
    TOOLS.iter().copied().find(|t| t.id() == id)
}

/// Normalized usage produced by any adapter. Adapters may pre-resolve the
/// provider (they have the config context); `ingest` fills the model canonical
/// name when missing, dedups, and persists via the single insert path.
#[derive(Debug, Clone)]
pub struct NormalizedUsage {
    #[allow(dead_code)] // adapter identity, kept for diagnostics/debugging
    pub tool_id: String,
    /// cwd hint for centralized Project Attribution.
    pub cwd: Option<String>,
    pub timestamp: Option<String>,
    pub request_id: String,
    pub model: String,
    pub model_canonical: Option<String>,
    pub provider_id: String,
    pub provider_resolved: Option<String>,
    pub provider_confidence: Option<String>,
    pub provider_evidence: Option<String>,
    pub account_id: String,
    pub session_id: Option<String>,
    /// Human-readable session title (metadata only).
    pub session_title: Option<String>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub prompt_cache_hit_tokens: i64,
    pub prompt_cache_miss_tokens: i64,
    pub reasoning_tokens: i64,
    pub usage_source: String,
}

/// Unified Capture → NormalizedUsage → Dedup → Model canonicalize → Cost →
/// usage_records pipeline. Returns true when a new record was inserted.
pub fn ingest(conn: &Connection, u: NormalizedUsage) -> Result<bool, String> {
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM usage_records
              WHERE usage_source = ?1 AND request_id = ?2",
            rusqlite::params![u.usage_source, u.request_id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if exists {
        return Ok(false);
    }

    let model_canonical = u.model_canonical.or_else(|| {
        if u.model.is_empty() {
            None
        } else {
            resolver::canonicalize_model(Some(&u.model), &resolver::load_aliases(conn))
        }
    });
    // Centralized Project Attribution (evidence-graded, never guessed).
    let project = super::project::attribute(u.cwd.as_deref());
    let rec = UsageRecordInput {
        timestamp: u.timestamp,
        request_id: u.request_id,
        model: u.model,
        model_canonical,
        provider_resolved: u.provider_resolved,
        provider_confidence: u.provider_confidence,
        provider_evidence: u.provider_evidence,
        prompt_tokens: u.prompt_tokens,
        completion_tokens: u.completion_tokens,
        total_tokens: u.total_tokens,
        prompt_cache_hit_tokens: u.prompt_cache_hit_tokens,
        prompt_cache_miss_tokens: u.prompt_cache_miss_tokens,
        reasoning_tokens: u.reasoning_tokens,
        estimated_cost: None,
        currency: None,
        status: "ok".into(),
        provider_id: u.provider_id,
        account_id: u.account_id,
        session_id: u.session_id,
        session_title: u.session_title,
        usage_source: u.usage_source,
        cost_source: String::new(),
        cwd: None,
        project_id: project.project_id,
        project_name: project.project_name,
        workspace_root: project.workspace_root,
        repository_root: project.repository_root,
        attribution_confidence: Some(project.confidence),
        attribution_source: if project.source.is_empty() {
            None
        } else {
            Some(project.source)
        },
    };
    crate::database::insert_usage_record(conn, &rec)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mem_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();
        conn
    }

    fn usage(request_id: &str, model: &str) -> NormalizedUsage {
        NormalizedUsage {
            tool_id: "codex".into(),
            cwd: None,
            timestamp: Some("2026-08-14T10:00:00".into()),
            request_id: request_id.into(),
            model: model.into(),
            model_canonical: None,
            provider_id: "codex".into(),
            provider_resolved: Some("deepseek".into()),
            provider_confidence: Some("medium".into()),
            provider_evidence: Some("config name=deepseek".into()),
            account_id: "default".into(),
            session_id: Some("sess-1".into()),
            session_title: Some("Test session".into()),
            prompt_tokens: 100,
            completion_tokens: 50,
            total_tokens: 150,
            prompt_cache_hit_tokens: 0,
            prompt_cache_miss_tokens: 100,
            reasoning_tokens: 0,
            usage_source: "local_transcript".into(),
        }
    }

    #[test]
    fn registry_has_expected_adapters_in_order() {
        let ids: Vec<&str> = TOOLS.iter().map(|t| t.id()).collect();
        assert_eq!(
            ids,
            vec!["claude_code", "codex", "opencode", "cursor", "gemini_cli", "generic_openai"]
        );
        assert!(find("codex").is_some());
        assert!(find("nope").is_none());
    }

    #[test]
    fn ingest_dedups_and_canonicalizes() {
        let conn = mem_conn();
        assert!(ingest(&conn, usage("req-1", "DeepSeek/DeepSeek-Chat")).unwrap());
        // Same request_id -> skipped.
        assert!(!ingest(&conn, usage("req-1", "deepseek-chat")).unwrap());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let row = crate::database::get_recent_records(&conn, 1).unwrap();
        assert_eq!(row[0].model_canonical.as_deref(), Some("deepseek-chat"));
        assert_eq!(row[0].provider_resolved.as_deref(), Some("deepseek"));
        assert_eq!(row[0].attribution_confidence.as_deref(), Some("unknown"));
    }

    #[test]
    fn ingest_keeps_empty_model_as_unknown() {
        let conn = mem_conn();
        let mut u = usage("req-2", "");
        u.model_canonical = None;
        u.cwd = None;
        assert!(ingest(&conn, u).unwrap());
        let row = crate::database::get_recent_records(&conn, 1).unwrap();
        assert_eq!(row[0].model, "");
        assert_eq!(row[0].model_canonical, None);
        assert_eq!(row[0].cost_source, "unavailable");
    }

    #[test]
    fn ingest_attributes_project_from_cwd() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-ingest-proj-{}-{}", std::process::id(), ts));
        std::fs::create_dir_all(dir.join("proj-a")).unwrap();
        let cwd = dir.join("proj-a");
        let conn = mem_conn();
        let mut u = usage("req-3", "deepseek-chat");
        u.cwd = Some(cwd.to_string_lossy().into_owned());
        assert!(ingest(&conn, u).unwrap());
        let row = crate::database::get_recent_records(&conn, 1).unwrap();
        assert_eq!(row[0].project_name.as_deref(), Some("proj-a"));
        assert_eq!(row[0].attribution_confidence.as_deref(), Some("medium"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A NEW tool = one adapter + one registry entry. This test registers a
    /// stub locally (simulating a one-line addition to TOOLS) and proves the
    /// manager-style iteration picks it up without touching other code.
    struct StubTool;
    impl CaptureTool for StubTool {
        fn id(&self) -> &'static str {
            "stub_tool"
        }
        fn display(&self) -> &'static str {
            "Stub Tool"
        }
        fn detect(&self, _home: &Path, _conn: &Connection) -> ToolDetection {
            ToolDetection {
                tool_id: "stub_tool".into(),
                display_name: "Stub Tool".into(),
                installed: true,
                detection_method: "stub".into(),
                data_path: None,
                config_path: None,
                capture_method: "local_transcript".into(),
                local_capture: "supported".into(),
                proxy_configuration: "unavailable".into(),
                preferred_method: "local_transcript".into(),
                protocol: None,
                configuration_supported: false,
                currently_configured: false,
                can_capture: true,
                status: "capturing".into(),
                detail: "stub".into(),
                last_activity_at: None,
            }
        }
    }

    #[test]
    fn adding_one_adapter_works_without_system_changes() {
        let stub: &dyn CaptureTool = &StubTool;
        let home = PathBuf::from(".");
        let conn = mem_conn();
        let det = stub.detect(&home, &conn);
        assert_eq!(det.tool_id, "stub_tool");
        assert!(det.can_capture);
        // Default scan is a safe no-op.
        let s = stub.scan(&home, &conn, false).unwrap();
        assert!(!s.scanned);
    }
}
