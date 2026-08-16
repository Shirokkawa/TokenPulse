//! Account registry (6E). Accounts are stored in app_settings as JSON — no
//! migration, no credentials in the DB (keys stay in Credential Manager).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountDef {
    pub id: String,
    pub name: String,
}

const KEY_ACCOUNTS: &str = "accounts_json";
const KEY_ACTIVE: &str = "active_account_id";

pub fn load_accounts(conn: &Connection) -> Vec<AccountDef> {
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [KEY_ACCOUNTS],
            |r| r.get(0),
        )
        .ok();
    let mut list: Vec<AccountDef> = json
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default();
    // The legacy "default" account always exists and cannot be removed.
    if !list.iter().any(|a| a.id == "default") {
        list.insert(
            0,
            AccountDef {
                id: "default".into(),
                name: "Default".into(),
            },
        );
    }
    list
}

fn save_accounts(conn: &Connection, list: &[AccountDef]) -> Result<(), String> {
    let json = serde_json::to_string(list).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![KEY_ACCOUNTS, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn active_account_id(conn: &Connection) -> String {
    let id: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [KEY_ACTIVE],
            |r| r.get(0),
        )
        .ok();
    match id {
        Some(id) if load_accounts(conn).iter().any(|a| a.id == id) => id,
        _ => "default".to_string(),
    }
}

pub fn set_active_account(conn: &Connection, id: &str) -> Result<(), String> {
    if !load_accounts(conn).iter().any(|a| a.id == id) {
        return Err("账号不存在".into());
    }
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![KEY_ACTIVE, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn add_account(conn: &Connection, name: &str) -> Result<AccountDef, String> {
    let mut list = load_accounts(conn);
    let id = uuid::Uuid::new_v4().simple().to_string();
    let acc = AccountDef {
        id,
        name: if name.trim().is_empty() {
            format!("Account {}", list.len() + 1)
        } else {
            name.trim().to_string()
        },
    };
    list.push(acc.clone());
    save_accounts(conn, &list)?;
    Ok(acc)
}

pub fn remove_account(conn: &Connection, id: &str) -> Result<(), String> {
    if id == "default" {
        return Err("默认账号不能删除".into());
    }
    let list: Vec<AccountDef> = load_accounts(conn)
        .into_iter()
        .filter(|a| a.id != id)
        .collect();
    save_accounts(conn, &list)?;
    if active_account_id(conn) == id {
        set_active_account(conn, "default")?;
    }
    Ok(())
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
    fn default_account_always_present() {
        let c = conn();
        let list = load_accounts(&c);
        assert!(list.iter().any(|a| a.id == "default"));
        assert_eq!(active_account_id(&c), "default");
    }

    #[test]
    fn add_switch_remove_flow() {
        let c = conn();
        let a = add_account(&c, "Work").unwrap();
        set_active_account(&c, &a.id).unwrap();
        assert_eq!(active_account_id(&c), a.id);
        assert!(load_accounts(&c).iter().any(|x| x.id == a.id && x.name == "Work"));

        assert!(remove_account(&c, "default").is_err(), "default not removable");
        remove_account(&c, &a.id).unwrap();
        assert_eq!(active_account_id(&c), "default", "falls back to default");
        assert!(!load_accounts(&c).iter().any(|x| x.id == a.id));
    }
}
