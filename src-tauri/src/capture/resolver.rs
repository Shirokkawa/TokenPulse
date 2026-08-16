//! Provider Resolver + Model Resolver (Phase 6 / 6A).
//!
//! Tool ≠ Provider. A Codex record must not become provider="codex"; the
//! resolver derives the REAL provider from evidence (config name/base_url,
//! session metadata, model hints) with an explicit confidence level.
//!
//! Rules (never guess):
//! - HIGH   : official provider endpoint / known provider identity
//! - MEDIUM : config name matches a known provider but URL is a local/custom
//!            gateway (e.g. name="deepseek", base_url=127.0.0.1:15721)
//! - LOW    : only a weak signal (model name prefix)
//! - UNKNOWN: no reliable evidence -> provider_resolved stays NULL

use std::collections::HashMap;

use rusqlite::Connection;

pub const CONFIDENCE_HIGH: &str = "high";
pub const CONFIDENCE_MEDIUM: &str = "medium";
#[allow(dead_code)] // part of the documented confidence vocabulary
pub const CONFIDENCE_LOW: &str = "low";
pub const CONFIDENCE_UNKNOWN: &str = "unknown";

/// Non-sensitive evidence we are allowed to store (NEVER credentials).
#[derive(Debug, Clone, Default)]
pub struct ProviderEvidence {
    pub provider_id: Option<String>,
    pub confidence: String,
    pub evidence: String,
}

/// Parsed, credential-free provider metadata from a tool config.
#[derive(Debug, Clone, Default)]
pub struct ConfigProviderInfo {
    pub name: Option<String>,
    pub base_url: Option<String>,
    pub wire_api: Option<String>,
}

/// Known official provider base-URL fragments (host match, not substring of
/// user data). Used to upgrade MEDIUM -> HIGH when the endpoint is official.
const OFFICIAL_HOSTS: &[&str] = &[
    "api.deepseek.com",
    "api.openai.com",
    "api.anthropic.com",
    "generativelanguage.googleapis.com",
    "api.openrouter.ai",
    "api.groq.com",
    "dashscope.aliyuncs.com",
    "api.moonshot.cn",
    "open.bigmodel.cn",
];

fn provider_for_host(url: &str) -> Option<&'static str> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("api.deepseek.com") {
        Some("deepseek")
    } else if lower.contains("api.openai.com") {
        Some("openai")
    } else if lower.contains("api.anthropic.com") {
        Some("anthropic")
    } else if lower.contains("generativelanguage.googleapis.com") {
        Some("google")
    } else if lower.contains("api.openrouter.ai") {
        Some("openrouter")
    } else if lower.contains("api.groq.com") {
        Some("groq")
    } else if lower.contains("dashscope.aliyuncs.com") {
        Some("qwen")
    } else if lower.contains("api.moonshot.cn") {
        Some("kimi")
    } else if lower.contains("open.bigmodel.cn") {
        Some("glm")
    } else {
        None
    }
}

fn known_provider(name: &str) -> Option<&'static str> {
    let n = name.trim().to_ascii_lowercase();
    match n.as_str() {
        "deepseek" => Some("deepseek"),
        "openai" | "chatgpt" => Some("openai"),
        "anthropic" | "claude" => Some("anthropic"),
        "google" | "gemini" => Some("google"),
        "openrouter" => Some("openrouter"),
        "groq" => Some("groq"),
        "qwen" | "aliyun" | "dashscope" => Some("qwen"),
        "kimi" | "moonshot" => Some("kimi"),
        "zai" | "glm" | "zhipu" => Some("glm"),
        "ollama" => Some("ollama"),
        "mistral" => Some("mistral"),
        "xai" | "grok" => Some("xai"),
        _ => None,
    }
}

fn is_official_endpoint(base_url: Option<&str>) -> bool {
    let Some(url) = base_url else {
        return false;
    };
    let lower = url.to_ascii_lowercase();
    OFFICIAL_HOSTS
        .iter()
        .any(|h| lower.contains(h))
}

/// Resolve a provider from tool evidence.
///
/// `model_provider` = the tool's session-level provider tag (e.g. Codex
/// session_meta.model_provider, often "custom").
/// `config` = credential-free info of the ACTIVE provider block.
pub fn resolve_provider(
    model_provider: Option<&str>,
    config: Option<&ConfigProviderInfo>,
) -> ProviderEvidence {
    // 1) Known provider tag directly.
    if let Some(mp) = model_provider {
        if let Some(p) = known_provider(mp) {
            return ProviderEvidence {
                provider_id: Some(p.to_string()),
                confidence: CONFIDENCE_HIGH.into(),
                evidence: format!("provider tag = {mp}"),
            };
        }
    }

    // 2) Config block evidence (name / base_url / wire_api).
    if let Some(cfg) = config {
        let name = cfg
            .name
            .as_deref()
            .and_then(known_provider);
        let official = is_official_endpoint(cfg.base_url.as_deref());
        if let Some(p) = name {
            if official {
                return ProviderEvidence {
                    provider_id: Some(p.to_string()),
                    confidence: CONFIDENCE_HIGH.into(),
                    evidence: format!(
                        "config name={}, official endpoint",
                        cfg.name.as_deref().unwrap_or("")
                    ),
                };
            }
            // Local/custom gateway claiming a known provider name.
            return ProviderEvidence {
                provider_id: Some(p.to_string()),
                confidence: CONFIDENCE_MEDIUM.into(),
                evidence: format!(
                    "config name={}, base_url={}",
                    cfg.name.as_deref().unwrap_or(""),
                    cfg.base_url.as_deref().unwrap_or("?")
                ),
            };
        }
        // Endpoint is official but the name is unknown -> still high.
        if official {
            let provider = cfg
                .base_url
                .as_deref()
                .and_then(provider_for_host)
                .unwrap_or("unknown");
            return ProviderEvidence {
                provider_id: Some(provider.to_string()),
                confidence: CONFIDENCE_HIGH.into(),
                evidence: format!("official endpoint {}", cfg.base_url.as_deref().unwrap_or("?")),
            };
        }
    }

    ProviderEvidence {
        provider_id: None,
        confidence: CONFIDENCE_UNKNOWN.into(),
        evidence: String::new(),
    }
}

/// Upgrade an UNKNOWN resolution to a user-registered custom provider when
/// the tool config credibly matches it. Never downgrades an existing
/// resolution and never guesses.
pub fn apply_custom_provider(
    mut resolution: ProviderEvidence,
    custom: Option<&crate::providers::ProviderDef>,
) -> ProviderEvidence {
    let Some(custom) = custom else {
        return resolution;
    };
    if resolution.provider_id.is_some() {
        return resolution;
    }
    resolution.provider_id = Some(custom.id.clone());
    resolution.confidence = CONFIDENCE_MEDIUM.into();
    resolution.evidence = format!(
        "user-registered provider '{}', base_url={}",
        custom.name, custom.base_url
    );
    resolution
}

/// Basic model canonicalization: trim, lowercase, strip a `provider/` prefix.
/// Returns None when the raw value is empty. No guessed remapping — aliases
/// are the only user-confirmed remapping (see aliases below).
pub fn canonicalize_model(raw: Option<&str>, aliases: &HashMap<String, String>) -> Option<String> {
    let raw = raw.map(str::trim).filter(|s| !s.is_empty())?;
    // User-confirmed alias first.
    if let Some(canonical) = aliases.get(&raw.to_ascii_lowercase()) {
        return Some(canonical.clone());
    }
    let mut c = raw.to_ascii_lowercase();
    if let Some((_, rest)) = c.split_once('/') {
        c = rest.to_string();
    }
    if c.is_empty() {
        None
    } else {
        Some(c)
    }
}

/// Load user alias map from app_settings (JSON: {raw_lower -> canonical}).
pub fn load_aliases(conn: &Connection) -> HashMap<String, String> {
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'model_aliases'",
            [],
            |r| r.get(0),
        )
        .ok();
    json.and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(name: &str, base_url: &str) -> ConfigProviderInfo {
        ConfigProviderInfo {
            name: Some(name.into()),
            base_url: Some(base_url.into()),
            wire_api: Some("responses".into()),
        }
    }

    #[test]
    fn known_provider_tag_is_high() {
        let r = resolve_provider(Some("openai"), None);
        assert_eq!(r.provider_id.as_deref(), Some("openai"));
        assert_eq!(r.confidence, CONFIDENCE_HIGH);
        assert!(!r.evidence.to_lowercase().contains("token"));
        assert!(!r.evidence.contains("bearer"));
    }

    #[test]
    fn custom_config_named_deepseek_is_medium() {
        let r = resolve_provider(Some("custom"), Some(&cfg("deepseek", "http://127.0.0.1:15721/v1")));
        assert_eq!(r.provider_id.as_deref(), Some("deepseek"));
        assert_eq!(r.confidence, CONFIDENCE_MEDIUM);
        assert!(r.evidence.contains("deepseek"));
        assert!(r.evidence.contains("127.0.0.1"));
    }

    #[test]
    fn official_endpoint_is_high_even_with_custom_name() {
        let r = resolve_provider(Some("custom"), Some(&cfg("my-gw", "https://api.deepseek.com/v1")));
        assert_eq!(r.provider_id.as_deref(), Some("deepseek"));
        assert_eq!(r.confidence, CONFIDENCE_HIGH);
    }

    #[test]
    fn no_evidence_is_unknown() {
        let r = resolve_provider(None, None);
        assert_eq!(r.provider_id, None);
        assert_eq!(r.confidence, CONFIDENCE_UNKNOWN);
    }

    #[test]
    fn custom_with_unknown_name_is_unknown() {
        let r = resolve_provider(Some("custom"), Some(&cfg("my-own-gw", "http://127.0.0.1:9999")));
        assert_eq!(r.provider_id, None);
        assert_eq!(r.confidence, CONFIDENCE_UNKNOWN);
    }

    #[test]
    fn canonicalize_keeps_raw_when_no_alias() {
        let aliases = HashMap::new();
        assert_eq!(
            canonicalize_model(Some("deepseek-v4-flash"), &aliases).as_deref(),
            Some("deepseek-v4-flash")
        );
        assert_eq!(canonicalize_model(None, &aliases), None);
        assert_eq!(canonicalize_model(Some("  "), &aliases), None);
    }

    #[test]
    fn canonicalize_strips_provider_prefix_and_lowercases() {
        let aliases = HashMap::new();
        assert_eq!(
            canonicalize_model(Some("DeepSeek/DeepSeek-Chat"), &aliases).as_deref(),
            Some("deepseek-chat")
        );
    }

    #[test]
    fn canonicalize_applies_user_alias() {
        let mut aliases = HashMap::new();
        aliases.insert("deepseek-v4-flash".into(), "deepseek-chat".into());
        assert_eq!(
            canonicalize_model(Some("deepseek-v4-flash"), &aliases).as_deref(),
            Some("deepseek-chat")
        );
    }

    #[test]
    fn evidence_never_contains_credentials() {
        // base_url has no token; even if a name looked secret-ish, we only
        // emit provider-id + evidence strings we constructed.
        let r = resolve_provider(Some("custom"), Some(&cfg("deepseek", "http://127.0.0.1:15721/v1")));
        let blob = format!("{:?}", r).to_lowercase();
        assert!(!blob.contains("sk-"));
        assert!(!blob.contains("bearer"));
        assert!(!blob.contains("token"));
    }

    #[test]
    fn custom_provider_upgrades_only_unknown() {
        let custom = crate::providers::ProviderDef {
            id: "abc123".into(),
            name: "My LLM".into(),
            api_type: "openai_compatible".into(),
            base_url: "https://llm.example.com/v1".into(),
            default_model: String::new(),
            enabled: true,
            builtin: false,
        };
        // Unknown resolution -> upgraded to the custom provider.
        let unknown = resolve_provider(None, None);
        let r = apply_custom_provider(unknown, Some(&custom));
        assert_eq!(r.provider_id.as_deref(), Some("abc123"));
        assert_eq!(r.confidence, CONFIDENCE_MEDIUM);
        assert!(r.evidence.contains("My LLM"));

        // Existing resolution is never downgraded.
        let known = resolve_provider(Some("openai"), None);
        let r = apply_custom_provider(known, Some(&custom));
        assert_eq!(r.provider_id.as_deref(), Some("openai"));
        assert_eq!(r.confidence, CONFIDENCE_HIGH);

        // No custom provider -> unchanged unknown.
        let unknown = resolve_provider(None, None);
        let r = apply_custom_provider(unknown, None);
        assert_eq!(r.provider_id, None);
        assert_eq!(r.confidence, CONFIDENCE_UNKNOWN);
    }
}

    #[test]
    fn deepseek_models_are_never_collapsed() {
        let aliases = HashMap::new();
        let flash = canonicalize_model(Some("deepseek-v4-flash"), &aliases).unwrap();
        let pro = canonicalize_model(Some("deepseek-v4-pro"), &aliases).unwrap();
        let chat = canonicalize_model(Some("deepseek-chat"), &aliases).unwrap();
        assert_eq!(flash, "deepseek-v4-flash");
        assert_eq!(pro, "deepseek-v4-pro");
        assert_eq!(chat, "deepseek-chat");
        assert_ne!(flash, pro);
        assert_ne!(pro, chat);
        assert_ne!(flash, chat);
        // Exact names survive; no fuzzy "deepseek-v4* -> flash".
        let aliases2 = HashMap::new();
        assert_eq!(
            canonicalize_model(Some("DeepSeek/DeepSeek-V4-Pro"), &aliases2).as_deref(),
            Some("deepseek-v4-pro")
        );
    }