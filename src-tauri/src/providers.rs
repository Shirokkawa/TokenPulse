//! Provider registry (Phase 9). Stored in app_settings as JSON — additive,
//! no migration. `deepseek` is built-in and cannot be removed/renamed.
//! Custom OpenAI-compatible providers are stored here for future wiring;
//! balance/account-usage capabilities are only advertised when actually
//! implemented (never fake).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

/// A provider definition. `api_type` is "deepseek" | "openai_compatible"
/// (Anthropic / Responses are NOT advertised as supported yet).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDef {
    pub id: String,
    pub name: String,
    pub api_type: String,
    pub base_url: String,
    pub default_model: String,
    pub enabled: bool,
    /// Built-in providers cannot be removed or renamed.
    pub builtin: bool,
}

const KEY_PROVIDERS: &str = "providers_json";

pub fn load_providers(conn: &Connection) -> Vec<ProviderDef> {
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [KEY_PROVIDERS],
            |r| r.get(0),
        )
        .ok();
    let mut list: Vec<ProviderDef> = json
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default();
    // The built-in DeepSeek provider always exists first.
    if !list.iter().any(|p| p.id == "deepseek") {
        list.insert(
            0,
            ProviderDef {
                id: "deepseek".into(),
                name: "DeepSeek".into(),
                api_type: "deepseek".into(),
                base_url: "https://api.deepseek.com".into(),
                default_model: "deepseek-chat".into(),
                enabled: true,
                builtin: true,
            },
        );
    }
    list
}

fn save_providers(conn: &Connection, list: &[ProviderDef]) -> Result<(), String> {
    let json = serde_json::to_string(list).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![KEY_PROVIDERS, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Add a custom provider (never a duplicate builtin id).
pub fn add_provider(
    conn: &Connection,
    name: &str,
    api_type: &str,
    base_url: &str,
    default_model: &str,
) -> Result<ProviderDef, String> {
    let name = name.trim();
    let base_url = base_url.trim();
    if name.is_empty() {
        return Err("名称不能为空".into());
    }
    if base_url.is_empty() {
        return Err("Base URL 不能为空".into());
    }
    let api_type = match api_type {
        "deepseek" | "openai_compatible" => api_type,
        _ => return Err("不支持的 API 类型".into()),
    };
    let mut list = load_providers(conn);
    if list.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err("已存在同名 Provider".into());
    }
    let def = ProviderDef {
        id: uuid::Uuid::new_v4().simple().to_string(),
        name: name.to_string(),
        api_type: api_type.to_string(),
        base_url: base_url.to_string(),
        default_model: default_model.trim().to_string(),
        enabled: true,
        builtin: false,
    };
    list.push(def.clone());
    save_providers(conn, &list)?;
    Ok(def)
}

/// Update editable fields of a provider (builtin may not be renamed/removed).
pub fn update_provider(
    conn: &Connection,
    id: &str,
    name: Option<&str>,
    base_url: Option<&str>,
    default_model: Option<&str>,
    enabled: Option<bool>,
) -> Result<ProviderDef, String> {
    let mut list = load_providers(conn);
    let idx = list
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| "Provider 不存在".to_string())?;
    if list[idx].builtin {
        if name.is_some() || base_url.is_some() {
            return Err("内置 Provider 不能修改名称或 Base URL".into());
        }
    }
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() {
            return Err("名称不能为空".into());
        }
        if list.iter().any(|p| p.id != id && p.name.eq_ignore_ascii_case(n)) {
            return Err("已存在同名 Provider".into());
        }
        list[idx].name = n.to_string();
    }
    if let Some(u) = base_url {
        let u = u.trim();
        if u.is_empty() {
            return Err("Base URL 不能为空".into());
        }
        list[idx].base_url = u.to_string();
    }
    if let Some(m) = default_model {
        list[idx].default_model = m.trim().to_string();
    }
    if let Some(e) = enabled {
        list[idx].enabled = e;
    }
    let out = list[idx].clone();
    save_providers(conn, &list)?;
    Ok(out)
}

pub fn remove_provider(conn: &Connection, id: &str) -> Result<(), String> {
    let mut list = load_providers(conn);
    let target = list
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "Provider 不存在".to_string())?;
    if target.builtin {
        return Err("内置 Provider 不能删除".into());
    }
    list.retain(|p| p.id != id);
    save_providers(conn, &list)
}

/// Find an enabled custom OpenAI-compatible provider that credibly matches a
/// tool config. Conservative: exact normalized base_url match, or a name
/// match only when the config carries no base_url. Built-ins are never
/// matched, and nothing is guessed.
pub fn match_custom_provider(
    conn: &Connection,
    name: Option<&str>,
    base_url: Option<&str>,
) -> Option<ProviderDef> {
    let list = load_providers(conn);
    let norm = |u: &str| u.trim().trim_end_matches('/').to_ascii_lowercase();
    let want_url = base_url.map(norm);
    for p in list
        .iter()
        .filter(|p| !p.builtin && p.enabled && p.api_type == "openai_compatible")
    {
        let url_match = want_url.as_deref() == Some(norm(&p.base_url).as_str());
        let name_only = want_url.is_none()
            && name
                .map(|n| n.trim().eq_ignore_ascii_case(p.name.trim()))
                .unwrap_or(false);
        if url_match || name_only {
            return Some(p.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::database::migrate(&c).unwrap();
        c
    }

    #[test]
    fn builtin_deepseek_always_present() {
        let c = conn();
        let list = load_providers(&c);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "deepseek");
        assert!(list[0].builtin);
        assert!(list[0].enabled);
    }

    #[test]
    fn add_update_remove_custom_provider() {
        let c = conn();
        let p = add_provider(
            &c,
            "My LLM",
            "openai_compatible",
            "https://llm.example.com/v1",
            "gpt-x",
        )
        .unwrap();
        assert!(!p.builtin);
        assert!(load_providers(&c).iter().any(|x| x.id == p.id));

        // builtin cannot be removed
        assert!(remove_provider(&c, "deepseek").is_err());
        // builtin cannot be renamed
        assert!(update_provider(&c, "deepseek", Some("X"), None, None, None).is_err());
        // custom can be disabled + renamed
        let upd = update_provider(
            &c,
            &p.id,
            Some("My LLM 2"),
            Some("https://llm2.example.com/v1"),
            Some("gpt-y"),
            Some(false),
        )
        .unwrap();
        assert!(!upd.enabled);
        assert_eq!(upd.name, "My LLM 2");
        assert_eq!(upd.default_model, "gpt-y");

        remove_provider(&c, &p.id).unwrap();
        assert!(!load_providers(&c).iter().any(|x| x.id == p.id));
    }

    #[test]
    fn duplicate_names_rejected() {
        let c = conn();
        add_provider(&c, "Work", "openai_compatible", "https://a.example.com", "").unwrap();
        assert!(add_provider(&c, "work", "openai_compatible", "https://b.example.com", "").is_err());
    }

    #[test]
    fn custom_provider_matches_by_url_or_name_only() {
        let c = conn();
        let p = add_provider(
            &c,
            "My LLM",
            "openai_compatible",
            "https://llm.example.com/v1/",
            "gpt-x",
        )
        .unwrap();

        // Exact normalized base_url (trailing slash tolerated).
        let m = match_custom_provider(
            &c,
            Some("anything"),
            Some("https://llm.example.com/v1"),
        )
        .unwrap();
        assert_eq!(m.id, p.id);

        // Name match only applies when the config has no base_url.
        let m = match_custom_provider(&c, Some("my llm"), None).unwrap();
        assert_eq!(m.id, p.id);

        // Different URL -> no match (no guessing).
        assert!(match_custom_provider(&c, Some("My LLM"), Some("https://other.example.com/v1")).is_none());
        // Built-in DeepSeek is never matched.
        assert!(match_custom_provider(&c, Some("deepseek"), Some("https://api.deepseek.com")).is_none());
    }
}
