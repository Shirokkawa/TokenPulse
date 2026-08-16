//! Data shapes crossing the IPC boundary for the Capture Manager.

use serde::{Deserialize, Serialize};

/// Detection result for one installed AI tool.
///
/// `capture_method` mirrors the `usage_source` vocabulary:
///   local_transcript | local_proxy | manual | unsupported
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDetection {
    pub tool_id: String,
    pub display_name: String,
    pub installed: bool,
    pub detection_method: String,
    pub data_path: Option<String>,
    pub config_path: Option<String>,
    pub capture_method: String,
    /// Unified capability: local_capture.
    /// Values: supported | unavailable | unverified | not_installed
    #[serde(default = "default_unavailable")]
    pub local_capture: String,
    /// Unified capability: proxy_configuration.
    /// Values: supported | blocked | manual | unverified | not_installed
    #[serde(default = "default_unavailable")]
    pub proxy_configuration: String,
    /// Preferred capture method.
    /// Values: local_transcript | proxy | manual | unavailable
    #[serde(default = "default_unavailable")]
    pub preferred_method: String,
    /// Detected API protocol (for Advanced/Details, never shown as jargon to
    /// normal users). e.g. openai-chat | openai-responses | anthropic-messages
    #[serde(default)]
    pub protocol: Option<String>,
    /// True only when the four capability checks pass (see §27):
    /// config source, proxy protocol compatibility, routing, usage capture.
    pub configuration_supported: bool,
    /// True when TokenPulse previously modified this tool's config and the
    /// current file still matches what TokenPulse wrote.
    pub currently_configured: bool,
    /// True when TokenPulse can capture this tool's usage right now.
    pub can_capture: bool,
    /// Short machine status: not_detected | detected | capturing | blocked.
    pub status: String,
    /// Human-readable one-liner shown in Settings.
    pub detail: String,
    pub last_activity_at: Option<String>,
}

fn default_unavailable() -> String {
    "unavailable".into()
}

/// Aggregate status for the Settings "Usage Tracking" area.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureStatusReport {
    pub automatic: bool,
    pub tools: Vec<ToolDetection>,
}

/// Result of a one-shot transcript scan for a single tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub tool_id: String,
    pub scanned: bool,
    pub new_records: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigureResult {
    pub tool_id: String,
    pub ok: bool,
    pub message: String,
    pub backup_path: Option<String>,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreResult {
    pub tool_id: String,
    pub ok: bool,
    pub message: String,
    pub restored_path: Option<String>,
}
