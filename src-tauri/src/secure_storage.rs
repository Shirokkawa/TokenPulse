//! API key storage using the Windows Credential Manager (via `keyring`).
//! The key never touches source code, logs, config files or the database.

use keyring::Entry;
use thiserror::Error;

    // Primary service for new writes. The legacy DeepSeekMonitor service is
    // still read as a fallback so keys saved before the product rename keep
    // working (they are migrated to the new service on the next save).
    const SERVICE: &str = "com.tokenpulse.app";
    const LEGACY_SERVICE: &str = "com.deepseekmonitor.app";
const USER: &str = "api_key";

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("credential store error: {0}")]
    Keyring(#[from] keyring::Error),
}

// ---------- Multi-account (6E) ----------

fn service_for(account_id: &str) -> String {
    if account_id == "default" {
        SERVICE.to_string()
    } else {
        format!("{SERVICE}:{account_id}")
    }
}

fn legacy_service_for(account_id: &str) -> String {
    if account_id == "default" {
        LEGACY_SERVICE.to_string()
    } else {
        format!("{LEGACY_SERVICE}:{account_id}")
    }
}

pub fn save_api_key_for(account_id: &str, key: &str) -> Result<(), StorageError> {
    let entry = Entry::new(&service_for(account_id), USER)?;
    entry.set_password(key)?;
    Ok(())
}

pub fn get_api_key_for(account_id: &str) -> Result<String, StorageError> {
    let entry = Entry::new(&service_for(account_id), USER)?;
    match entry.get_password() {
        Ok(k) => Ok(k),
        Err(_) => {
            // Legacy fallback after the product rename (old keys keep working).
            let legacy = Entry::new(&legacy_service_for(account_id), USER)?;
            legacy.get_password().map_err(StorageError::from)
        }
    }
}

pub fn delete_api_key_for(account_id: &str) -> Result<(), StorageError> {
    let entry = Entry::new(&service_for(account_id), USER)?;
    entry.delete_credential()?;
    Ok(())
}

pub fn has_api_key_for(account_id: &str) -> bool {
    get_api_key_for(account_id).is_ok()
}

// ---------- Custom providers (Phase 6 / 6I) ----------
//
// A separate service namespace per provider keeps custom OpenAI-compatible
// keys fully independent from DeepSeek account keys (which use the account
// service name). The `provider:` prefix guarantees no collision with an
// account id.

fn service_for_provider(provider_id: &str) -> String {
    format!("{SERVICE}:provider:{provider_id}")
}

pub fn save_provider_api_key(provider_id: &str, key: &str) -> Result<(), StorageError> {
    let entry = Entry::new(&service_for_provider(provider_id), USER)?;
    entry.set_password(key)?;
    Ok(())
}

pub fn get_provider_api_key(provider_id: &str) -> Result<String, StorageError> {
    let entry = Entry::new(&service_for_provider(provider_id), USER)?;
    Ok(entry.get_password()?)
}

pub fn delete_provider_api_key(provider_id: &str) -> Result<(), StorageError> {
    let entry = Entry::new(&service_for_provider(provider_id), USER)?;
    entry.delete_credential()?;
    Ok(())
}

pub fn has_provider_api_key(provider_id: &str) -> bool {
    get_provider_api_key(provider_id).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_and_provider_namespaces_never_collide() {
        // These are pure string checks — no credential-store access, so the
        // tests are safe to run anywhere.
        assert_eq!(service_for("default"), SERVICE);
        assert_eq!(service_for("acc-1"), format!("{SERVICE}:acc-1"));
        assert_eq!(
            service_for_provider("deepseek"),
            format!("{SERVICE}:provider:deepseek")
        );
        assert_eq!(
            service_for_provider("acc-1"),
            format!("{SERVICE}:provider:acc-1")
        );
        assert_ne!(service_for("acc-1"), service_for_provider("acc-1"));
        assert_ne!(service_for("default"), service_for_provider("default"));
        assert_ne!(SERVICE, LEGACY_SERVICE);
    }
}