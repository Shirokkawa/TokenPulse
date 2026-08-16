//! Configurable per-provider/per-model pricing table (CNY per 1,000,000 tokens).

use rusqlite::{params, Connection};

use crate::models::PricingEntry;

/// Default seed prices. These are EXAMPLES and may not match the latest
/// DeepSeek pricing — the user can edit every entry in Settings > Pricing,
/// and unknown models are reported as "Cost: N/A" instead of being guessed.
const DEFAULT_PRICING: &[(&str, &str, f64, f64, f64)] = &[
    ("deepseek", "deepseek-v4-flash", 0.02, 1.00, 2.00),
    ("deepseek", "deepseek-v4-pro", 0.025, 3.00, 6.00),
    ("deepseek", "deepseek-chat", 0.20, 2.00, 3.00),
    ("deepseek", "deepseek-reasoner", 0.20, 4.00, 16.00),
];

pub fn ensure_defaults(conn: &Connection) -> Result<(), String> {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM pricing", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if count == 0 {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for (provider, model, hit, miss, out) in DEFAULT_PRICING {
            tx.execute(
                "INSERT OR IGNORE INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'CNY', 'custom')",
                params![provider, model, hit, miss, out],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
    } else {
        // Existing databases were seeded with 'example' DeepSeek prices (dev
        // seeds that never produce cost). Convert them to 'custom' so the
        // user's configured prices actually calculate cost (Estimated).
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let n = tx
            .execute(
                "UPDATE pricing SET basis='custom'
                  WHERE provider_id='deepseek' AND basis='example'",
                [],
            )
            .map_err(|e| e.to_string())?;
        if n > 0 {
            crate::logging::info(&format!(
                "pricing: converted {n} example DeepSeek prices to custom (cost now calculated)"
            ));
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn load(conn: &Connection) -> Result<Vec<PricingEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT provider_id, model, input_cache_hit, input_cache_miss, output, currency,
                    basis, effective_from, enabled
             FROM pricing ORDER BY provider_id, model",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(PricingEntry {
                provider_id: row.get(0)?,
                model: row.get(1)?,
                input_cache_hit: row.get(2)?,
                input_cache_miss: row.get(3)?,
                output: row.get(4)?,
                currency: row.get(5)?,
                basis: row.get(6)?,
                effective_from: row.get(7)?,
                enabled: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn save(conn: &Connection, entries: &[PricingEntry]) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM pricing", []).map_err(|e| e.to_string())?;
    for e in entries {
        tx.execute(
            "INSERT OR REPLACE INTO pricing(provider_id, model, input_cache_hit, input_cache_miss,
                                            output, currency, basis, effective_from, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                e.provider_id,
                e.model,
                e.input_cache_hit,
                e.input_cache_miss,
                e.output,
                e.currency,
                if e.basis.is_empty() { "custom" } else { e.basis.as_str() },
                e.effective_from,
                e.enabled,
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn get_price(conn: &Connection, provider_id: &str, model: &str) -> Option<PricingEntry> {
    conn.query_row(
        "SELECT provider_id, model, input_cache_hit, input_cache_miss, output, currency,
                basis, effective_from, enabled
         FROM pricing WHERE provider_id = ?1 AND model = ?2 AND enabled = 1",
        params![provider_id, model],
        |row| {
            Ok(PricingEntry {
                provider_id: row.get(0)?,
                model: row.get(1)?,
                input_cache_hit: row.get(2)?,
                input_cache_miss: row.get(3)?,
                output: row.get(4)?,
                currency: row.get(5)?,
                basis: row.get(6)?,
                effective_from: row.get(7)?,
                enabled: row.get(8)?,
            })
        },
    )
    .ok()
}

/// Estimate cost (in the entry's own currency) for a record.
/// Returns None when the model has no ENABLED official/custom price.
/// Example-basis prices are NEVER used for cost — they are development seeds,
/// not real prices (unknown => N/A, never ¥0).
pub fn estimate_cost(
    conn: &Connection,
    provider_id: &str,
    model: &str,
    cache_hit: i64,
    cache_miss: i64,
    output: i64,
) -> Option<(f64, String, String)> {
    let entry = get_price(conn, provider_id, model)?;
    let basis = if entry.basis.is_empty() {
        "custom"
    } else {
        entry.basis.as_str()
    };
    if basis == "example" {
        return None;
    }
    let cost = (cache_hit as f64 * entry.input_cache_hit
        + cache_miss as f64 * entry.input_cache_miss
        + output as f64 * entry.output)
        / 1_000_000.0;
    Some((cost, entry.currency, basis.to_string()))
}
