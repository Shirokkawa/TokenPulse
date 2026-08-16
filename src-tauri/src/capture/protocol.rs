//! Global "what can the TokenPulse proxy speak" capability.
//!
//! This is deliberately SEPARATE from per-tool config parsing:
//! - "how a specific tool's config file is edited" is tool-specific (tools/*).
//! - "which API protocols the TokenPulse proxy supports" is a global fact.
//!
//! The current proxy only implements OpenAI-compatible chat completions.
//! It does NOT implement OpenAI Responses API, Anthropic Messages API, or any
//! other protocol. Never assume a tool named "OpenAI-compatible" actually uses
//! chat/completions — always classify the real detected protocol.

use serde::{Deserialize, Serialize};

/// Canonical protocol ids used across the Capture Manager.
pub const PROTOCOL_OPENAI_CHAT: &str = "openai-chat";
pub const PROTOCOL_OPENAI_RESPONSES: &str = "openai-responses";
pub const PROTOCOL_ANTHROPIC_MESSAGES: &str = "anthropic-messages";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolClass {
    OpenAICompatibleChat,
    OpenAIResponses,
    AnthropicMessages,
    Unknown,
}

/// Classify a tool's declared/effective wire protocol.
pub fn classify(protocol: Option<&str>) -> ProtocolClass {
    match protocol.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("chat") | Some("chat/completions") | Some("openai-chat")
        | Some("openai-compatible") | Some("openai") => ProtocolClass::OpenAICompatibleChat,
        Some("responses") | Some("openai-responses") => ProtocolClass::OpenAIResponses,
        Some("messages") | Some("anthropic") | Some("anthropic-messages") => {
            ProtocolClass::AnthropicMessages
        }
        _ => ProtocolClass::Unknown,
    }
}

/// Canonical protocol id for a class (for Advanced/Details).
pub fn protocol_id(class: ProtocolClass) -> Option<&'static str> {
    match class {
        ProtocolClass::OpenAICompatibleChat => Some(PROTOCOL_OPENAI_CHAT),
        ProtocolClass::OpenAIResponses => Some(PROTOCOL_OPENAI_RESPONSES),
        ProtocolClass::AnthropicMessages => Some(PROTOCOL_ANTHROPIC_MESSAGES),
        ProtocolClass::Unknown => None,
    }
}

/// proxy_configuration status for a detected protocol:
/// supported (chat) / blocked (known-but-unsupported) / unverified (unknown).
pub fn proxy_configuration_status(class: ProtocolClass) -> &'static str {
    match class {
        ProtocolClass::OpenAICompatibleChat => "supported",
        ProtocolClass::OpenAIResponses | ProtocolClass::AnthropicMessages => "blocked",
        ProtocolClass::Unknown => "unverified",
    }
}

/// The base URL tools should point at the TokenPulse proxy.
pub fn proxy_base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/v1")
}

/// True when the TokenPulse proxy can currently serve this protocol.
pub fn proxy_supports(class: ProtocolClass) -> bool {
    class == ProtocolClass::OpenAICompatibleChat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_is_supported() {
        for p in [
            Some("chat"),
            Some("chat/completions"),
            Some("openai-compatible"),
            Some("openai"),
            Some("OpenAI"),
        ] {
            let c = classify(p);
            assert_eq!(c, ProtocolClass::OpenAICompatibleChat);
            assert_eq!(proxy_configuration_status(c), "supported");
            assert!(proxy_supports(c));
        }
    }

    #[test]
    fn responses_is_blocked() {
        for p in [Some("responses"), Some("openai-responses")] {
            let c = classify(p);
            assert_eq!(c, ProtocolClass::OpenAIResponses);
            assert_eq!(proxy_configuration_status(c), "blocked");
            assert!(!proxy_supports(c));
        }
    }

    #[test]
    fn anthropic_is_blocked() {
        let c = classify(Some("anthropic-messages"));
        assert_eq!(c, ProtocolClass::AnthropicMessages);
        assert_eq!(proxy_configuration_status(c), "blocked");
        assert!(!proxy_supports(c));
    }

    #[test]
    fn unknown_is_unverified() {
        assert_eq!(
            proxy_configuration_status(classify(None)),
            "unverified"
        );
        assert_eq!(
            proxy_configuration_status(classify(Some("weird-protocol"))),
            "unverified"
        );
    }

    #[test]
    fn base_url_uses_port() {
        assert_eq!(proxy_base_url(8765), "http://127.0.0.1:8765/v1");
    }
}
