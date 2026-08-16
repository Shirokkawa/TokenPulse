//! Manual AI subscription records (Phase 20). Stored in app_settings as JSON —
//! additive, no migration. Used to track plan price / renewal and to compare
//! against the account's actual monthly usage cost (ROI / break-even).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionDef {
    pub id: String,
    pub provider_id: String,
    pub account_id: String,
    pub plan: String,
    pub price: f64,
    pub currency: String,
    pub start_date: Option<String>,
    pub renewal_date: Option<String>,
    pub expiration_date: Option<String>,
    pub duration_days: Option<i64>,
}

/// Subscription + the account's actual usage cost for the current billing
/// month (used for ROI / break-even display).
#[derive(Debug, Clone, Serialize)]
pub struct SubscriptionSummary {
    #[serde(flatten)]
    pub def: SubscriptionDef,
    /// Sum of estimated_cost for this account (any provider) this month.
    pub month_usage_cost: f64,
    /// Currency of the summed usage cost (native record currency).
    pub month_usage_currency: String,
    /// Usage cost / subscription price; None when price is 0.
    pub break_even_multiple: Option<f64>,
}

const KEY_SUBSCRIPTIONS: &str = "subscriptions_json";

pub fn load_subscriptions(conn: &Connection) -> Vec<SubscriptionDef> {
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [KEY_SUBSCRIPTIONS],
            |r| r.get(0),
        )
        .ok();
    json.and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

fn save_subscriptions(conn: &Connection, list: &[SubscriptionDef]) -> Result<(), String> {
    let json = serde_json::to_string(list).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![KEY_SUBSCRIPTIONS, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn add_subscription(
    conn: &Connection,
    provider_id: &str,
    account_id: &str,
    plan: &str,
    price: f64,
    currency: &str,
    start_date: Option<&str>,
    renewal_date: Option<&str>,
    expiration_date: Option<&str>,
    duration_days: Option<i64>,
) -> Result<SubscriptionDef, String> {
    let plan = plan.trim();
    if plan.is_empty() {
        return Err("订阅名称不能为空".into());
    }
    let mut list = load_subscriptions(conn);
    let def = SubscriptionDef {
        id: uuid::Uuid::new_v4().simple().to_string(),
        provider_id: provider_id.trim().to_string(),
        account_id: account_id.trim().to_string(),
        plan: plan.to_string(),
        price: price.max(0.0),
        currency: currency.trim().to_string(),
        start_date: start_date.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        renewal_date: renewal_date
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        expiration_date: expiration_date
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        duration_days: duration_days.filter(|d| *d > 0),
    };
    list.push(def.clone());
    save_subscriptions(conn, &list)?;
    Ok(def)
}

pub fn update_subscription(
    conn: &Connection,
    id: &str,
    plan: Option<&str>,
    price: Option<f64>,
    currency: Option<&str>,
    renewal_date: Option<Option<&str>>,
    expiration_date: Option<Option<&str>>,
    duration_days: Option<Option<i64>>,
) -> Result<SubscriptionDef, String> {
    let mut list = load_subscriptions(conn);
    let idx = list
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| "订阅不存在".to_string())?;
    if let Some(p) = plan {
        let p = p.trim();
        if p.is_empty() {
            return Err("订阅名称不能为空".into());
        }
        list[idx].plan = p.to_string();
    }
    if let Some(p) = price {
        list[idx].price = p.max(0.0);
    }
    if let Some(c) = currency {
        list[idx].currency = c.trim().to_string();
    }
    if let Some(r) = renewal_date {
        list[idx].renewal_date = r.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(e) = expiration_date {
        list[idx].expiration_date = e.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(d) = duration_days {
        list[idx].duration_days = d.filter(|x| *x > 0);
    }
    let out = list[idx].clone();
    save_subscriptions(conn, &list)?;
    Ok(out)
}

pub fn remove_subscription(conn: &Connection, id: &str) -> Result<(), String> {
    let mut list = load_subscriptions(conn);
    if !list.iter().any(|s| s.id == id) {
        return Err("订阅不存在".into());
    }
    list.retain(|s| s.id != id);
    save_subscriptions(conn, &list)
}

/// Build summaries with the account's actual usage cost for the current month.
pub fn summarize(
    conn: &Connection,
    subs: &[SubscriptionDef],
) -> Result<Vec<SubscriptionSummary>, String> {
    let start = chrono::Local::now()
        .format("%Y-%m-01T00:00:00")
        .to_string();
    let mut out = Vec::with_capacity(subs.len());
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(SUM(estimated_cost),0), COALESCE(MAX(currency),'CNY')
             FROM usage_records
             WHERE account_id = ?1 AND timestamp >= ?2",
        )
        .map_err(|e| e.to_string())?;
    for def in subs {
        let (cost, currency): (f64, String) = stmt
            .query_row(rusqlite::params![def.account_id, start], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(|e| e.to_string())?;
        let break_even_multiple = if def.price > 0.0 && cost > 0.0 {
            Some(cost / def.price)
        } else {
            None
        };
        out.push(SubscriptionSummary {
            def: def.clone(),
            month_usage_cost: cost,
            month_usage_currency: currency,
            break_even_multiple,
        });
    }
    Ok(out)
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
    fn add_update_remove_roundtrip() {
        let c = conn();
        let s = add_subscription(
            &c,
            "deepseek",
            "default",
            "Pro",
            10.0,
            "USD",
            Some("2026-01-01"),
            Some("2026-02-01"),
            None,
            Some(31),
        )
        .unwrap();
        assert_eq!(s.plan, "Pro");
        assert!(load_subscriptions(&c).iter().any(|x| x.id == s.id));

        let upd = update_subscription(
            &c,
            &s.id,
            Some("Pro 2"),
            Some(12.0),
            None,
            Some(Some("2026-03-01")),
            None,
            None,
        )
        .unwrap();
        assert_eq!(upd.plan, "Pro 2");
        assert_eq!(upd.price, 12.0);
        assert_eq!(upd.renewal_date.as_deref(), Some("2026-03-01"));

        remove_subscription(&c, &s.id).unwrap();
        assert!(!load_subscriptions(&c).iter().any(|x| x.id == s.id));
    }

    #[test]
    fn summary_computes_month_usage_cost_and_break_even() {
        let c = conn();
        // A priced usage record for the account this month (raw insert keeps
        // the test independent of the private tests helper in database.rs).
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        c.execute(
            "INSERT INTO usage_records
                (timestamp, request_id, model, prompt_tokens, completion_tokens,
                 total_tokens, estimated_cost, currency, status,
                 provider_id, account_id, usage_source, cost_source)
             VALUES (?1, 'req-sub', 'deepseek-chat', 10, 20, 30, 0.5, 'CNY', 'ok',
                     'deepseek', 'default', 'local_proxy', 'calculated')",
            rusqlite::params![now],
        )
        .unwrap();

        let subs = vec![add_subscription(
            &c,
            "deepseek",
            "default",
            "Pro",
            5.0,
            "USD",
            None,
            None,
            None,
            None,
        )
        .unwrap()];
        let out = summarize(&c, &subs).unwrap();
        assert_eq!(out.len(), 1);
        // break-even = month cost / price; cost > 0 so it exists.
        assert!(out[0].month_usage_cost > 0.0);
        assert!(out[0].break_even_multiple.is_some());
    }
}
