//! Tool detection orchestration.

use rusqlite::Connection;

use super::models::{CaptureStatusReport, ToolDetection};
use super::registry;

/// Detect all supported AI tools on this machine.
pub fn detect_all(conn: &Connection) -> Result<Vec<ToolDetection>, String> {
    let home = super::tools::home_dir();
    Ok(registry::TOOLS
        .iter()
        .map(|t| t.detect(&home, conn))
        .collect())
}

/// Aggregate status. `automatic` = TokenPulse can capture usage right now via
/// the local proxy and/or local transcripts, without any user action.
pub fn get_capture_status(
    conn: &Connection,
    proxy_running: bool,
) -> Result<CaptureStatusReport, String> {
    let tools = detect_all(conn)?;
    let any_local_capture = tools.iter().any(|t| t.can_capture);
    Ok(CaptureStatusReport {
        automatic: proxy_running || any_local_capture,
        tools,
    })
}
