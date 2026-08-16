//! Generic OpenAI-compatible Chat fallback entry.
//!
//! This is NOT a product adapter. It is the "Manual Fallback" layer for any
//! tool that speaks OpenAI-compatible chat/completions but whose config file
//! TokenPulse does not (or cannot yet) safely auto-edit.
//!
//! It always offers the TokenPulse proxy address for manual setup (Copy
//! address) and never touches any file.

use rusqlite::Connection;

use crate::capture::models::ToolDetection;
use crate::capture::registry::CaptureTool;

pub const TOOL_ID: &str = "generic_openai";
pub const DISPLAY_NAME: &str = "Generic OpenAI-compatible";

pub struct GenericOpenaiTool;

impl CaptureTool for GenericOpenaiTool {
    fn id(&self) -> &'static str {
        TOOL_ID
    }
    fn display(&self) -> &'static str {
        DISPLAY_NAME
    }
    fn detect(&self, home: &std::path::Path, conn: &Connection) -> ToolDetection {
        detect(home, conn)
    }
}

pub fn detect(_home: &std::path::Path, _conn: &Connection) -> ToolDetection {
    ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed: true,
        detection_method: "manual fallback (no file touched)".into(),
        data_path: None,
        config_path: None,
        capture_method: "manual".into(),
        local_capture: "unavailable".into(),
        proxy_configuration: "manual".into(),
        preferred_method: "manual".into(),
        protocol: Some("openai-chat".into()),
        configuration_supported: false,
        currently_configured: false,
        can_capture: false,
        status: "manual".into(),
        detail: "这是一个通用入口：任何支持 OpenAI Chat 协议的工具，都可以手动把它的 API 地址指向 TokenPulse（TokenPulse 不会自动修改这类工具的配置）。".into(),
        last_activity_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn generic_entry_is_manual_fallback_only() {
        let conn = Connection::open_in_memory().unwrap();
        let det = detect(&std::path::PathBuf::new(), &conn);
        assert!(det.installed);
        assert_eq!(det.preferred_method, "manual");
        assert_eq!(det.proxy_configuration, "manual");
        assert_eq!(det.local_capture, "unavailable");
        assert_eq!(det.protocol.as_deref(), Some("openai-chat"));
        assert!(!det.configuration_supported);
        assert!(!det.can_capture);
    }
}
