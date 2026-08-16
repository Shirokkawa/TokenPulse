//! SQLite storage: usage records, app settings, pricing and balance snapshot.
//! Database file lives at %APPDATA%/TokenPulse/data.db.

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use chrono::{Datelike, Timelike};

use crate::models::{
    BalanceData, BudgetStatus, DailyAnalytics, DimensionStat, DiagnosticsReport, ExportResult,
    ModelStat, ProviderStat, SeriesPoint, SessionSummary, SnapshotResult, SourceCount, UsageRecord,
    UsageRecordInput, UsageStats,
};
use crate::models::PricingEntry;
use crate::pricing;

pub struct Database {
    pub conn: Arc<Mutex<Connection>>,
    pub path: PathBuf,
}

impl Database {
    pub fn open() -> Result<Self, String> {
        let dir = crate::logging::app_data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create data dir: {e}"))?;
        apply_pending_restore(&dir).map_err(|e| format!("restore failed: {e}"))?;
        let path = dir.join("data.db");
        let conn = Connection::open(&path).map_err(|e| format!("cannot open database: {e}"))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| e.to_string())?;
        migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
        })
    }
}

/// If a previous `restore_database` left a pending marker, replace data.db
/// with the requested snapshot BEFORE the connection is opened (Windows keeps
/// the file locked while rusqlite holds it). The current database is first
/// copied to `data.db.pre-restore-<ts>` so the restore is reversible.
fn apply_pending_restore(dir: &std::path::Path) -> Result<(), String> {
    let marker = dir.join("pending_restore.txt");
    if !marker.exists() {
        return Ok(());
    }
    let src = std::fs::read_to_string(&marker)
        .map_err(|e| e.to_string())?
        .trim()
        .to_string();
    if src.is_empty() || !std::path::Path::new(&src).exists() {
        // Marker without a valid file: drop it and keep the current DB.
        let _ = std::fs::remove_file(&marker);
        return Err("pending restore file is missing; restore cancelled".into());
    }
    let db_path = dir.join("data.db");
    if db_path.exists() {
        let ts = now_iso().replace(':', "-").replace('T', "_");
        let bak = dir.join(format!("data.db.pre-restore-{ts}"));
        std::fs::copy(&db_path, &bak).map_err(|e| e.to_string())?;
    }
    std::fs::copy(&src, &db_path).map_err(|e| e.to_string())?;
    std::fs::remove_file(&marker).map_err(|e| e.to_string())?;
    crate::logging::info("pending database restore applied");
    Ok(())
}

/// Back up the live database to a self-contained file via VACUUM INTO (works
/// even in WAL mode; the destination must NOT already exist).
pub fn backup_database(conn: &Connection, dest: &str) -> Result<(), String> {
    if std::path::Path::new(dest).exists() {
        return Err("目标文件已存在，请换一个文件名".into());
    }
    let escaped = dest.replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
        .map_err(|e| e.to_string())
}

/// Daily auto backup: write backups/tokenpulse-YYYYMMDD.db (VACUUM INTO),
/// keeping only the last 7 backup files.
pub fn run_auto_backup(conn: &Connection) -> Result<std::path::PathBuf, String> {
    let dir = crate::logging::app_data_dir().join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("tokenpulse-{}.db", chrono::Local::now().format("%Y%m%d"));
    let path = dir.join(&name);
    if !path.exists() {
        backup_database(conn, &path.to_string_lossy())?;
    }
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "db").unwrap_or(false))
        .collect();
    files.sort();
    while files.len() > 7 {
        let _ = std::fs::remove_file(&files.remove(0));
    }
    Ok(path)
}

/// Validate that `source` is a readable SQLite database (used by restore).
pub fn validate_sqlite_file(source: &str) -> Result<(), String> {
    let conn = Connection::open(source).map_err(|e| format!("不是有效的 SQLite 文件: {e}"))?;
    conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Queue a database restore that applies on the next app start. The current
/// database is untouched until then (and is backed up automatically).
pub fn queue_restore(source: &str) -> Result<(), String> {
    let dir = crate::logging::app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("pending_restore.txt"), source).map_err(|e| e.to_string())
}

const MIGRATION_1: &str = "
CREATE TABLE IF NOT EXISTS usage_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    request_id TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT '',
    prompt_tokens INTEGER NOT NULL DEFAULT 0,
    completion_tokens INTEGER NOT NULL DEFAULT 0,
    total_tokens INTEGER NOT NULL DEFAULT 0,
    prompt_cache_hit_tokens INTEGER NOT NULL DEFAULT 0,
    prompt_cache_miss_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost REAL NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY',
    status TEXT NOT NULL DEFAULT 'ok'
);
CREATE INDEX IF NOT EXISTS idx_usage_timestamp ON usage_records(timestamp);
CREATE INDEX IF NOT EXISTS idx_usage_model ON usage_records(model);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pricing (
    model TEXT PRIMARY KEY,
    input_cache_hit REAL NOT NULL DEFAULT 0,
    input_cache_miss REAL NOT NULL DEFAULT 0,
    output REAL NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY'
);
";

// v2: distinguish where a record came from (proxy / manual / cli)
const MIGRATION_2: &str = "
ALTER TABLE usage_records ADD COLUMN source TEXT NOT NULL DEFAULT 'proxy';
CREATE INDEX IF NOT EXISTS idx_usage_source ON usage_records(source);
";

// v3: Schema Foundation for multi-provider / cost-source / session groundwork.
//  - usage_records: provider_id / account_id / session_id / usage_source / cost_source,
//    and estimated_cost becomes NULLable (unknown price => NULL, never 0).
//  - historical data: legacy 0-cost rows are conservatively re-labelled:
//      * model not priced (or unknown) => cost_source='unavailable', estimated_cost=NULL
//      * model priced but cost 0 (cannot prove free) => cost_source='unknown' (legacy marker)
//  - pricing: primary key becomes (provider_id, model) so future providers do not collide.
// SQLite cannot ALTER constraints, so usage_records and pricing are rebuilt via the
// safe create-new / copy / drop / rename pattern. User data is preserved.
const MIGRATION_3: &str = "
CREATE TABLE usage_records_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    request_id TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT '',
    prompt_tokens INTEGER NOT NULL DEFAULT 0,
    completion_tokens INTEGER NOT NULL DEFAULT 0,
    total_tokens INTEGER NOT NULL DEFAULT 0,
    prompt_cache_hit_tokens INTEGER NOT NULL DEFAULT 0,
    prompt_cache_miss_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost REAL,
    currency TEXT NOT NULL DEFAULT 'CNY',
    status TEXT NOT NULL DEFAULT 'ok',
    source TEXT NOT NULL DEFAULT 'proxy',
    provider_id TEXT NOT NULL DEFAULT 'deepseek',
    account_id TEXT NOT NULL DEFAULT 'default',
    session_id TEXT,
    usage_source TEXT NOT NULL DEFAULT 'local_proxy',
    cost_source TEXT NOT NULL DEFAULT 'calculated'
);
INSERT INTO usage_records_new (
    id, timestamp, request_id, model, prompt_tokens, completion_tokens, total_tokens,
    prompt_cache_hit_tokens, prompt_cache_miss_tokens, reasoning_tokens, estimated_cost,
    currency, status, source
) SELECT
    id, timestamp, request_id, model, prompt_tokens, completion_tokens, total_tokens,
    prompt_cache_hit_tokens, prompt_cache_miss_tokens, reasoning_tokens, estimated_cost,
    currency, status, source
FROM usage_records;
DROP TABLE usage_records;
ALTER TABLE usage_records_new RENAME TO usage_records;
CREATE INDEX IF NOT EXISTS idx_usage_timestamp ON usage_records(timestamp);
CREATE INDEX IF NOT EXISTS idx_usage_model ON usage_records(model);
CREATE INDEX IF NOT EXISTS idx_usage_provider ON usage_records(provider_id);
CREATE INDEX IF NOT EXISTS idx_usage_session ON usage_records(session_id);

-- Historical zero-cost rows: relabel conservatively (see notes above).
UPDATE usage_records
   SET cost_source = 'unavailable', estimated_cost = NULL
 WHERE estimated_cost = 0
   AND (model = '' OR model NOT IN (SELECT model FROM pricing));

UPDATE usage_records
   SET cost_source = 'unknown'
 WHERE cost_source = 'calculated' AND estimated_cost = 0
   AND model IN (SELECT model FROM pricing);

-- pricing: multi-provider key (deepseek+model-x vs openai+model-x must not collide)
CREATE TABLE pricing_new (
    provider_id TEXT NOT NULL DEFAULT 'deepseek',
    model TEXT NOT NULL,
    input_cache_hit REAL NOT NULL DEFAULT 0,
    input_cache_miss REAL NOT NULL DEFAULT 0,
    output REAL NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY',
    PRIMARY KEY (provider_id, model)
);
INSERT INTO pricing_new (provider_id, model, input_cache_hit, input_cache_miss, output, currency)
SELECT 'deepseek', model, input_cache_hit, input_cache_miss, output, currency FROM pricing;
DROP TABLE pricing;
ALTER TABLE pricing_new RENAME TO pricing;
";

// v4 (Phase 6 / 6A): additive — Tool ≠ Provider foundation.
//  - usage_records gains resolved provider / confidence / evidence and a
//    canonical model. All new columns default to NULL (historical data is
//    backfilled later by an idempotent re-scan; nothing is rebuilt).
//  - pricing gains basis (official|custom|example) + effective_from + enabled.
//    Existing seed rows are labelled 'example' (we cannot prove they are the
//    current official prices). Example prices never produce a real cost.
const MIGRATION_4: &str = "
ALTER TABLE usage_records ADD COLUMN provider_resolved TEXT;
ALTER TABLE usage_records ADD COLUMN provider_confidence TEXT;
ALTER TABLE usage_records ADD COLUMN provider_evidence TEXT;
ALTER TABLE usage_records ADD COLUMN model_canonical TEXT;

ALTER TABLE pricing ADD COLUMN basis TEXT NOT NULL DEFAULT 'example';
ALTER TABLE pricing ADD COLUMN effective_from TEXT;
ALTER TABLE pricing ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1;
UPDATE pricing SET basis = 'example' WHERE basis IS NULL OR basis = '';

CREATE INDEX IF NOT EXISTS idx_usage_provider_resolved ON usage_records(provider_resolved);
";

// v5 (Phase 6 / 6D): additive Project Attribution.
// Centralized evidence-graded project fields; old rows stay NULL (Unknown).
const MIGRATION_5: &str = "
ALTER TABLE usage_records ADD COLUMN project_id TEXT;
ALTER TABLE usage_records ADD COLUMN project_name TEXT;
ALTER TABLE usage_records ADD COLUMN workspace_root TEXT;
ALTER TABLE usage_records ADD COLUMN repository_root TEXT;
ALTER TABLE usage_records ADD COLUMN attribution_confidence TEXT;
ALTER TABLE usage_records ADD COLUMN attribution_source TEXT;
CREATE INDEX IF NOT EXISTS idx_usage_project ON usage_records(project_id);
";

// v6 (Phase 7 / polish): additive human-readable session title. Codex keeps a
// session_index.jsonl mapping session_id -> thread_name; we store the title as
// metadata (never prompt/response bodies) so Sessions can show a real name
// instead of an opaque UUID.
const MIGRATION_6: &str = "
ALTER TABLE usage_records ADD COLUMN session_title TEXT;
CREATE INDEX IF NOT EXISTS idx_usage_session_title ON usage_records(session_id, session_title);
";

const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
];

pub(crate) fn migrate(conn: &Connection) -> Result<(), String> {
    // Run the whole migration sequence inside one transaction so a failure
    // rolls back cleanly and never loses user data.
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let version: i64 = tx
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let target = (i + 1) as i64;
        if version < target {
            tx.execute_batch(sql).map_err(|e| e.to_string())?;
            tx.pragma_update(None, "user_version", target)
                .map_err(|e| e.to_string())?;
            crate::logging::info(&format!("database migrated to v{target}"));
        }
    }
    // Performance indexes (idempotent, additive — run for every version so
    // existing databases pick them up without a schema-version bump).
    for sql in [
        "CREATE INDEX IF NOT EXISTS idx_usage_account ON usage_records(account_id)",
        "CREATE INDEX IF NOT EXISTS idx_usage_usage_source ON usage_records(usage_source)",
    ] {
        tx.execute_batch(sql).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

// ---------- Usage records ----------

pub fn insert_usage_record(
    conn: &Connection,
    rec: &UsageRecordInput,
) -> Result<i64, String> {
    let now = rec.timestamp.clone().unwrap_or_else(now_iso);

    // provider/account/session identification (empty => sensible defaults).
    let provider_id = if rec.provider_id.is_empty() {
        "deepseek"
    } else {
        rec.provider_id.as_str()
    };
    let account_id = if rec.account_id.is_empty() {
        "default"
    } else {
        rec.account_id.as_str()
    };

    // Usage source: explicit wins; otherwise local_proxy (proxy is the default producer).
    let usage_source = if rec.usage_source.is_empty() {
        "local_proxy"
    } else {
        rec.usage_source.as_str()
    };

    // Cost: an explicitly supplied cost is trusted; otherwise compute from the
    // pricing table. Unknown price => NULL + 'unavailable' (never 0).
    let (estimated, cost_source): (Option<f64>, &str) = if let Some(cost) = rec.estimated_cost {
        (
            Some(cost),
            if rec.cost_source.is_empty() {
                "calculated"
            } else {
                rec.cost_source.as_str()
            },
        )
    } else {
        // Pricing lookup uses the RESOLVED provider + canonical model when
        // available (Tool ≠ Provider); falls back to raw values.
        let price_provider = rec
            .provider_resolved
            .as_deref()
            .filter(|p| !p.is_empty())
            .unwrap_or(provider_id);
        let price_model = rec
            .model_canonical
            .as_deref()
            .filter(|m| !m.is_empty())
            .unwrap_or(&rec.model);
        match pricing::estimate_cost(
            conn,
            price_provider,
            price_model,
            rec.prompt_cache_hit_tokens,
            rec.prompt_cache_miss_tokens,
            rec.completion_tokens,
        ) {
            Some((cost, _, basis)) => {
                let source = if basis == "official" { "official" } else { "calculated" };
                (Some(cost), source)
            }
            None => (None, "unavailable"),
        }
    };

    // Cost chain debug: shows exactly where the price lookup lands so a wrong
    // "all N/A" can be traced (model -> price -> cost) instead of guessed.
    let dbg_provider = rec
        .provider_resolved
        .as_deref()
        .filter(|p| !p.is_empty())
        .unwrap_or(rec.provider_id.as_str());
    let dbg_model = rec
        .model_canonical
        .as_deref()
        .filter(|m| !m.is_empty())
        .unwrap_or(rec.model.as_str());
    crate::logging::info(&format!(
        "cost-debug model={dbg_model} provider={dbg_provider} hit={} miss={} out={} found={:?}",
        rec.prompt_cache_hit_tokens, rec.prompt_cache_miss_tokens, rec.completion_tokens,
        estimated.map(|c| (c, cost_source))
    ));    let currency = rec.currency.clone().unwrap_or_else(|| "CNY".to_string());
    let status = if rec.status.is_empty() { "ok" } else { rec.status.as_str() };
    conn.execute(
        "INSERT INTO usage_records
            (timestamp, request_id, model, prompt_tokens, completion_tokens, total_tokens,
             prompt_cache_hit_tokens, prompt_cache_miss_tokens, reasoning_tokens,
             estimated_cost, currency, status, source,
             provider_id, account_id, session_id, usage_source, cost_source,
             provider_resolved, provider_confidence, provider_evidence, model_canonical,
             project_id, project_name, workspace_root, repository_root,
             attribution_confidence, attribution_source, session_title)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29)",
        params![
            now,
            rec.request_id,
            rec.model,
            rec.prompt_tokens,
            rec.completion_tokens,
            rec.total_tokens,
            rec.prompt_cache_hit_tokens,
            rec.prompt_cache_miss_tokens,
            rec.reasoning_tokens,
            estimated,
            currency,
            status,
            "proxy", // legacy `source` column (kept for backward compatibility)
            provider_id,
            account_id,
            rec.session_id,
            usage_source,
            cost_source,
            rec.provider_resolved,
            rec.provider_confidence,
            rec.provider_evidence,
            rec.model_canonical,
            rec.project_id,
            rec.project_name,
            rec.workspace_root,
            rec.repository_root,
            rec.attribution_confidence,
            rec.attribution_source,
            rec.session_title,
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn period_start(period: &str) -> Option<String> {
    let now = chrono::Local::now();
    let start = match period {
        "today" => now.date_naive().and_hms_opt(0, 0, 0).unwrap(),
        "this_week" => {
            let days = now.weekday().num_days_from_monday() as u64;
            (now.date_naive() - chrono::Days::new(days))
                .and_hms_opt(0, 0, 0)
                .unwrap()
        }
        "this_month" => chrono::NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
        _ => return None,
    };
    Some(start.format("%Y-%m-%dT%H:%M:%S").to_string())
}

pub fn get_usage_stats(conn: &Connection, period: &str) -> Result<UsageStats, String> {
    let start = period_start(period);
    let (sql, has_where) = if start.is_some() {
        (
            "SELECT COALESCE(SUM(total_tokens),0),
                    COALESCE(SUM(prompt_tokens),0),
                    COALESCE(SUM(completion_tokens),0),
                    COALESCE(SUM(prompt_cache_hit_tokens),0),
                    COALESCE(SUM(prompt_cache_miss_tokens),0),
                    COALESCE(SUM(reasoning_tokens),0),
                    COUNT(*),
                    COALESCE(SUM(estimated_cost),0),
                    COALESCE(MAX(currency),'CNY'),
                    COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                       OR cost_source IN ('unavailable','unknown')
                                      THEN 1 ELSE 0 END),0)
             FROM usage_records WHERE timestamp >= ?1",
            true,
        )
    } else {
        (
            "SELECT COALESCE(SUM(total_tokens),0),
                    COALESCE(SUM(prompt_tokens),0),
                    COALESCE(SUM(completion_tokens),0),
                    COALESCE(SUM(prompt_cache_hit_tokens),0),
                    COALESCE(SUM(prompt_cache_miss_tokens),0),
                    COALESCE(SUM(reasoning_tokens),0),
                    COUNT(*),
                    COALESCE(SUM(estimated_cost),0),
                    COALESCE(MAX(currency),'CNY'),
                    COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                       OR cost_source IN ('unavailable','unknown')
                                      THEN 1 ELSE 0 END),0)
             FROM usage_records",
            false,
        )
    };
    let row = |row: &rusqlite::Row| {
        Ok(UsageStats {
            period: period.to_string(),
            total_tokens: row.get(0)?,
            prompt_tokens: row.get(1)?,
            completion_tokens: row.get(2)?,
            prompt_cache_hit_tokens: row.get(3)?,
            prompt_cache_miss_tokens: row.get(4)?,
            reasoning_tokens: row.get(5)?,
            requests: row.get(6)?,
            estimated_cost: row.get(7)?,
            currency: row.get(8)?,
            unpriced_request_count: row.get(9)?,
            priced_request_count: 0, // computed below
        })
    };
    let mut stats = if has_where {
        conn.query_row(sql, [start.unwrap()], row)
            .map_err(|e| e.to_string())?
    } else {
        conn.query_row(sql, [], row).map_err(|e| e.to_string())?
    };
    stats.priced_request_count = stats.requests - stats.unpriced_request_count;
    Ok(stats)
}

pub fn get_usage_series(
    conn: &Connection,
    mode: &str,
    count: i64,
) -> Result<Vec<SeriesPoint>, String> {
    let count = count.max(1);
    let now = chrono::Local::now();
    let (start, labels, fmt): (String, Vec<String>, &str) = if mode == "daily" {
        let start_date = now.date_naive() - chrono::Days::new((count - 1) as u64);
        let labels: Vec<String> = (0..count)
            .map(|i| {
                (start_date + chrono::Days::new(i as u64))
                    .format("%m-%d")
                    .to_string()
            })
            .collect();
        (
            start_date
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string(),
            labels,
            "%m-%d",
        )
    } else {
        let start_dt = now.date_naive().and_hms_opt(now.hour(), 0, 0).unwrap()
            - chrono::Duration::hours(count - 1);
        let labels: Vec<String> = (0..count)
            .map(|i| (start_dt + chrono::Duration::hours(i)).format("%H:00").to_string())
            .collect();
        (
            start_dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
            labels,
            "%H:00",
        )
    };

    let sql = format!(
        "SELECT strftime('{fmt}', timestamp) AS label,
                SUM(total_tokens), SUM(prompt_tokens), SUM(completion_tokens), COUNT(*)
         FROM usage_records WHERE timestamp >= ?1 GROUP BY label"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([start.as_str()], |row| {
            Ok(SeriesPoint {
                label: row.get(0)?,
                total_tokens: row.get(1)?,
                prompt_tokens: row.get(2)?,
                completion_tokens: row.get(3)?,
                requests: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut map: HashMap<String, SeriesPoint> = HashMap::new();
    for r in rows {
        if let Ok(p) = r {
            map.insert(p.label.clone(), p);
        }
    }
    let out = labels
        .into_iter()
        .map(|l| {
            map.remove(&l).unwrap_or(SeriesPoint {
                label: l.clone(),
                total_tokens: 0,
                prompt_tokens: 0,
                completion_tokens: 0,
                requests: 0,
            })
        })
        .collect();
    Ok(out)
}

/// Model aggregation. `since` is an optional ISO timestamp filter (NULL = all
/// history) used by the Models page time-range selector.
/// Groups by the RESOLVED canonical model when one is set (user-confirmed
/// alias), so a corrected model appears under its real name with the right cost.
pub fn get_model_stats(
    conn: &Connection,
    since: Option<&str>,
) -> Result<Vec<ModelStat>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(NULLIF(model_canonical,''), NULLIF(model,''), 'Unknown') AS model_key,
                    COALESCE(MAX(provider_resolved), MAX(provider_id)),
                    SUM(total_tokens), SUM(prompt_tokens), SUM(completion_tokens),
                    COUNT(*), COALESCE(SUM(estimated_cost),0),
                    COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                       OR cost_source IN ('unavailable','unknown')
                                      THEN 1 ELSE 0 END),0),
                    MAX(timestamp)
             FROM usage_records
             WHERE (?1 IS NULL OR timestamp >= ?1)
             GROUP BY model_key ORDER BY SUM(total_tokens) DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([since], |row| {
            Ok(ModelStat {
                model: row.get(0)?,
                provider: row.get(1)?,
                total_tokens: row.get(2)?,
                prompt_tokens: row.get(3)?,
                completion_tokens: row.get(4)?,
                requests: row.get(5)?,
                estimated_cost: row.get(6)?,
                unpriced_request_count: row.get(7)?,
                priced_request_count: 0, // computed below
                last_used_at: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut list = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    for stat in list.iter_mut() {
        stat.priced_request_count = stat.requests - stat.unpriced_request_count;
    }
    Ok(list)
}

/// Distinct raw model names present in usage_records (for the model
/// correction UI in Settings). Sorted; empty model excluded.
pub fn get_recorded_models(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT trim(model) AS m FROM usage_records
             WHERE m <> '' ORDER BY m",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Persist user-confirmed model aliases ({raw_lower -> canonical}) and
/// recompute the canonical model + cost for every usage record whose raw
/// model matches an alias key. An empty canonical removes the override
/// (record falls back to its raw model). Never guesses: records not matching
/// an alias key are untouched, and a model with no enabled official/custom
/// price yields NULL cost + 'unavailable' (never 0).
/// Returns the number of recomputed records.
pub fn apply_model_aliases(
    conn: &Connection,
    aliases: &HashMap<String, String>,
) -> Result<i64, String> {
    let json = serde_json::to_string(aliases).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('model_aliases', ?1)",
        params![json],
    )
    .map_err(|e| e.to_string())?;

    let mut updated = 0i64;
    for (raw, canonical) in aliases {
        let canonical = canonical.trim();
        let canonical_opt: Option<&str> = if canonical.is_empty() {
            None
        } else {
            Some(canonical)
        };
        let mut stmt = conn
            .prepare(
                "SELECT id, provider_id, provider_resolved, model,
                        prompt_cache_hit_tokens, prompt_cache_miss_tokens, completion_tokens
                 FROM usage_records
                 WHERE lower(trim(model)) = ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![raw.to_ascii_lowercase()], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (id, provider_id, provider_resolved, model, hit, miss, out) =
                r.map_err(|e| e.to_string())?;
            let price_provider = provider_resolved
                .as_deref()
                .filter(|p| !p.is_empty())
                .unwrap_or(&provider_id);
            let price_model = canonical_opt.unwrap_or(&model);
            let (cost, source) =
                match pricing::estimate_cost(conn, price_provider, price_model, hit, miss, out) {
                    Some((c, _, basis)) => {
                        let s = if basis == "official" { "official" } else { "calculated" };
                        (Some(c), s)
                    }
                    None => (None, "unavailable"),
                };
            conn.execute(
                "UPDATE usage_records
                 SET model_canonical = ?1, estimated_cost = ?2, cost_source = ?3
                 WHERE id = ?4",
                params![canonical_opt, cost, source, id],
            )
            .map_err(|e| e.to_string())?;
            updated += 1;
        }
    }
    Ok(updated)
}

/// Session aggregation derived from usage_records.
///
/// Grouping key: (provider_id, account_id, session_id) — the namespace
/// prevents a session id collision across providers or accounts. Records with
/// session_id = NULL group into a single "Uncategorized" row. Cost follows
/// Phase 3 semantics: SUM ignores NULL and the UI must treat
/// priced_request_count == 0 as N/A (never ¥0). Newest first, capped at 1000
/// sessions so the widget stays light.
pub fn get_sessions(
    conn: &Connection,
    since: Option<&str>,
) -> Result<Vec<SessionSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT provider_id, account_id, session_id,
                    MIN(timestamp), MAX(timestamp),
                    COALESCE(SUM(prompt_tokens),0),
                    COALESCE(SUM(completion_tokens),0),
                    COALESCE(SUM(prompt_cache_hit_tokens),0),
                    COALESCE(SUM(prompt_cache_miss_tokens),0),
                    COALESCE(SUM(reasoning_tokens),0),
                    COALESCE(SUM(total_tokens),0),
                    COUNT(*),
                    COALESCE(SUM(estimated_cost),0),
                    COALESCE(MAX(currency),'CNY'),
                    COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                       OR cost_source IN ('unavailable','unknown')
                                      THEN 1 ELSE 0 END),0),
                    COALESCE(GROUP_CONCAT(DISTINCT usage_source),''),
                    COALESCE(GROUP_CONCAT(DISTINCT model),''),
                    MAX(project_name), MAX(workspace_root), MAX(repository_root),
                    MAX(attribution_confidence), MAX(attribution_source),
                    MAX(session_title)
             FROM usage_records
             WHERE (?1 IS NULL OR timestamp >= ?1)
             GROUP BY provider_id, account_id, session_id
             ORDER BY MAX(timestamp) DESC
             LIMIT 1000",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([since], |row| {
            Ok(SessionSummary {
                provider_id: row.get(0)?,
                account_id: row.get(1)?,
                session_id: row.get(2)?,
                started_at: row.get(3)?,
                last_activity_at: row.get(4)?,
                prompt_tokens: row.get(5)?,
                completion_tokens: row.get(6)?,
                prompt_cache_hit_tokens: row.get(7)?,
                prompt_cache_miss_tokens: row.get(8)?,
                reasoning_tokens: row.get(9)?,
                total_tokens: row.get(10)?,
                requests: row.get(11)?,
                estimated_cost: row.get(12)?,
                currency: row.get(13)?,
                unpriced_request_count: row.get(14)?,
                priced_request_count: 0, // computed below
                sources: row.get(15)?,
                models: row.get(16)?,
                project_name: row.get(17)?,
                workspace_root: row.get(18)?,
                repository_root: row.get(19)?,
                attribution_confidence: row.get(20)?,
                attribution_source: row.get(21)?,
                session_title: row.get(22)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut list = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    for s in list.iter_mut() {
        s.priced_request_count = s.requests - s.unpriced_request_count;
    }
    Ok(list)
}

/// One metadata update for an existing local_transcript record, keyed by the
/// stable request_id. Never inserts, never changes request_id/timestamp/token
/// counts/session_id/usage_source/original provider_id.
#[derive(Debug, Clone)]
pub struct ResolvedUpdate {
    pub request_id: String,
    /// Real model name; empty string = unknown (clears fake names like "codex").
    pub model: String,
    pub model_canonical: Option<String>,
    pub provider_resolved: Option<String>,
    pub provider_confidence: Option<String>,
    pub provider_evidence: Option<String>,
    /// cwd hint for project attribution backfill.
    pub cwd: Option<String>,
    /// Human-readable session title (metadata only).
    pub session_title: Option<String>,
}

/// Idempotent historical backfill: update only existing rows by request_id and
/// recompute cost from the newly resolved provider/model. Re-runnable.
pub fn apply_resolved_updates(
    conn: &Connection,
    updates: &[ResolvedUpdate],
) -> Result<usize, String> {
    let mut updated = 0usize;
    for u in updates {
        // Recompute cost with resolved provider + canonical model and the
        // record's own token counts (pricing never fabricates; example basis
        // yields None -> unavailable).
        let (hit, miss, out): (i64, i64, i64) = conn
            .query_row(
                "SELECT prompt_cache_hit_tokens, prompt_cache_miss_tokens, completion_tokens
                 FROM usage_records WHERE request_id = ?1 AND usage_source = 'local_transcript'",
                [&u.request_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or((0, 0, 0));
        let price_provider = u
            .provider_resolved
            .as_deref()
            .filter(|p| !p.is_empty());
        let price_model = u
            .model_canonical
            .as_deref()
            .filter(|m| !m.is_empty())
            .or_else(|| (!u.model.is_empty()).then_some(u.model.as_str()));
        let (est, source) = match (price_provider, price_model) {
            (Some(p), Some(m)) => match pricing::estimate_cost(conn, p, m, hit, miss, out) {
                Some((cost, _, basis)) => {
                    let s = if basis == "official" { "official" } else { "calculated" };
                    (Some(cost), s.to_string())
                }
                None => (None, "unavailable".to_string()),
            },
            _ => (None, "unavailable".to_string()),
        };
        let p = crate::capture::project::attribute(u.cwd.as_deref());

        let n = conn
            .execute(
                "UPDATE usage_records
                    SET model = ?1,
                        model_canonical = ?2,
                        provider_resolved = ?3,
                        provider_confidence = ?4,
                        provider_evidence = ?5,
                        estimated_cost = ?6,
                        cost_source = ?7,
                        project_id = ?8,
                        project_name = ?9,
                        workspace_root = ?10,
                        repository_root = ?11,
                        attribution_confidence = ?12,
                        attribution_source = ?13,
                        session_title = COALESCE(?14, session_title)
                  WHERE request_id = ?15 AND usage_source = 'local_transcript'",
                rusqlite::params![
                    u.model,
                    u.model_canonical,
                    u.provider_resolved,
                    u.provider_confidence,
                    u.provider_evidence,
                    est,
                    source,
                    p.project_id,
                    p.project_name,
                    p.workspace_root,
                    p.repository_root,
                    Some(p.confidence),
                    if p.source.is_empty() { None } else { Some(p.source) },
                    u.session_title,
                    u.request_id,
                ],
            )
            .map_err(|e| e.to_string())?;
        updated += n;
    }
    Ok(updated)
}

/// "Why is Cost N/A?" buckets across all records.
pub fn get_cost_health(conn: &Connection) -> Result<Vec<crate::models::CostHealthItem>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT
                CASE
                  WHEN cost_source NOT IN ('unavailable','unknown') THEN 'priced'
                  WHEN provider_resolved IS NULL OR provider_resolved = '' THEN 'provider_unknown'
                  WHEN (model_canonical IS NULL OR model_canonical = '')
                       AND (model IS NULL OR model = '') THEN 'model_unknown'
                  WHEN EXISTS (
                        SELECT 1 FROM pricing p
                         WHERE p.enabled = 1 AND p.basis IN ('official','custom')
                           AND p.provider_id = ur.provider_resolved
                           AND p.model = COALESCE(NULLIF(ur.model_canonical,''), ur.model)
                  ) THEN 'priced'
                  WHEN EXISTS (
                        SELECT 1 FROM pricing p
                         WHERE p.enabled = 1
                           AND p.provider_id = ur.provider_resolved
                           AND p.model = COALESCE(NULLIF(ur.model_canonical,''), ur.model)
                  ) THEN 'example_pricing_only'
                  ELSE 'pricing_missing'
                END AS reason,
                COUNT(*)
             FROM usage_records ur
             GROUP BY reason",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(crate::models::CostHealthItem {
                reason: row.get(0)?,
                count: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Daily buckets for the last N days (7/30/90/365). Derived, no new tables.
pub fn get_daily_analytics(conn: &Connection, days: i64) -> Result<Vec<DailyAnalytics>, String> {
    let days = days.clamp(1, 366);
    let start = (chrono::Local::now().date_naive() - chrono::Days::new((days - 1) as u64))
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let mut stmt = conn
        .prepare(
            "SELECT substr(timestamp,1,10) AS day,
                    COALESCE(SUM(total_tokens),0),
                    COALESCE(SUM(estimated_cost),0),
                    COUNT(*),
                    COALESCE(SUM(prompt_cache_hit_tokens),0),
                    COALESCE(SUM(prompt_cache_miss_tokens),0),
                    COALESCE(SUM(reasoning_tokens),0)
             FROM usage_records
             WHERE timestamp >= ?1
             GROUP BY day ORDER BY day",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([start], |row| {
            let hit: i64 = row.get(4)?;
            let miss: i64 = row.get(5)?;
            let rate = if hit + miss > 0 {
                Some(hit as f64 / (hit + miss) as f64)
            } else {
                None
            };
            Ok(DailyAnalytics {
                day: row.get(0)?,
                total_tokens: row.get(1)?,
                estimated_cost: row.get(2)?,
                requests: row.get(3)?,
                cache_hit_tokens: hit,
                cache_miss_tokens: miss,
                reasoning_tokens: row.get(6)?,
                cache_hit_rate: rate,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Top-N ranking by one dimension: provider / model / tool / project.
/// Derived from usage_records; unknown keys are labelled "Unknown".
pub fn get_dimension_ranking(
    conn: &Connection,
    dimension: &str,
    limit: i64,
) -> Result<Vec<DimensionStat>, String> {
    let key_expr = match dimension {
        "model" => "COALESCE(NULLIF(model_canonical,''), NULLIF(model,''), 'Unknown')",
        "tool" => "COALESCE(NULLIF(provider_id,''), 'Unknown')",
        "project" => "COALESCE(project_name, 'Unknown')",
        _ => "COALESCE(NULLIF(provider_resolved,''), NULLIF(provider_id,''), 'Unknown')",
    };
    let sql = format!(
        "SELECT {key_expr} AS key,
                COALESCE(SUM(total_tokens),0),
                COALESCE(SUM(estimated_cost),0),
                COUNT(*),
                COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                   OR cost_source IN ('unavailable','unknown')
                                  THEN 1 ELSE 0 END),0),
                COALESCE(SUM(prompt_cache_hit_tokens),0),
                COALESCE(SUM(prompt_cache_miss_tokens),0)
         FROM usage_records
         GROUP BY key
         ORDER BY SUM(total_tokens) DESC
         LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([limit], |row| {
            let hit: i64 = row.get(5)?;
            let miss: i64 = row.get(6)?;
            let rate = if hit + miss > 0 {
                Some(hit as f64 / (hit + miss) as f64)
            } else {
                None
            };
            Ok(DimensionStat {
                key: row.get(0)?,
                total_tokens: row.get(1)?,
                estimated_cost: row.get(2)?,
                requests: row.get(3)?,
                unpriced_request_count: row.get(4)?,
                priced_request_count: 0,
                cache_hit_rate: rate,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut list = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for s in list.iter_mut() {
        s.priced_request_count = s.requests - s.unpriced_request_count;
    }
    Ok(list)
}

/// Live per-provider stats derived from usage_records (Provider page).
pub fn get_provider_stats(conn: &Connection) -> Result<Vec<ProviderStat>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(NULLIF(provider_resolved,''), NULLIF(provider_id,''), 'Unknown') AS key,
                    COALESCE(SUM(total_tokens),0), COUNT(*), COALESCE(SUM(estimated_cost),0),
                    COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                       OR cost_source IN ('unavailable','unknown')
                                      THEN 1 ELSE 0 END),0),
                    MAX(timestamp), COALESCE(GROUP_CONCAT(DISTINCT usage_source),'')
             FROM usage_records
             GROUP BY key
             ORDER BY SUM(total_tokens) DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let unpriced: i64 = row.get(4)?;
            let requests: i64 = row.get(2)?;
            Ok(ProviderStat {
                provider: row.get(0)?,
                total_tokens: row.get(1)?,
                requests,
                estimated_cost: row.get(3)?,
                unpriced_request_count: unpriced,
                priced_request_count: requests - unpriced,
                last_used_at: row.get(5)?,
                sources: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
/// Compact health snapshot (db version, record counts, cost priced-ness).
pub fn get_diagnostics(conn: &Connection) -> Result<DiagnosticsReport, String> {
    let db_version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let record_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let total_tokens: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_tokens),0) FROM usage_records",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let unpriced_requests: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN estimated_cost IS NULL
                                      OR cost_source IN ('unavailable','unknown')
                                     THEN 1 ELSE 0 END),0)
             FROM usage_records",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(usage_source,''), COUNT(*) FROM usage_records GROUP BY usage_source",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(SourceCount {
                source: r.get(0)?,
                count: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let records_by_source = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    Ok(DiagnosticsReport {
        db_version,
        record_count,
        records_by_source,
        total_tokens,
        priced_requests: record_count - unpriced_requests,
        unpriced_requests,
    })
}

/// Budget / forecast / anomaly snapshot (6G). All derived from usage_records;
/// budget amounts are the user's configured values in the display currency.
pub fn get_budget_status(
    conn: &Connection,
    month_budget: f64,
    week_budget: f64,
    currency: &str,
) -> Result<BudgetStatus, String> {
    let month = get_usage_stats(conn, "this_month")?;
    let week = get_usage_stats(conn, "this_week")?;
    let today = get_usage_stats(conn, "today")?;
    let daily = get_daily_analytics(conn, 8)?;
    let now = chrono::Local::now();
    let today_str = now.format("%Y-%m-%d").to_string();
    let prev: Vec<f64> = daily
        .iter()
        .filter(|d| d.day != today_str)
        .map(|d| d.estimated_cost)
        .collect();
    let avg = if prev.is_empty() {
        0.0
    } else {
        prev.iter().sum::<f64>() / prev.len() as f64
    };
    let anomaly =
        avg > 0.0 && today.estimated_cost > avg * 2.0 && today.estimated_cost >= 0.1;

    let month_days = days_in_month(now.year(), now.month());
    let elapsed = now.day() as f64;
    let month_used = month.estimated_cost;
    let forecast = if elapsed > 0.0 {
        month_used / elapsed * month_days as f64
    } else {
        month_used
    };

    let pct = |used: f64, budget: f64| if budget > 0.0 { Some(used / budget * 100.0) } else { None };
    let forecast_exhaust_date = if month_budget > 0.0 && month_used > 0.0 && forecast > month_budget
    {
        let per_day = month_used / elapsed;
        let day = (month_budget / per_day).ceil() as i64;
        if day <= month_days as i64 {
            Some(format!("{:04}-{:02}-{:02}", now.year(), now.month(), day))
        } else {
            None
        }
    } else {
        None
    };

    Ok(BudgetStatus {
        currency: currency.to_string(),
        month_used,
        month_budget,
        month_percent: pct(month_used, month_budget),
        week_used: week.estimated_cost,
        week_budget,
        week_percent: pct(week.estimated_cost, week_budget),
        forecast_month_end: forecast,
        forecast_percent: pct(forecast, month_budget),
        forecast_exhaust_date,
        anomaly_flagged: anomaly,
        anomaly_reason: if anomaly {
            Some(format!(
                "今日支出 {:.2} {}，是近 7 天日均的 2 倍以上，请留意。",
                today.estimated_cost, currency
            ))
        } else {
            None
        },
        month_unpriced_requests: month.unpriced_request_count,
    })
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).unwrap();
    first.pred_opt().unwrap().day()
}

pub fn get_recent_records(conn: &Connection, limit: i64) -> Result<Vec<UsageRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, timestamp, request_id, model, prompt_tokens, completion_tokens,
                    total_tokens, prompt_cache_hit_tokens, prompt_cache_miss_tokens,
                    reasoning_tokens, estimated_cost, currency, status,
                    provider_id, account_id, session_id, usage_source, cost_source,
                    provider_resolved, provider_confidence, provider_evidence, model_canonical,
                    project_id, project_name, workspace_root, repository_root,
                    attribution_confidence, attribution_source, session_title
             FROM usage_records ORDER BY id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([limit], |row| {
            Ok(UsageRecord {
                id: row.get(0)?,
                timestamp: row.get(1)?,
                request_id: row.get(2)?,
                model: row.get(3)?,
                prompt_tokens: row.get(4)?,
                completion_tokens: row.get(5)?,
                total_tokens: row.get(6)?,
                prompt_cache_hit_tokens: row.get(7)?,
                prompt_cache_miss_tokens: row.get(8)?,
                reasoning_tokens: row.get(9)?,
                estimated_cost: row.get(10)?,
                currency: row.get(11)?,
                status: row.get(12)?,
                provider_id: row.get(13)?,
                account_id: row.get(14)?,
                session_id: row.get(15)?,
                usage_source: row.get(16)?,
                cost_source: row.get(17)?,
                provider_resolved: row.get(18)?,
                provider_confidence: row.get(19)?,
                provider_evidence: row.get(20)?,
                model_canonical: row.get(21)?,
                project_id: row.get(22)?,
                project_name: row.get(23)?,
                workspace_root: row.get(24)?,
                repository_root: row.get(25)?,
                attribution_confidence: row.get(26)?,
                attribution_source: row.get(27)?,
                session_title: row.get(28)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Request-level timeline for one session (Phase 7 Session detail). The
/// grouping key mirrors `get_sessions`: (provider_id, account_id, session_id).
/// session_id may be empty / "uncategorized" to mean NULL.
pub fn get_session_records(
    conn: &Connection,
    provider_id: &str,
    account_id: &str,
    session_id: &str,
    limit: i64,
) -> Result<Vec<UsageRecord>, String> {
    let (sql_session, limit_param) = if session_id.is_empty() || session_id == "uncategorized" {
        ("session_id IS NULL", "?3".to_string())
    } else {
        ("session_id = ?3", "?4".to_string())
    };
    let sql = format!(
        "SELECT id, timestamp, request_id, model, prompt_tokens, completion_tokens,
                total_tokens, prompt_cache_hit_tokens, prompt_cache_miss_tokens,
                reasoning_tokens, estimated_cost, currency, status,
                provider_id, account_id, session_id, usage_source, cost_source,
                provider_resolved, provider_confidence, provider_evidence, model_canonical,
                project_id, project_name, workspace_root, repository_root,
                attribution_confidence, attribution_source, session_title
         FROM usage_records
         WHERE provider_id = ?1 AND account_id = ?2 AND {sql_session}
         ORDER BY timestamp ASC
         LIMIT {limit_param}"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let params: Vec<&dyn rusqlite::ToSql> = if session_id.is_empty() || session_id == "uncategorized" {
        vec![
            &provider_id as &dyn rusqlite::ToSql,
            &account_id as &dyn rusqlite::ToSql,
            &limit as &dyn rusqlite::ToSql,
        ]
    } else {
        vec![
            &provider_id as &dyn rusqlite::ToSql,
            &account_id as &dyn rusqlite::ToSql,
            &session_id as &dyn rusqlite::ToSql,
            &limit as &dyn rusqlite::ToSql,
        ]
    };
    let rows = stmt
        .query_map(params.as_slice(), |row| map_usage_row(row))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

fn map_usage_row(row: &rusqlite::Row) -> rusqlite::Result<UsageRecord> {
    Ok(UsageRecord {
        id: row.get(0)?,
        timestamp: row.get(1)?,
        request_id: row.get(2)?,
        model: row.get(3)?,
        prompt_tokens: row.get(4)?,
        completion_tokens: row.get(5)?,
        total_tokens: row.get(6)?,
        prompt_cache_hit_tokens: row.get(7)?,
        prompt_cache_miss_tokens: row.get(8)?,
        reasoning_tokens: row.get(9)?,
        estimated_cost: row.get(10)?,
        currency: row.get(11)?,
        status: row.get(12)?,
        provider_id: row.get(13)?,
        account_id: row.get(14)?,
        session_id: row.get(15)?,
        usage_source: row.get(16)?,
        cost_source: row.get(17)?,
        provider_resolved: row.get(18)?,
        provider_confidence: row.get(19)?,
        provider_evidence: row.get(20)?,
        model_canonical: row.get(21)?,
        project_id: row.get(22)?,
        project_name: row.get(23)?,
        workspace_root: row.get(24)?,
        repository_root: row.get(25)?,
        session_title: row.get(28)?,
        attribution_confidence: row.get(26)?,
        attribution_source: row.get(27)?,
    })
}

pub fn clear_usage_history(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM usage_records", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn today_total_tokens(conn: &Connection) -> Result<i64, String> {
    let start = period_start("today").unwrap();
    conn.query_row(
        "SELECT COALESCE(SUM(total_tokens),0) FROM usage_records WHERE timestamp >= ?1",
        [start],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

// ---------- Balance snapshot (survives restarts & offline) ----------

/// Balance snapshots are stored per account so switching the active account
/// never shows another account's cached balance. The legacy "default" account
/// keeps the original global keys so already-cached data stays readable.
fn balance_keys(account_id: &str) -> (String, String) {
    if account_id.is_empty() || account_id == "default" {
        ("last_balance_json".to_string(), "last_balance_at".to_string())
    } else {
        (
            format!("last_balance_json:{account_id}"),
            format!("last_balance_at:{account_id}"),
        )
    }
}

pub fn save_balance_snapshot(
    conn: &Connection,
    account_id: &str,
    data: &BalanceData,
) -> Result<(), String> {
    let json = serde_json::to_string(data).map_err(|e| e.to_string())?;
    let (json_key, at_key) = balance_keys(account_id);
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![json_key, json],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        rusqlite::params![at_key, now_iso()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_balance_snapshot(
    conn: &Connection,
    account_id: &str,
) -> (Option<BalanceData>, Option<String>) {
    let (json_key, at_key) = balance_keys(account_id);
    let json: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [json_key],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let at: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [at_key],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let data = json.and_then(|j| serde_json::from_str::<BalanceData>(&j).ok());
    (data, at)
}

/// Stable per-install device id (created on first use, stored in app_settings).
pub fn get_or_create_device_id(conn: &Connection) -> String {
    let existing: Option<String> = conn
        .query_row("SELECT value FROM app_settings WHERE key='device_id'", [], |r| r.get(0))
        .ok();
    if let Some(id) = existing {
        if !id.is_empty() {
            return id;
        }
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let _ = conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('device_id', ?1)",
        [&id],
    );
    id
}

/// Device display name (defaults to the Windows computer name).
pub fn get_or_create_device_name(conn: &Connection) -> String {
    let existing: Option<String> = conn
        .query_row("SELECT value FROM app_settings WHERE key='device_name'", [], |r| r.get(0))
        .ok();
    if let Some(n) = existing {
        if !n.is_empty() {
            return n;
        }
    }
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "My PC".into());
    let _ = conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('device_name', ?1)",
        [&name],
    );
    name
}

pub fn set_device_name(conn: &Connection, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("设备名不能为空".into());
    }
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('device_name', ?1)",
        [name],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Export ----------

pub fn export_usage(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let records = get_recent_records(conn, i64::MAX)?;
    export_records(conn, path, format, &records)
}

/// Incremental export: only records inserted after the last export cursor are
/// written; when nothing is new the file is NOT rewritten (no-op). Cursor is
/// stored in app_settings (`last_export_id`).
pub fn export_usage_incremental(
    conn: &Connection,
    path: &str,
    format: &str,
) -> Result<ExportResult, String> {
    let last_id: i64 = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'last_export_id'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut stmt = conn
        .prepare(
            "SELECT id, timestamp, request_id, model, prompt_tokens, completion_tokens,
                    total_tokens, prompt_cache_hit_tokens, prompt_cache_miss_tokens,
                    reasoning_tokens, estimated_cost, currency, status,
                    provider_id, account_id, session_id, usage_source, cost_source,
                    provider_resolved, provider_confidence, provider_evidence, model_canonical,
                    project_id, project_name, workspace_root, repository_root,
                    attribution_confidence, attribution_source, session_title
             FROM usage_records WHERE id > ?1 ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([last_id], |row| {
            Ok(UsageRecord {
                id: row.get(0)?,
                timestamp: row.get(1)?,
                request_id: row.get(2)?,
                model: row.get(3)?,
                prompt_tokens: row.get(4)?,
                completion_tokens: row.get(5)?,
                total_tokens: row.get(6)?,
                prompt_cache_hit_tokens: row.get(7)?,
                prompt_cache_miss_tokens: row.get(8)?,
                reasoning_tokens: row.get(9)?,
                estimated_cost: row.get(10)?,
                currency: row.get(11)?,
                status: row.get(12)?,
                provider_id: row.get(13)?,
                account_id: row.get(14)?,
                session_id: row.get(15)?,
                usage_source: row.get(16)?,
                cost_source: row.get(17)?,
                provider_resolved: row.get(18)?,
                provider_confidence: row.get(19)?,
                provider_evidence: row.get(20)?,
                model_canonical: row.get(21)?,
                project_id: row.get(22)?,
                project_name: row.get(23)?,
                workspace_root: row.get(24)?,
                repository_root: row.get(25)?,
                attribution_confidence: row.get(26)?,
                attribution_source: row.get(27)?,
                session_title: row.get(28)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let records: Vec<UsageRecord> = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    if records.is_empty() {
        return Ok(ExportResult {
            path: path.to_string(),
            records: 0,
            skipped: true,
        });
    }
    let new_last = records.last().map(|r| r.id).unwrap_or(last_id);
    let count = export_records(conn, path, format, &records)?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('last_export_id', ?1)",
        [new_last.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(ExportResult {
        path: path.to_string(),
        records: count,
        skipped: false,
    })
}

/// One auto-export pass (used by the background timer). Returns
/// `Ok(Some(n))` when new records were written, `Ok(None)` when auto-export is
/// disabled, no path is configured, or there was nothing new (file untouched).
pub fn run_auto_export(
    conn: &Connection,
    settings: &crate::models::AppSettings,
) -> Result<Option<usize>, String> {
    if !settings.auto_export_enabled || settings.auto_export_path.trim().is_empty() {
        return Ok(None);
    }
    let result = export_usage_incremental(
        conn,
        &settings.auto_export_path,
        &settings.auto_export_format,
    )?;
    if result.skipped {
        Ok(None)
    } else {
        Ok(Some(result.records))
    }
}

/// Write a set of records in the unified metadata-only schema.
fn export_records(
    _conn: &Connection,
    path: &str,
    format: &str,
    records: &[UsageRecord],
) -> Result<usize, String> {
    let count = records.len();
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}id,timestamp,request_id,model,model_canonical,provider_id,provider_resolved,project_name,session_id,usage_source,cost_source,prompt_tokens,completion_tokens,total_tokens,prompt_cache_hit_tokens,prompt_cache_miss_tokens,reasoning_tokens,estimated_cost,currency,status\n");
        for r in records {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                r.id,
                r.timestamp,
                csv_escape(&r.request_id),
                csv_escape(&r.model),
                csv_escape(&r.model_canonical.clone().unwrap_or_default()),
                csv_escape(&r.provider_id),
                csv_escape(&r.provider_resolved.clone().unwrap_or_default()),
                csv_escape(&r.project_name.clone().unwrap_or_default()),
                csv_escape(&r.session_id.clone().unwrap_or_default()),
                csv_escape(&r.usage_source),
                csv_escape(&r.cost_source),
                r.prompt_tokens,
                r.completion_tokens,
                r.total_tokens,
                r.prompt_cache_hit_tokens,
                r.prompt_cache_miss_tokens,
                r.reasoning_tokens,
                r.estimated_cost
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                r.currency,
                csv_escape(&r.status),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        let json = serde_json::json!({
            "schema_version": 2,
            "exported_at": now_iso(),
            "metadata_only": true,
            "incremental": true,
            "records": records,
        });
        let json = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())?;
    }
    Ok(count)
}


// ---------- Export aggregate views (sessions / models / costs / projects) ----------

/// Shared JSON writer for aggregate export rows (metadata-only).
fn write_aggregate_json<T: serde::Serialize>(
    path: &str,
    schema: &str,
    rows: &[T],
) -> Result<usize, String> {
    let json = serde_json::json!({
        "schema": schema,
        "app": "TokenPulse",
        "exported_at": now_iso(),
        "metadata_only": true,
        "rows": rows,
    });
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(rows.len())
}

/// Export the session aggregation (same view as the Sessions page).
pub fn export_sessions(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = get_sessions(conn, None)?;
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}session_id,provider_id,account_id,project_name,started_at,last_activity_at,requests,prompt_tokens,completion_tokens,prompt_cache_hit_tokens,prompt_cache_miss_tokens,reasoning_tokens,total_tokens,estimated_cost,currency,priced_request_count,unpriced_request_count,sources,models\n");
        for s in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape(&s.session_id.clone().unwrap_or_default()),
                csv_escape(&s.provider_id),
                csv_escape(&s.account_id),
                csv_escape(&s.project_name.clone().unwrap_or_default()),
                csv_escape(&s.started_at),
                csv_escape(&s.last_activity_at),
                s.requests,
                s.prompt_tokens,
                s.completion_tokens,
                s.prompt_cache_hit_tokens,
                s.prompt_cache_miss_tokens,
                s.reasoning_tokens,
                s.total_tokens,
                s.estimated_cost,
                csv_escape(&s.currency),
                s.priced_request_count,
                s.unpriced_request_count,
                csv_escape(&s.sources),
                csv_escape(&s.models),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-sessions", &rows);
    }
    Ok(rows.len())
}

/// Export the model aggregation (same view as the Models page).
pub fn export_models(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = get_model_stats(conn, None)?;
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}model,provider,total_tokens,prompt_tokens,completion_tokens,requests,estimated_cost,priced_request_count,unpriced_request_count,last_used_at\n");
        for m in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape(&m.model),
                csv_escape(&m.provider),
                m.total_tokens,
                m.prompt_tokens,
                m.completion_tokens,
                m.requests,
                m.estimated_cost,
                m.priced_request_count,
                m.unpriced_request_count,
                csv_escape(&m.last_used_at.clone().unwrap_or_default()),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-models", &rows);
    }
    Ok(rows.len())
}

/// Export daily cost analytics (last 366 days), one row per day.
pub fn export_costs(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = get_daily_analytics(conn, 366)?;
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}day,total_tokens,estimated_cost,requests,cache_hit_tokens,cache_miss_tokens,reasoning_tokens,cache_hit_rate\n");
        for d in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                csv_escape(&d.day),
                d.total_tokens,
                d.estimated_cost,
                d.requests,
                d.cache_hit_tokens,
                d.cache_miss_tokens,
                d.reasoning_tokens,
                d.cache_hit_rate.map(|r| format!("{r:.4}")).unwrap_or_default(),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-costs", &rows);
    }
    Ok(rows.len())
}

/// Export the subscription list with month usage cost (metadata-only).
pub fn export_subscriptions(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let defs = crate::subscriptions::load_subscriptions(conn);
    let rows = crate::subscriptions::summarize(conn, &defs)?;
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}provider_id,account_id,plan,price,currency,start_date,renewal_date,expiration_date,duration_days,month_usage_cost,month_usage_currency,break_even_multiple\n");
        for s in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape(&s.def.provider_id),
                csv_escape(&s.def.account_id),
                csv_escape(&s.def.plan),
                s.def.price,
                csv_escape(&s.def.currency),
                csv_escape(&s.def.start_date.clone().unwrap_or_default()),
                csv_escape(&s.def.renewal_date.clone().unwrap_or_default()),
                csv_escape(&s.def.expiration_date.clone().unwrap_or_default()),
                s.def.duration_days.map(|d| d.to_string()).unwrap_or_default(),
                s.month_usage_cost,
                csv_escape(&s.month_usage_currency),
                s.break_even_multiple.map(|m| format!("{m:.3}")).unwrap_or_default(),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-subscriptions", &rows);
    }
    Ok(rows.len())
}

/// Export the provider registry (metadata only).
pub fn export_providers(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = crate::providers::load_providers(conn);
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}id,name,api_type,base_url,default_model,enabled,builtin\n");
        for p in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_escape(&p.id),
                csv_escape(&p.name),
                csv_escape(&p.api_type),
                csv_escape(&p.base_url),
                csv_escape(&p.default_model),
                p.enabled,
                p.builtin,
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-providers", &rows);
    }
    Ok(rows.len())
}

/// Export the account registry (metadata only).
pub fn export_accounts(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = crate::accounts::load_accounts(conn);
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}id,name\n");
        for a in &rows {
            wtr.push_str(&format!("{},{}\n", csv_escape(&a.id), csv_escape(&a.name)));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-accounts", &rows);
    }
    Ok(rows.len())
}
/// Export the project ranking (tokens + cost per project).
pub fn export_projects(conn: &Connection, path: &str, format: &str) -> Result<usize, String> {
    let rows = get_dimension_ranking(conn, "project", 100_000)?;
    if format.eq_ignore_ascii_case("csv") {
        let mut wtr = String::new();
        wtr.push_str("\u{feff}project,total_tokens,estimated_cost,requests,priced_request_count,unpriced_request_count,cache_hit_rate\n");
        for p in &rows {
            wtr.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_escape(&p.key),
                p.total_tokens,
                p.estimated_cost,
                p.requests,
                p.priced_request_count,
                p.unpriced_request_count,
                p.cache_hit_rate.map(|r| format!("{r:.4}")).unwrap_or_default(),
            ));
        }
        std::fs::write(path, wtr).map_err(|e| e.to_string())?;
    } else {
        return write_aggregate_json(path, "tokenpulse-projects", &rows);
    }
    Ok(rows.len())
}
fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

// ---------- Snapshot export / import (6J, local-only, default off) ----------

/// Write a full metadata-only snapshot (usage records + pricing) to a JSON
/// file the user can move between their own devices manually. NEVER includes
/// API keys, prompt/response bodies or any credentials; no network transfer.
pub fn export_snapshot(conn: &Connection, path: &str) -> Result<SnapshotResult, String> {
    let records = get_recent_records(conn, i64::MAX)?;
    let pricing = crate::pricing::load(conn)?;
    let json = serde_json::json!({
        "schema": "tokenpulse-snapshot",
        "version": 1,
        "app": "TokenPulse",
        "exported_at": now_iso(),
        "metadata_only": true,
        "records": records,
        "pricing": pricing,
    });
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    let records_len = records.len();
    let pricing_len = pricing.len();
    Ok(SnapshotResult {
        path: path.to_string(),
        records: records_len,
        skipped_records: 0,
        pricing: pricing_len,
        empty: records_len == 0 && pricing_len == 0,
    })
}

/// Import a snapshot produced by `export_snapshot`. SAFE BY DESIGN:
/// - only inserts usage records whose request_id is NOT already present;
/// - never deletes or overwrites existing records;
/// - pricing rows are added only when the (provider_id, model, currency) key
///   is missing, so local edits are never clobbered;
/// - settings are intentionally NOT imported (per-machine preferences).
pub fn import_snapshot(conn: &Connection, path: &str) -> Result<SnapshotResult, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if v.get("schema").and_then(|s| s.as_str()) != Some("tokenpulse-snapshot") {
        return Err("不是 TokenPulse 快照文件".into());
    }

    let mut imported = 0usize;
    let mut skipped = 0usize;
    if let Some(records) = v.get("records").and_then(|r| r.as_array()) {
        for rv in records {
            let rec: UsageRecord = serde_json::from_value(rv.clone()).map_err(|e| e.to_string())?;
            if rec.request_id.is_empty() {
                skipped += 1;
                continue;
            }
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM usage_records WHERE request_id = ?1",
                    [&rec.request_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists > 0 {
                skipped += 1;
                continue;
            }
            insert_usage_record(conn, &usage_record_to_input(&rec))?;
            imported += 1;
        }
    }

    let mut pricing_imported = 0usize;
    if let Some(rows) = v.get("pricing").and_then(|p| p.as_array()) {
        for pv in rows {
            let e: PricingEntry = serde_json::from_value(pv.clone()).map_err(|e| e.to_string())?;
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pricing WHERE provider_id = ?1 AND model = ?2 AND currency = ?3",
                    params![e.provider_id, e.model, e.currency],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists > 0 {
                continue;
            }
            conn.execute(
                "INSERT INTO pricing(provider_id, model, input_cache_hit, input_cache_miss,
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
            pricing_imported += 1;
        }
    }

    Ok(SnapshotResult {
        path: path.to_string(),
        records: imported,
        skipped_records: skipped,
        pricing: pricing_imported,
        empty: imported == 0 && pricing_imported == 0,
    })
}

/// Convert a stored UsageRecord back into an insert input (cwd is not stored,
/// so it is left None; all other metadata is preserved verbatim).
fn usage_record_to_input(r: &UsageRecord) -> UsageRecordInput {
    UsageRecordInput {
        timestamp: Some(r.timestamp.clone()),
        request_id: r.request_id.clone(),
        model: r.model.clone(),
        model_canonical: r.model_canonical.clone(),
        provider_resolved: r.provider_resolved.clone(),
        provider_confidence: r.provider_confidence.clone(),
        provider_evidence: r.provider_evidence.clone(),
        cwd: None,
        project_id: r.project_id.clone(),
        project_name: r.project_name.clone(),
        workspace_root: r.workspace_root.clone(),
        repository_root: r.repository_root.clone(),
        attribution_confidence: r.attribution_confidence.clone(),
        attribution_source: r.attribution_source.clone(),
        prompt_tokens: r.prompt_tokens,
        completion_tokens: r.completion_tokens,
        total_tokens: r.total_tokens,
        prompt_cache_hit_tokens: r.prompt_cache_hit_tokens,
        prompt_cache_miss_tokens: r.prompt_cache_miss_tokens,
        reasoning_tokens: r.reasoning_tokens,
        estimated_cost: r.estimated_cost,
        currency: Some(r.currency.clone()),
        status: r.status.clone(),
        provider_id: r.provider_id.clone(),
        account_id: r.account_id.clone(),
        session_id: r.session_id.clone(),
        session_title: r.session_title.clone(),
        usage_source: r.usage_source.clone(),
        cost_source: r.cost_source.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BalanceInfo;
    use crate::models::UsageRecordInput;

    fn mem_db_v1() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn
    }

    fn mem_db_v2() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_1).unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn
    }

    fn mem_db_fresh() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn
    }

    fn insert_legacy(conn: &Connection, model: &str, cost: f64) {
        conn.execute(
            "INSERT INTO usage_records
                (timestamp, request_id, model, prompt_tokens, completion_tokens, total_tokens,
                 prompt_cache_hit_tokens, prompt_cache_miss_tokens, reasoning_tokens,
                 estimated_cost, currency, status)
             VALUES ('2026-08-01T10:00:00', 'req-1', ?1, 10, 20, 30, 5, 5, 0, ?2, 'CNY', 'proxy')",
            params![model, cost],
        )
        .unwrap();
    }

    fn table_info(conn: &Connection, table: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
    }

    fn base_input(model: &str) -> UsageRecordInput {
        UsageRecordInput {
            timestamp: None,
            request_id: "req-x".into(),
            model: model.into(),
            model_canonical: None,
            provider_resolved: None,
            provider_confidence: None,
            provider_evidence: None,
            cwd: None,
            project_id: None,
            project_name: None,
            workspace_root: None,
            repository_root: None,
            attribution_confidence: None,
            attribution_source: None,
            prompt_tokens: 1000,
            completion_tokens: 500,
            total_tokens: 1500,
            prompt_cache_hit_tokens: 400,
            prompt_cache_miss_tokens: 600,
            reasoning_tokens: 0,
            estimated_cost: None,
            currency: None,
            status: "ok".into(),
            provider_id: "deepseek".into(),
            account_id: "default".into(),
            session_id: None,
            session_title: None,
            usage_source: "local_proxy".into(),
            cost_source: String::new(),
        }
    }

    fn session_input(
        session: Option<&str>,
        provider: &str,
        account: &str,
        ts: &str,
    ) -> UsageRecordInput {
        let mut r = base_input("deepseek-chat");
        r.timestamp = Some(ts.into());
        r.session_id = session.map(|s| s.to_string());
        r.provider_id = provider.into();
        r.account_id = account.into();
        r
    }

    fn seed_custom_price(conn: &Connection, provider: &str, model: &str) {
        conn.execute(
            "INSERT OR REPLACE INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis, enabled)
             VALUES (?1, ?2, 0.2, 2.0, 3.0, 'CNY', 'custom', 1)",
            params![provider, model],
        )
        .unwrap();
    }

    #[test]
    fn fresh_db_reaches_v3_with_new_columns() {
        let conn = mem_db_fresh();
        assert_eq!(version(&conn), 6);
        let cols = table_info(&conn, "usage_records");
        for c in [
            "provider_id",
            "account_id",
            "session_id",
            "session_title",
            "usage_source",
            "cost_source",
            "provider_resolved",
            "provider_confidence",
            "provider_evidence",
            "model_canonical",
            "project_id",
            "project_name",
            "workspace_root",
            "repository_root",
            "attribution_confidence",
            "attribution_source",
        ] {
            assert!(cols.iter().any(|x| x == c), "missing column {c}");
        }
        let pcols = table_info(&conn, "pricing");
        for c in ["provider_id", "basis", "effective_from", "enabled"] {
            assert!(pcols.iter().any(|x| x == c), "missing pricing column {c}");
        }
    }

    #[test]
    fn v1_upgrade_preserves_data_and_relabels_zero_cost() {
        let conn = mem_db_v1();
        // Simulate an existing v1 database that already has pricing data
        // (old schema, before provider_id existed).
        conn.execute(
            "INSERT INTO pricing(model, input_cache_hit, input_cache_miss, output, currency)
             VALUES ('deepseek-chat', 0.2, 2.0, 3.0, 'CNY')",
            [],
        )
        .unwrap();
        insert_legacy(&conn, "deepseek-chat", 0.0); // priced model, 0 cost -> unknown
        insert_legacy(&conn, "some-unknown-model", 0.0); // unpriced -> unavailable/NULL
        insert_legacy(&conn, "deepseek-chat", 1.5); // computed cost kept

        migrate(&conn).unwrap();

        assert_eq!(version(&conn), 6);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3, "existing rows must be preserved");

        let rows = get_recent_records(&conn, 10).unwrap();
        let unknown = rows.iter().find(|r| r.model == "some-unknown-model").unwrap();
        assert_eq!(unknown.estimated_cost, None);
        assert_eq!(unknown.cost_source, "unavailable");
        assert_eq!(unknown.provider_id, "deepseek");
        assert_eq!(unknown.account_id, "default");
        assert_eq!(unknown.usage_source, "local_proxy");
        assert_eq!(unknown.session_id, None);

        let priced_zero = rows
            .iter()
            .find(|r| r.model == "deepseek-chat" && r.estimated_cost == Some(0.0))
            .unwrap();
        assert_eq!(priced_zero.cost_source, "unknown", "ambiguous legacy 0 cost");

        let computed = rows
            .iter()
            .find(|r| r.model == "deepseek-chat" && r.estimated_cost == Some(1.5))
            .unwrap();
        assert_eq!(computed.cost_source, "calculated");
    }

    #[test]
    fn v2_upgrade_preserves_data() {
        let conn = mem_db_v2();
        conn.execute(
            "INSERT INTO usage_records
                (timestamp, request_id, model, total_tokens, estimated_cost, status, source)
             VALUES ('2026-08-02T10:00:00', 'req-2', 'deepseek-chat', 100, 0.25, 'proxy-stream', 'proxy')",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        assert_eq!(version(&conn), 6);
        let rows = get_recent_records(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].request_id, "req-2");
        assert_eq!(rows[0].estimated_cost, Some(0.25));
        assert_eq!(rows[0].cost_source, "calculated");
    }

    #[test]
    fn migration_is_idempotent() {
        let conn = mem_db_fresh();
        insert_legacy(&conn, "deepseek-chat", 0.1);
        migrate(&conn).unwrap(); // re-run on an already-v3 database
        assert_eq!(version(&conn), 6);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn insert_known_model_calculates_cost() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        let id = insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].id, id);
        assert!(rows[0].estimated_cost.unwrap() > 0.0);
        assert_eq!(rows[0].cost_source, "calculated");
        assert_eq!(rows[0].usage_source, "local_proxy");
        assert_eq!(rows[0].provider_id, "deepseek");
        assert_eq!(rows[0].session_id, None);
    }

    #[test]
    fn insert_unknown_model_is_unavailable() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        insert_usage_record(&conn, &base_input("no-such-model-v9")).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].estimated_cost, None);
        assert_eq!(rows[0].cost_source, "unavailable");
    }

    #[test]
    fn insert_explicit_cost_and_sources() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut input = base_input("deepseek-chat");
        input.estimated_cost = Some(1.23);
        input.cost_source = "official".to_string();
        input.usage_source = "imported".to_string();
        input.session_id = Some("hint-session-1".to_string());
        insert_usage_record(&conn, &input).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].estimated_cost, Some(1.23));
        assert_eq!(rows[0].cost_source, "official");
        assert_eq!(rows[0].usage_source, "imported");
        assert_eq!(rows[0].session_id.as_deref(), Some("hint-session-1"));
    }

    #[test]
    fn pricing_provider_namespacing() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        conn.execute(
            "INSERT INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency)
             VALUES ('openai', 'model-x', 1.0, 2.0, 3.0, 'USD')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency)
             VALUES ('deepseek', 'model-x', 0.1, 0.2, 0.3, 'CNY')",
            [],
        )
        .unwrap();
        let d = crate::pricing::get_price(&conn, "deepseek", "model-x").unwrap();
        assert_eq!(d.input_cache_miss, 0.2);
        let o = crate::pricing::get_price(&conn, "openai", "model-x").unwrap();
        assert_eq!(o.currency, "USD");
        assert!(crate::pricing::get_price(&conn, "deepseek", "deepseek-chat").is_some());
    }

    #[test]
    fn stats_distinguish_priced_vs_unpriced() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");

        // 1 priced (calculated) + 1 unavailable (NULL) + 1 legacy unknown (0 cost)
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        insert_usage_record(&conn, &base_input("no-such-model-v9")).unwrap();
        conn.execute(
            "INSERT INTO usage_records
                (timestamp, request_id, model, total_tokens, estimated_cost, currency, status,
                 provider_id, account_id, usage_source, cost_source)
             VALUES ('2026-08-03T10:00:00', 'legacy-1', 'deepseek-chat', 10, 0, 'CNY', 'proxy',
                     'deepseek', 'default', 'local_proxy', 'unknown')",
            [],
        )
        .unwrap();

        let stats = get_usage_stats(&conn, "all_time").unwrap();
        assert_eq!(stats.requests, 3);
        assert_eq!(stats.priced_request_count, 1);
        assert_eq!(stats.unpriced_request_count, 2);
        // SUM ignores NULL; legacy 0 does not inflate the total
        let priced_cost = stats.estimated_cost;
        assert!(priced_cost > 0.0);

        let models = get_model_stats(&conn, None).unwrap();
        let chat = models.iter().find(|m| m.model == "deepseek-chat").unwrap();
        assert_eq!(chat.requests, 2);
        assert_eq!(chat.priced_request_count, 1);
        assert_eq!(chat.unpriced_request_count, 1);
    }

    #[test]
    fn sessions_aggregate_one_session_from_many_records() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        let mut a = session_input(Some("s1"), "deepseek", "default", "2026-08-14T09:00:00");
        a.total_tokens = 1000;
        a.prompt_tokens = 700;
        a.completion_tokens = 300;
        a.prompt_cache_hit_tokens = 200;
        a.prompt_cache_miss_tokens = 0;
        insert_usage_record(&conn, &a).unwrap();
        let mut b = session_input(Some("s1"), "deepseek", "default", "2026-08-14T10:00:00");
        b.total_tokens = 2000;
        b.prompt_tokens = 1000;
        b.completion_tokens = 1000;
        b.prompt_cache_miss_tokens = 1000;
        b.prompt_cache_hit_tokens = 0;
        insert_usage_record(&conn, &b).unwrap();

        let sessions = get_sessions(&conn, None).unwrap();
        assert_eq!(sessions.len(), 1);
        let s = &sessions[0];
        assert_eq!(s.session_id.as_deref(), Some("s1"));
        assert_eq!(s.requests, 2);
        assert_eq!(s.total_tokens, 3000);
        assert_eq!(s.prompt_tokens, 1700);
        assert_eq!(s.completion_tokens, 1300);
        assert_eq!(s.prompt_cache_hit_tokens, 200);
        assert_eq!(s.prompt_cache_miss_tokens, 1000);
        assert_eq!(s.started_at, "2026-08-14T09:00:00");
        assert_eq!(s.last_activity_at, "2026-08-14T10:00:00");
        assert!(s.estimated_cost > 0.0);
        assert_eq!(s.priced_request_count, 2);
        assert_eq!(s.unpriced_request_count, 0);
        assert!(s.sources.contains("local_proxy"));
    }

    #[test]
    fn sessions_do_not_mix_and_namespace_by_provider_and_account() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        insert_usage_record(&conn, &session_input(Some("same"), "deepseek", "default", "2026-08-14T09:00:00")).unwrap();
        insert_usage_record(&conn, &session_input(Some("same"), "deepseek", "acc2", "2026-08-14T09:10:00")).unwrap();
        insert_usage_record(&conn, &session_input(Some("same"), "anthropic", "default", "2026-08-14T09:20:00")).unwrap();
        insert_usage_record(&conn, &session_input(Some("other"), "deepseek", "default", "2026-08-14T09:30:00")).unwrap();

        let sessions = get_sessions(&conn, None).unwrap();
        assert_eq!(sessions.len(), 4, "same session_id must NOT collide across provider/account");
        let keys: Vec<_> = sessions
            .iter()
            .map(|s| (s.provider_id.as_str(), s.account_id.as_str(), s.session_id.as_deref()))
            .collect();
        for k in [
            ("deepseek", "default", Some("same")),
            ("deepseek", "acc2", Some("same")),
            ("anthropic", "default", Some("same")),
            ("deepseek", "default", Some("other")),
        ] {
            assert!(keys.contains(&k), "missing {k:?}");
        }
    }

    #[test]
    fn null_session_groups_into_uncategorized() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        insert_usage_record(&conn, &session_input(None, "deepseek", "default", "2026-08-14T09:00:00")).unwrap();
        insert_usage_record(&conn, &session_input(None, "deepseek", "default", "2026-08-14T09:05:00")).unwrap();
        let sessions = get_sessions(&conn, None).unwrap();
        assert_eq!(sessions.len(), 1);
        assert!(sessions[0].session_id.is_none());
        assert_eq!(sessions[0].requests, 2);
    }

    #[test]
    fn provider_stats_group_by_resolved_provider() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        insert_usage_record(&conn, &session_input(Some("s1"), "deepseek", "default", "2026-08-14T09:00:00")).unwrap();
        let mut other = session_input(Some("s2"), "openai", "default", "2026-08-14T09:05:00");
        other.provider_resolved = Some("openai".into());
        other.model = "gpt-x".into();
        insert_usage_record(&conn, &other).unwrap();

        let stats = get_provider_stats(&conn).unwrap();
        assert_eq!(stats.len(), 2);
        let ds = stats.iter().find(|s| s.provider == "deepseek").unwrap();
        assert_eq!(ds.requests, 1);
        assert!(ds.total_tokens > 0);
        assert!(ds.sources.contains("local_proxy"));
    }
    #[test]
    fn model_and_session_since_filter_respects_time_range() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut old = session_input(Some("old"), "deepseek", "default", "2026-08-01T09:00:00");
        old.model = "old-model-v1".into();
        insert_usage_record(&conn, &old).unwrap();
        let mut new = session_input(Some("new"), "deepseek", "default", "2026-08-10T09:00:00");
        new.model = "new-model-v2".into();
        insert_usage_record(&conn, &new).unwrap();

        let since = "2026-08-05T00:00:00";
        let sessions = get_sessions(&conn, Some(since)).unwrap();
        assert_eq!(sessions.len(), 1, "only the new session remains");
        assert_eq!(sessions[0].session_id.as_deref(), Some("new"));

        let models = get_model_stats(&conn, Some(since)).unwrap();
        assert_eq!(models.len(), 1, "only the new model remains");
        assert_eq!(models[0].model, "new-model-v2");

        assert_eq!(get_sessions(&conn, None).unwrap().len(), 2);
        assert_eq!(get_model_stats(&conn, None).unwrap().len(), 2);
    }
    #[test]
    fn session_cost_counts_mixed_priced_and_unpriced() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        insert_usage_record(&conn, &session_input(Some("sx"), "deepseek", "default", "2026-08-14T09:00:00")).unwrap();
        let mut unpriced = session_input(Some("sx"), "deepseek", "default", "2026-08-14T09:05:00");
        unpriced.model = "no-such-model-v9".into();
        insert_usage_record(&conn, &unpriced).unwrap();

        let sessions = get_sessions(&conn, None).unwrap();
        assert_eq!(sessions.len(), 1);
        let s = &sessions[0];
        assert_eq!(s.requests, 2);
        assert_eq!(s.priced_request_count, 1);
        assert_eq!(s.unpriced_request_count, 1);
        // SUM ignores NULL: cost equals the single priced record only.
        assert!(s.estimated_cost > 0.0);
        assert!(s.sources.contains("local_proxy"));
        assert!(s.models.contains("deepseek-chat"));
    }

    #[test]
    fn example_pricing_never_produces_cost() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        // Force an example price for deepseek-chat -> still Unknown pricing
        // (example basis never produces cost, even when a custom seed exists).
        conn.execute(
            "UPDATE pricing SET basis='example' WHERE provider_id='deepseek' AND model='deepseek-chat'",
            [],
        )
        .unwrap();
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].estimated_cost, None);
        assert_eq!(rows[0].cost_source, "unavailable");
    }

    #[test]
    fn official_and_custom_pricing_produce_cost() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert!(rows[0].estimated_cost.unwrap() > 0.0);
        assert_eq!(rows[0].cost_source, "calculated");

        conn.execute(
            "INSERT OR REPLACE INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis, enabled)
             VALUES ('deepseek', 'deepseek-reasoner', 0.2, 4.0, 16.0, 'CNY', 'official', 1)",
            [],
        )
        .unwrap();
        insert_usage_record(&conn, &base_input("deepseek-reasoner")).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].cost_source, "official");
    }

    #[test]
    fn resolved_fields_are_persisted() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut r = base_input("deepseek-v4-flash");
        r.model_canonical = Some("deepseek-v4-flash".into());
        r.provider_resolved = Some("deepseek".into());
        r.provider_confidence = Some("medium".into());
        r.provider_evidence = Some("config name=deepseek, base_url=127.0.0.1:15721".into());
        insert_usage_record(&conn, &r).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].provider_resolved.as_deref(), Some("deepseek"));
        assert_eq!(rows[0].provider_confidence.as_deref(), Some("medium"));
        assert_eq!(rows[0].model_canonical.as_deref(), Some("deepseek-v4-flash"));
    }

    #[test]
    fn backfill_updates_are_idempotent_and_preserve_protected_fields() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut r = base_input("codex");
        r.request_id = "codex:sess-1:2026-08-14T03:00:02.000Z".into();
        r.session_id = Some("sess-1".into());
        r.timestamp = Some("2026-08-14T11:00:00".into());
        r.provider_id = "codex".into();
        r.usage_source = "local_transcript".into();
        insert_usage_record(&conn, &r).unwrap();

        let upd = ResolvedUpdate {
            request_id: "codex:sess-1:2026-08-14T03:00:02.000Z".into(),
            model: "deepseek-v4-flash".into(),
            model_canonical: Some("deepseek-v4-flash".into()),
            provider_resolved: Some("deepseek".into()),
            provider_confidence: Some("medium".into()),
            provider_evidence: Some("config name=deepseek".into()),
            cwd: None,
            session_title: None,
        };
        let n1 = apply_resolved_updates(&conn, &[upd.clone()]).unwrap();
        let n2 = apply_resolved_updates(&conn, &[upd]).unwrap();
        assert_eq!(n1, 1);
        assert_eq!(n2, 1, "idempotent: same row updated, never inserted");

        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model, "deepseek-v4-flash");
        assert_eq!(rows[0].model_canonical.as_deref(), Some("deepseek-v4-flash"));
        assert_eq!(rows[0].provider_resolved.as_deref(), Some("deepseek"));
        // Protected fields untouched.
        assert_eq!(rows[0].request_id, "codex:sess-1:2026-08-14T03:00:02.000Z");
        assert_eq!(rows[0].timestamp, "2026-08-14T11:00:00");
        assert_eq!(rows[0].session_id.as_deref(), Some("sess-1"));
        assert_eq!(rows[0].usage_source, "local_transcript");
        assert_eq!(rows[0].provider_id, "codex");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn backfill_clears_fake_model_when_unknown() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut r = base_input("codex");
        r.request_id = "codex:sess-x:2026-08-14T03:00:00.000Z".into();
        r.usage_source = "local_transcript".into();
        insert_usage_record(&conn, &r).unwrap();
        apply_resolved_updates(
            &conn,
            &[ResolvedUpdate {
                request_id: "codex:sess-x:2026-08-14T03:00:00.000Z".into(),
                model: String::new(),
                model_canonical: None,
                provider_resolved: None,
                provider_confidence: Some("unknown".into()),
                provider_evidence: None,
                cwd: None,
                session_title: None,
            }],
        )
        .unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model, "", "fake tool-name model must be cleared");
        assert_eq!(rows[0].model_canonical, None);
        assert_eq!(rows[0].provider_resolved, None);
        assert_eq!(rows[0].cost_source, "unavailable");
    }

    #[test]
    fn cost_health_reports_na_reasons() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        // 1 priced (custom), 1 provider_unknown, 1 model_unknown, 1 pricing_missing.
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let mut no_provider = base_input("some-model");
        no_provider.provider_resolved = None;
        no_provider.provider_confidence = Some("unknown".into());
        insert_usage_record(&conn, &no_provider).unwrap();
        let mut no_model = base_input("");
        no_model.model_canonical = None;
        no_model.provider_resolved = Some("deepseek".into());
        no_model.provider_confidence = Some("high".into());
        insert_usage_record(&conn, &no_model).unwrap();
        let mut missing = base_input("some-unknown-model");
        missing.provider_resolved = Some("deepseek".into());
        missing.provider_confidence = Some("medium".into());
        insert_usage_record(&conn, &missing).unwrap();

        let health = get_cost_health(&conn).unwrap();
        let reasons: std::collections::HashMap<String, i64> = health
            .into_iter()
            .map(|h| (h.reason, h.count))
            .collect();
        assert_eq!(reasons.get("priced").copied(), Some(1));
        assert_eq!(reasons.get("provider_unknown").copied(), Some(1));
        assert_eq!(reasons.get("model_unknown").copied(), Some(1));
        assert_eq!(reasons.get("pricing_missing").copied(), Some(1));
        assert_eq!(reasons.get("example_pricing_only").copied(), None);
    }

    #[test]
    fn backfill_sets_project_from_cwd() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tp-proj-bf-{}-{}", std::process::id(), ts));
        std::fs::create_dir_all(dir.join("myproj").join("src")).unwrap();
        let cwd = dir.join("myproj").join("src");
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut r = base_input("deepseek-v4-flash");
        r.request_id = "codex:sess-p:2026-08-14T03:00:00.000Z".into();
        r.usage_source = "local_transcript".into();
        insert_usage_record(&conn, &r).unwrap();
        apply_resolved_updates(
            &conn,
            &[ResolvedUpdate {
                request_id: "codex:sess-p:2026-08-14T03:00:00.000Z".into(),
                model: "deepseek-v4-flash".into(),
                model_canonical: Some("deepseek-v4-flash".into()),
                provider_resolved: Some("deepseek".into()),
                provider_confidence: Some("medium".into()),
                provider_evidence: Some("config name=deepseek".into()),
                cwd: Some(cwd.to_string_lossy().into_owned()),
                session_title: None,
            }],
        )
        .unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].project_name.as_deref(), Some("src"));
        assert_eq!(rows[0].attribution_confidence.as_deref(), Some("medium"));
        assert!(rows[0].project_id.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backfill_without_cwd_keeps_project_unknown() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut r = base_input("m");
        r.request_id = "codex:sess-u:2026-08-14T03:00:00.000Z".into();
        r.usage_source = "local_transcript".into();
        insert_usage_record(&conn, &r).unwrap();
        apply_resolved_updates(
            &conn,
            &[ResolvedUpdate {
                request_id: "codex:sess-u:2026-08-14T03:00:00.000Z".into(),
                model: "m".into(),
                model_canonical: None,
                provider_resolved: None,
                provider_confidence: Some("unknown".into()),
                provider_evidence: None,
                cwd: None,
                session_title: None,
            }],
        )
        .unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].project_id, None);
        assert_eq!(rows[0].attribution_confidence.as_deref(), Some("unknown"));
    }

    #[test]
    fn daily_analytics_buckets_by_day() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        let mut d1 = session_input(Some("s1"), "deepseek", "default", "2026-08-13T09:00:00");
        d1.total_tokens = 1000;
        d1.prompt_cache_hit_tokens = 200;
        d1.prompt_cache_miss_tokens = 800;
        insert_usage_record(&conn, &d1).unwrap();
        let mut d2 = session_input(Some("s1"), "deepseek", "default", "2026-08-14T09:00:00");
        d2.total_tokens = 2000;
        d2.prompt_cache_hit_tokens = 0;
        d2.prompt_cache_miss_tokens = 0;
        insert_usage_record(&conn, &d2).unwrap();

        let rows = get_daily_analytics(&conn, 30).unwrap();
        assert!(rows.len() >= 2);
        let day13 = rows.iter().find(|r| r.day == "2026-08-13").unwrap();
        assert_eq!(day13.total_tokens, 1000);
        assert_eq!(day13.cache_hit_tokens, 200);
        assert_eq!(day13.cache_miss_tokens, 800);
        assert!((day13.cache_hit_rate.unwrap() - 0.2).abs() < 1e-9);
        let day14 = rows.iter().find(|r| r.day == "2026-08-14").unwrap();
        assert_eq!(day14.total_tokens, 2000);
        assert!(day14.cache_hit_rate.is_none(), "no cache traffic -> no rate");
    }

    #[test]
    fn dimension_ranking_groups_and_labels_unknown() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let mut a = session_input(Some("s1"), "deepseek", "default", "2026-08-14T09:00:00");
        a.total_tokens = 3000;
        a.provider_resolved = Some("deepseek".into());
        a.model_canonical = Some("deepseek-chat".into());
        a.project_name = Some("proj-a".into());
        a.prompt_cache_hit_tokens = 100;
        insert_usage_record(&conn, &a).unwrap();
        let mut b = session_input(Some("s2"), "codex", "default", "2026-08-14T09:10:00");
        b.total_tokens = 500;
        b.provider_resolved = None;
        b.model = String::new();
        b.model_canonical = None;
        b.project_name = None;
        insert_usage_record(&conn, &b).unwrap();

        let providers = get_dimension_ranking(&conn, "provider", 10).unwrap();
        assert_eq!(providers[0].key, "deepseek");
        assert_eq!(providers[0].total_tokens, 3000);
        let tools = get_dimension_ranking(&conn, "tool", 10).unwrap();
        assert!(tools.iter().any(|t| t.key == "codex" && t.total_tokens == 500));
        let models = get_dimension_ranking(&conn, "model", 10).unwrap();
        assert!(models.iter().any(|m| m.key == "deepseek-chat"));
        assert!(models.iter().any(|m| m.key == "Unknown"), "unresolved model -> Unknown");
        let projects = get_dimension_ranking(&conn, "project", 10).unwrap();
        assert!(projects.iter().any(|p| p.key == "proj-a"));
        assert!(projects.iter().any(|p| p.key == "Unknown"));
    }

    #[test]
    fn budget_status_computes_used_forecast_and_anomaly() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");

        // A few small-cost records on previous days (average baseline).
        for d in 1..=5u32 {
            let ts = (chrono::Local::now().date_naive() - chrono::Days::new(d as u64))
                .and_hms_opt(10, 0, 0)
                .unwrap()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string();
            insert_usage_record(&conn, &session_input(Some("s"), "deepseek", "default", &ts)).unwrap();
        }
        // A large spend today -> anomaly + forecast > used.
        let mut today = session_input(
            Some("s"),
            "deepseek",
            "default",
            &crate::database::now_iso(),
        );
        today.prompt_cache_hit_tokens = 0;
        today.prompt_cache_miss_tokens = 200_000;
        today.completion_tokens = 100_000;
        today.total_tokens = 300_000;
        insert_usage_record(&conn, &today).unwrap();

        let status = get_budget_status(&conn, 0.5, 2.0, "CNY").unwrap();
        assert!(status.month_used > 0.0);
        assert!(status.month_percent.is_some(), "budget set -> percent");
        assert!(status.week_percent.is_some());
        assert!(
            status.forecast_month_end > status.month_used,
            "forecast should exceed spend-to-date"
        );
        assert!(status.forecast_exhaust_date.is_some(), "over budget -> exhaust date");
        assert!(status.anomaly_flagged, "today spend >> average");
        assert!(status.anomaly_reason.is_some());
        assert_eq!(status.month_unpriced_requests, 0);
    }

    #[test]
    fn budget_status_without_budget_has_no_percent() {
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        seed_custom_price(&conn, "deepseek", "deepseek-chat");
        insert_usage_record(
            &conn,
            &session_input(Some("s"), "deepseek", "default", &crate::database::now_iso()),
        )
        .unwrap();
        let status = get_budget_status(&conn, 0.0, 0.0, "CNY").unwrap();
        assert_eq!(status.month_percent, None);
        assert_eq!(status.week_percent, None);
        assert_eq!(status.forecast_percent, None);
        assert_eq!(status.forecast_exhaust_date, None);
        assert!(!status.anomaly_flagged);
    }

    #[test]
    fn incremental_export_cursor_and_skip() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let p1 = std::env::temp_dir().join(format!("tp-inc-{}-1.csv", std::process::id()));
        let p2 = std::env::temp_dir().join(format!("tp-inc-{}-{nonce}-2.csv", std::process::id()));
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();

        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let r1 = export_usage_incremental(&conn, &p1.to_string_lossy(), "csv").unwrap();
        assert_eq!(r1.records, 2);
        assert!(!r1.skipped);

        // No new records -> skipped, file not rewritten.
        let r2 = export_usage_incremental(&conn, &p1.to_string_lossy(), "csv").unwrap();
        assert!(r2.skipped);
        assert_eq!(r2.records, 0);

        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let r3 = export_usage_incremental(&conn, &p2.to_string_lossy(), "json").unwrap();
        assert_eq!(r3.records, 1, "only the new record");
        assert!(!r3.skipped);
        let json = std::fs::read_to_string(&p2).unwrap();
        assert!(json.contains("metadata_only"));
        assert!(
            !json.contains("\"content\"") && !json.contains("\"text\""),
            "no conversation body in export"
        );

        let _ = std::fs::remove_file(&p1);
        let _ = std::fs::remove_file(&p2);
    }

    #[test]
        #[test]
    fn auto_export_runs_incrementally_and_skips_when_nothing_new() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();
        let path = std::env::temp_dir()
            .join(format!("tp-auto-{}-{nonce}.csv", std::process::id()))
            .to_string_lossy()
            .to_string();

        let mut settings = crate::models::AppSettings::default();
        settings.auto_export_enabled = true;
        settings.auto_export_path = path.clone();
        settings.auto_export_format = "csv".into();

        // Disabled -> None, no file.
        settings.auto_export_enabled = false;
        assert_eq!(run_auto_export(&conn, &settings).unwrap(), None);
        settings.auto_export_enabled = true;

        // No records yet -> None (nothing new), no file written.
        assert_eq!(run_auto_export(&conn, &settings).unwrap(), None);

        // One record -> Some(1), file written.
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        assert_eq!(run_auto_export(&conn, &settings).unwrap(), Some(1));
        assert!(std::fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false));

        // Nothing new -> None again, file not rewritten (cursor unchanged).
        assert_eq!(run_auto_export(&conn, &settings).unwrap(), None);

        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn aggregate_exports_write_csv_and_json() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let conn = mem_db_fresh();
        crate::pricing::ensure_defaults(&conn).unwrap();

        let mut input = base_input("deepseek-chat");
        input.project_name = Some("demo-project".into());
        input.session_id = Some("sess-abc".into());
        insert_usage_record(&conn, &input).unwrap();

        let base = std::env::temp_dir().join(format!("tp-agg-{}-{nonce}", std::process::id()));
        let csv_s = format!("{}.sessions.csv", base.to_string_lossy());
        let csv_m = format!("{}.models.csv", base.to_string_lossy());
        let csv_c = format!("{}.costs.csv", base.to_string_lossy());
        let csv_p = format!("{}.projects.csv", base.to_string_lossy());
        let json_s = format!("{}.sessions.json", base.to_string_lossy());

        assert_eq!(export_sessions(&conn, &csv_s, "csv").unwrap(), 1);
        assert_eq!(export_models(&conn, &csv_m, "csv").unwrap(), 1);
        assert_eq!(export_costs(&conn, &csv_c, "csv").unwrap(), 1);
        assert_eq!(export_projects(&conn, &csv_p, "csv").unwrap(), 1);

        let text = std::fs::read_to_string(&csv_s).unwrap();
        assert!(text.contains("sess-abc"), "session id in CSV");
        assert!(text.contains("demo-project"), "project name in CSV");
        let json = export_sessions(&conn, &json_s, "json").unwrap();
        assert_eq!(json, 1);
        let body = std::fs::read_to_string(&json_s).unwrap();
        assert!(body.contains("tokenpulse-sessions"));
        assert!(
            !body.contains("\"content\"") && !body.contains("\"text\""),
            "metadata-only"
        );

        for f in [csv_s, csv_m, csv_c, csv_p, json_s] {
            let _ = std::fs::remove_file(&f);
        }
    }
fn balance_snapshots_are_keyed_per_account() {
        let conn = mem_db_fresh();
        let data = BalanceData {
            is_available: true,
            balance_infos: vec![BalanceInfo {
                currency: "CNY".into(),
                total_balance: "100.00".into(),
                granted_balance: "0.00".into(),
                topped_up_balance: "100.00".into(),
            }],
        };

        // default account keeps the legacy global keys.
        save_balance_snapshot(&conn, "default", &data).unwrap();
        let (loaded, at) = load_balance_snapshot(&conn, "default");
        assert!(loaded.is_some());
        assert!(at.is_some());
        let legacy_json: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'last_balance_json'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert!(legacy_json.is_some(), "default still uses the legacy key");

        // A second account must NOT see the default account's snapshot.
        let (other, other_at) = load_balance_snapshot(&conn, "acc-2");
        assert!(other.is_none());
        assert!(other_at.is_none());

        save_balance_snapshot(&conn, "acc-2", &data).unwrap();
        let (other, other_at) = load_balance_snapshot(&conn, "acc-2");
        assert!(other.is_some());
        assert!(other_at.is_some());
    }

    #[test]
    fn snapshot_export_import_roundtrip_dedups_and_never_overwrites() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let snap = std::env::temp_dir().join(format!("tp-snap-{}-{nonce}.json", std::process::id()));

        // Source db: one priced record + one unknown-price record + pricing.
        let src = mem_db_fresh();
        crate::pricing::ensure_defaults(&src).unwrap();
        crate::pricing::save(
            &src,
            &[PricingEntry {
                provider_id: "deepseek".into(),
                model: "my-model".into(),
                input_cache_hit: 0.1,
                input_cache_miss: 1.0,
                output: 2.0,
                currency: "CNY".into(),
                basis: "custom".into(),
                effective_from: None,
                enabled: true,
            }],
        )
        .unwrap();
        let mut r1 = base_input("my-model");
        r1.request_id = "snap-req-1".into();
        r1.timestamp = Some("2026-08-01T09:00:00".into());
        insert_usage_record(&src, &r1).unwrap();
        let mut r2 = base_input("unknown-model");
        r2.request_id = "snap-req-2".into();
        r2.timestamp = Some("2026-08-02T09:00:00".into());
        insert_usage_record(&src, &r2).unwrap();

        let exported = export_snapshot(&src, &snap.to_string_lossy()).unwrap();
        assert_eq!(exported.records, 2);
        assert!(exported.pricing >= 1);
        let json = std::fs::read_to_string(&snap).unwrap();
        assert!(json.contains("tokenpulse-snapshot"));
        assert!(
            !json.contains("\"content\"") && !json.contains("\"text\""),
            "no conversation body"
        );

        // Target db starts empty.
        let dst = mem_db_fresh();
        crate::pricing::ensure_defaults(&dst).unwrap();
        let imported = import_snapshot(&dst, &snap.to_string_lossy()).unwrap();
        assert_eq!(imported.records, 2);
        assert!(imported.pricing >= 1);

        // Re-import: all records are skipped (request_id exists), pricing skipped too.
        let again = import_snapshot(&dst, &snap.to_string_lossy()).unwrap();
        assert_eq!(again.records, 0);
        assert_eq!(again.skipped_records, 2);
        assert_eq!(again.pricing, 0);

        // The known model got its custom price applied on the first import.
        let stats = get_usage_stats(&dst, "all_time").unwrap();
        assert!(stats.estimated_cost > 0.0, "custom price produces cost");

        let _ = std::fs::remove_file(&snap);
    }

    #[test]
    fn session_records_filters_by_namespace_and_uncategorized() {
        let conn = mem_db_fresh();
        insert_usage_record(
            &conn,
            &session_input(Some("s1"), "deepseek", "default", "2026-08-01T10:00:00"),
        )
        .unwrap();
        insert_usage_record(
            &conn,
            &session_input(Some("s1"), "deepseek", "default", "2026-08-01T10:05:00"),
        )
        .unwrap();
        // Same session id under a different account must not leak in.
        insert_usage_record(
            &conn,
            &session_input(Some("s1"), "deepseek", "work", "2026-08-01T10:10:00"),
        )
        .unwrap();
        // Uncategorized (NULL session_id).
        let mut u = session_input(None, "deepseek", "default", "2026-08-01T10:15:00");
        u.request_id = "req-u".into();
        insert_usage_record(&conn, &u).unwrap();

        let s1 = get_session_records(&conn, "deepseek", "default", "s1", 100).unwrap();
        assert_eq!(s1.len(), 2, "only default account's s1 records");
        assert!(s1.iter().all(|r| r.session_id.as_deref() == Some("s1")));

        let un = get_session_records(&conn, "deepseek", "default", "uncategorized", 100).unwrap();
        assert_eq!(un.len(), 1);
        assert_eq!(un[0].request_id, "req-u");

        let none = get_session_records(&conn, "deepseek", "default", "nope", 100).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn model_stats_include_provider_and_last_used() {
        let conn = mem_db_fresh();
        let mut r1 = base_input("deepseek-chat");
        r1.timestamp = Some("2026-08-01T09:00:00".into());
        r1.provider_resolved = Some("deepseek".into());
        insert_usage_record(&conn, &r1).unwrap();
        let mut r2 = base_input("deepseek-chat");
        r2.timestamp = Some("2026-08-02T09:00:00".into());
        r2.provider_resolved = Some("deepseek".into());
        r2.request_id = "req-2".into();
        insert_usage_record(&conn, &r2).unwrap();

        let stats = get_model_stats(&conn, None).unwrap();
        assert_eq!(stats.len(), 1);
        let m = &stats[0];
        assert_eq!(m.provider, "deepseek");
        assert_eq!(m.last_used_at.as_deref(), Some("2026-08-02T09:00:00"));
        assert_eq!(m.requests, 2);
    }

    #[test]
    fn apply_model_aliases_recomputes_canonical_and_cost() {
        let conn = mem_db_fresh();
        // Custom prices for both flash (cheap) and pro (expensive) so the
        // cost difference is measurable and exact.
        seed_custom_price(&conn, "deepseek", "deepseek-v4-flash");
        conn.execute(
            "INSERT OR REPLACE INTO pricing(provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis, enabled)
             VALUES ('deepseek', 'deepseek-v4-pro', 0.025, 3.0, 6.0, 'CNY', 'custom', 1)",
            [],
        )
        .unwrap();
        let mut r = base_input("deepseek-v4-flash");
        r.provider_resolved = Some("deepseek".into());
        r.provider_confidence = Some("high".into());
        r.prompt_cache_hit_tokens = 0;
        r.prompt_cache_miss_tokens = 1_000_000;
        r.completion_tokens = 0;
        insert_usage_record(&conn, &r).unwrap();

        // Before alias: no canonical override yet; priced as flash (2.0 per 1M miss) => 2.0.
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model_canonical, None, "no alias yet => canonical stays NULL");
        assert!((rows[0].estimated_cost.unwrap() - 2.0).abs() < 1e-9);

        // Apply alias flash -> pro; the same record must now price as pro (3.0).
        let mut aliases = HashMap::new();
        aliases.insert("deepseek-v4-flash".into(), "deepseek-v4-pro".into());
        let n = apply_model_aliases(&conn, &aliases).unwrap();
        assert_eq!(n, 1);
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model_canonical.as_deref(), Some("deepseek-v4-pro"));
        assert!((rows[0].estimated_cost.unwrap() - 3.0).abs() < 1e-9);
        assert_eq!(rows[0].cost_source, "calculated");

        // get_model_stats groups by canonical -> one "deepseek-v4-pro" row.
        let stats = get_model_stats(&conn, None).unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].model, "deepseek-v4-pro");
    }

    #[test]
    fn apply_model_aliases_removal_restores_raw_model() {
        let conn = mem_db_fresh();
        seed_custom_price(&conn, "deepseek", "deepseek-v4-flash");
        let mut r = base_input("deepseek-v4-flash");
        r.provider_resolved = Some("deepseek".into());
        insert_usage_record(&conn, &r).unwrap();

        let mut aliases = HashMap::new();
        aliases.insert("deepseek-v4-flash".into(), "deepseek-v4-pro".into());
        apply_model_aliases(&conn, &aliases).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model_canonical.as_deref(), Some("deepseek-v4-pro"));

        // Empty canonical removes the override and restores the raw model.
        let mut clear = HashMap::new();
        clear.insert("deepseek-v4-flash".into(), String::new());
        apply_model_aliases(&conn, &clear).unwrap();
        let rows = get_recent_records(&conn, 1).unwrap();
        assert_eq!(rows[0].model_canonical, None);
        assert_eq!(rows[0].model, "deepseek-v4-flash");
    }

    #[test]
    fn recorded_models_lists_distinct_raw_models() {
        let conn = mem_db_fresh();
        insert_usage_record(&conn, &base_input("deepseek-v4-flash")).unwrap();
        let mut r2 = base_input("deepseek-v4-pro");
        r2.request_id = "req-2".into();
        insert_usage_record(&conn, &r2).unwrap();
        let models = get_recorded_models(&conn).unwrap();
        assert_eq!(models.len(), 2);
        assert!(models.contains(&"deepseek-v4-flash".to_string()));
        assert!(models.contains(&"deepseek-v4-pro".to_string()));
    }

    fn backup_validate_and_pending_restore_roundtrip() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("tp-bak-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let conn = mem_db_fresh();
        insert_usage_record(&conn, &base_input("deepseek-chat")).unwrap();
        let bak = dir.join("backup.db");
        backup_database(&conn, &bak.to_string_lossy()).unwrap();
        assert!(bak.exists());
        validate_sqlite_file(&bak.to_string_lossy()).unwrap();

        // Queue a restore into a fake data dir and verify it replaces data.db.
        let data_dir = dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let live = data_dir.join("data.db");
        std::fs::copy(&bak, &live).unwrap();
        // queue_restore() writes to the real app data dir (covered by the exe
        // smoke test); here we drive apply_pending_restore with a marker file.
        std::fs::write(data_dir.join("pending_restore.txt"), &bak.to_string_lossy().as_bytes()).unwrap();
        let before = std::fs::read(&live).unwrap();
        std::fs::write(&live, b"corrupted").unwrap();
        apply_pending_restore(&data_dir).unwrap();
        let after = std::fs::read(&live).unwrap();
        assert_eq!(before.len(), after.len(), "data.db replaced by the backup");
        assert!(!data_dir.join("pending_restore.txt").exists());
        // A pre-restore backup of the (corrupted) current db must exist.
        let pre = std::fs::read_dir(&data_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("data.db.pre-restore-"));
        assert!(pre, "pre-restore backup created");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
