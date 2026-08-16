use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceInfo {
    pub currency: String,
    pub total_balance: String,
    pub granted_balance: String,
    pub topped_up_balance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceData {
    pub is_available: bool,
    pub balance_infos: Vec<BalanceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceResult {
    pub status: String,
    pub data: Option<BalanceData>,
    pub last_success_at: Option<String>,
    pub error: Option<String>,
    pub account_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct KeyStatus {
    pub has_key: bool,
}

#[derive(Debug, Serialize)]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub message: String,
    pub status_code: Option<u16>,
}

/// Whether a custom provider has an API key stored in the Credential
/// Manager (keys themselves never leave secure storage).
#[derive(Debug, Clone, Serialize)]
pub struct ProviderKeyStatus {
    pub provider_id: String,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageRecordInput {
    /// Optional original usage time (ISO local). When None the record is
    /// stamped with the current time. Local-transcript imports pass the real
    /// timestamp so Today/Month aggregation stays correct.
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub model: String,
    /// Resolved canonical model (may be NULL when unknown).
    #[serde(default)]
    pub model_canonical: Option<String>,
    /// Resolved real provider (tool ≠ provider). NULL when unknown.
    #[serde(default)]
    pub provider_resolved: Option<String>,
    /// high | medium | low | unknown
    #[serde(default)]
    pub provider_confidence: Option<String>,
    /// Non-sensitive explanation of how the provider was resolved.
    #[serde(default)]
    pub provider_evidence: Option<String>,
    /// cwd hint for centralized Project Attribution (not persisted directly).
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default)]
    pub repository_root: Option<String>,
    #[serde(default)]
    pub attribution_confidence: Option<String>,
    #[serde(default)]
    pub attribution_source: Option<String>,
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub completion_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub prompt_cache_hit_tokens: i64,
    #[serde(default)]
    pub prompt_cache_miss_tokens: i64,
    #[serde(default)]
    pub reasoning_tokens: i64,
    #[serde(default)]
    pub estimated_cost: Option<f64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub session_id: Option<String>,
    /// Human-readable session title (metadata only — never a prompt/response
    /// body). May be NULL when the source provides no title.
    #[serde(default)]
    pub session_title: Option<String>,
    #[serde(default)]
    pub usage_source: String,
    #[serde(default)]
    pub cost_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageRecord {
    pub id: i64,
    pub timestamp: String,
    pub request_id: String,
    pub model: String,
    pub model_canonical: Option<String>,
    pub provider_resolved: Option<String>,
    pub provider_confidence: Option<String>,
    pub provider_evidence: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub workspace_root: Option<String>,
    pub repository_root: Option<String>,
    pub attribution_confidence: Option<String>,
    pub attribution_source: Option<String>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub prompt_cache_hit_tokens: i64,
    pub prompt_cache_miss_tokens: i64,
    pub reasoning_tokens: i64,
    pub estimated_cost: Option<f64>,
    pub currency: String,
    pub status: String,
    pub provider_id: String,
    pub account_id: String,
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    pub usage_source: String,
    pub cost_source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageStats {
    pub period: String,
    pub total_tokens: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub prompt_cache_hit_tokens: i64,
    pub prompt_cache_miss_tokens: i64,
    pub reasoning_tokens: i64,
    pub requests: i64,
    pub estimated_cost: f64,
    pub currency: String,
    /// Requests whose cost is known (cost_source official/calculated/estimated).
    pub priced_request_count: i64,
    /// Requests whose cost is unavailable / legacy-unknown.
    pub unpriced_request_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeriesPoint {
    pub label: String,
    pub total_tokens: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub requests: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelStat {
    pub model: String,
    /// Resolved provider when available, otherwise the raw provider_id.
    pub provider: String,
    pub total_tokens: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub requests: i64,
    pub estimated_cost: f64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    /// ISO timestamp of the most recent request using this model.
    pub last_used_at: Option<String>,
}

/// One aggregated AI session, derived from usage_records (no separate
/// sessions table — usage_records stays the single source of truth).
/// Records without a session_id collapse into a single "Uncategorized" row
/// (session_id = None).
#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub provider_id: String,
    pub account_id: String,
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    pub started_at: String,
    pub last_activity_at: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub prompt_cache_hit_tokens: i64,
    pub prompt_cache_miss_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub requests: i64,
    pub estimated_cost: f64,
    pub currency: String,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    /// Distinct usage sources, comma-joined (e.g. "local_transcript,local_proxy").
    pub sources: String,
    /// Distinct model names, comma-joined.
    pub models: String,
    pub project_name: Option<String>,
    pub workspace_root: Option<String>,
    pub repository_root: Option<String>,
    pub attribution_confidence: Option<String>,
    pub attribution_source: Option<String>,
}

/// Result of the idempotent historical resolution backfill.
#[derive(Debug, Clone, Serialize)]
pub struct BackfillResult {
    pub scanned_files: i64,
    pub updated_records: i64,
}

/// Result of applying user-confirmed model alias corrections.
#[derive(Debug, Clone, Serialize)]
pub struct ModelAliasResult {
    /// usage_records whose canonical model + cost were recomputed.
    pub updated_records: i64,
}

/// One bucket of the "why is Cost N/A" health summary.
#[derive(Debug, Clone, Serialize)]
pub struct CostHealthItem {
    /// priced | provider_unknown | model_unknown | pricing_missing | example_pricing_only
    pub reason: String,
    pub count: i64,
}

/// One day bucket for historical analytics (derived from usage_records).
#[derive(Debug, Clone, Serialize)]
pub struct DailyAnalytics {
    pub day: String,
    pub total_tokens: i64,
    pub estimated_cost: f64,
    pub requests: i64,
    pub cache_hit_tokens: i64,
    pub cache_miss_tokens: i64,
    pub reasoning_tokens: i64,
    /// cache hit / (hit + miss); None when there is no cache traffic.
    pub cache_hit_rate: Option<f64>,
}

  /// One ranking bucket (provider / model / tool / project).
  #[derive(Debug, Clone, Serialize)]
  pub struct DimensionStat {
    pub key: String,
    pub total_tokens: i64,
    pub estimated_cost: f64,
    pub requests: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
      pub cache_hit_rate: Option<f64>,
  }

  /// Live per-provider stats derived from usage_records (Provider page).
  #[derive(Debug, Clone, Serialize)]
  pub struct ProviderStat {
      pub provider: String,
      pub requests: i64,
      pub total_tokens: i64,
      pub estimated_cost: f64,
      pub priced_request_count: i64,
      pub unpriced_request_count: i64,
      pub last_used_at: Option<String>,
      pub sources: String,
  }

#[derive(Debug, Clone, Serialize)]
pub struct SourceCount {
    pub source: String,
    pub count: i64,
}

/// Compact diagnostics snapshot for the Data Health page.
#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsReport {
    pub db_version: i64,
    pub record_count: i64,
    pub records_by_source: Vec<SourceCount>,
    pub total_tokens: i64,
    pub priced_requests: i64,
    pub unpriced_requests: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub auto_refresh: bool,
    pub refresh_interval_minutes: i64,
    pub always_on_top: bool,
    pub opacity: f64,
    pub theme: String,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub show_notifications: bool,
    pub low_balance_warning_enabled: bool,
    pub low_balance_threshold: f64,
    pub critical_balance_warning_enabled: bool,
    pub critical_balance_threshold: f64,
    pub usage_warning_enabled: bool,
    pub usage_warning_tokens: i64,
    pub proxy_enabled: bool,
    pub proxy_port: u16,
    /// User display currency code (e.g. "USD", "CNY", "JPY").
    #[serde(default = "default_currency")]
    pub currency: String,
    /// Window shape: "rounded" | "sharp" (native corners + CSS radius).
    #[serde(default = "default_window_shape")]
    pub window_shape: String,
    /// Optional monthly budget (0 = off) in the display currency.
    #[serde(default)]
    pub monthly_budget: f64,
    /// Optional weekly budget (0 = off) in the display currency.
    #[serde(default)]
    pub weekly_budget: f64,
    /// Window size preset: "compact" | "normal" | "expanded".
    #[serde(default = "default_window_size")]
    pub window_size: String,
    /// User theme overrides as JSON (accent/bg/card/text/...). Empty = off.
    #[serde(default)]
    pub custom_theme_json: String,
    /// Custom background image file name stored in the app data dir. Empty = off.
    #[serde(default)]
    pub bg_image: String,
    /// Background image opacity (0.2 .. 1.0).
    #[serde(default = "default_bg_opacity")]
    pub bg_opacity: f64,
    /// Background image blur (px, 0 = none).
    #[serde(default)]
    pub bg_blur: f64,
    /// Background image brightness (0.3 .. 1.5).
    #[serde(default = "default_bg_brightness")]
    pub bg_brightness: f64,
      /// Background image fit: "cover" | "contain" | "fill".
      #[serde(default = "default_bg_fit")]
      pub bg_fit: String,
      /// Optional exchange rates as JSON: {"CNY":{"USD":0.14}} = 1 base -> N target.
      #[serde(default)]
      pub currency_rates: String,
      /// Overview homepage module order/visibility as a JSON array of keys.
      #[serde(default)]
      pub overview_modules: String,
      /// Auto-export usage records on a timer (off by default).
      #[serde(default)]
      pub auto_export_enabled: bool,
      #[serde(default = "default_auto_export_interval")]
      pub auto_export_interval_seconds: i64,
      #[serde(default)]
      pub auto_export_path: String,
      #[serde(default = "default_auto_export_format")]
      pub auto_export_format: String,
      /// Auto-fetch exchange rates daily (fills gaps when a manual rate is
      /// missing for a currency pair).
      #[serde(default = "default_auto_update_rates")]
      pub auto_update_rates: bool,
      /// Auto-fetched exchange rates (JSON, same shape as currency_rates).
      #[serde(default)]
      pub currency_rates_auto: String,
      /// ISO timestamp of the last successful auto rate refresh.
      #[serde(default)]
      pub currency_rates_auto_updated_at: String,
      /// First-run onboarding was acknowledged.
      #[serde(default)]
      pub onboarded: bool,
      /// GitHub repo "owner/name" used by Check for Updates ("" = not set).
      #[serde(default)]
      pub update_repo: String,
      /// Local read-only HTTP API (off by default).
      #[serde(default)]
      pub http_api_enabled: bool,
      #[serde(default = "default_http_api_port")]
      pub http_api_port: u16,
      #[serde(default)]
      pub http_api_secret: String,
      /// Daily auto backup of the SQLite database (keeps the last 7).
      #[serde(default = "default_auto_backup")]
      pub auto_backup_enabled: bool,
      /// Hub auto-sync: remote URL + secret + interval minutes (0 = off).
      #[serde(default)]
      pub hub_url: String,
      #[serde(default)]
      pub hub_secret: String,
      #[serde(default)]
      pub hub_sync_minutes: i64,
      /// Adapt the auto-refresh interval to recent usage velocity.
      #[serde(default)]
      pub adaptive_refresh: bool,
      /// Tray summary metric: "tokens" | "cost" | "balance" | "quota".
      #[serde(default = "default_tray_metric")]
      pub tray_metric: String,
      /// UI language code (e.g. "zh", "en", "ja", ...). Defaults to Chinese.
      #[serde(default = "default_language")]
      pub language: String,
}

fn default_bg_opacity() -> f64 {
      0.30
  }

fn default_bg_brightness() -> f64 {
    1.0
}

fn default_bg_fit() -> String {
    "cover".into()
}

fn default_tray_metric() -> String {
    "tokens".into()
}

fn default_language() -> String {
    "zh".into()
}

fn default_auto_export_interval() -> i64 {
      300
  }

fn default_auto_export_format() -> String {
      "csv".into()
  }

fn default_auto_update_rates() -> bool {
      true
  }

fn default_http_api_port() -> u16 {
      17321
  }

fn default_auto_backup() -> bool {
      true
  }


fn default_window_size() -> String {
    "normal".into()
}

fn default_window_shape() -> String {
    "rounded".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_refresh: true,
            refresh_interval_minutes: 5,
            always_on_top: true,
            opacity: 0.95,
            theme: "dark".into(),
            start_with_windows: false,
            minimize_to_tray: true,
            show_notifications: true,
            low_balance_warning_enabled: true,
            low_balance_threshold: 10.0,
            critical_balance_warning_enabled: true,
            critical_balance_threshold: 2.0,
            usage_warning_enabled: false,
            usage_warning_tokens: 10_000_000,
            proxy_enabled: false,
            proxy_port: 8765,
            currency: "CNY".into(),
            window_shape: "rounded".into(),
            monthly_budget: 0.0,
            weekly_budget: 0.0,
            window_size: "normal".into(),
              custom_theme_json: String::new(),
              bg_image: String::new(),
              bg_opacity: 0.30,
              bg_blur: 0.0,
              bg_brightness: 1.0,
              bg_fit: "cover".into(),
              currency_rates: String::new(),
              overview_modules: String::new(),
              auto_export_enabled: false,
              auto_export_interval_seconds: 300,
              auto_export_path: String::new(),
              auto_export_format: "csv".into(),
              auto_update_rates: true,
              currency_rates_auto: String::new(),
              currency_rates_auto_updated_at: String::new(),
              onboarded: false,
              update_repo: String::new(),
              http_api_enabled: false,
              http_api_port: 17321,
              http_api_secret: String::new(),
              auto_backup_enabled: true,
              hub_url: String::new(),
              hub_secret: String::new(),
              hub_sync_minutes: 0,
              adaptive_refresh: false,
              tray_metric: "tokens".into(),
              language: "zh".into(),
          }
    }
}

impl AppSettings {
    /// Applies a single stored key/value pair onto the struct.
    pub fn apply(&mut self, key: &str, value: &str) {
        match key {
            "auto_refresh" => self.auto_refresh = parse_bool(value),
            "refresh_interval_minutes" => self.refresh_interval_minutes = value.parse().unwrap_or(300),
            "always_on_top" => self.always_on_top = parse_bool(value),
            "opacity" => self.opacity = value.parse().unwrap_or(0.95),
            "theme" => self.theme = value.to_string(),
            "start_with_windows" => self.start_with_windows = parse_bool(value),
            "minimize_to_tray" => self.minimize_to_tray = parse_bool(value),
            "show_notifications" => self.show_notifications = parse_bool(value),
            "low_balance_warning_enabled" => {
                self.low_balance_warning_enabled = parse_bool(value)
            }
            "low_balance_threshold" => self.low_balance_threshold = value.parse().unwrap_or(10.0),
            "critical_balance_warning_enabled" => {
                self.critical_balance_warning_enabled = parse_bool(value)
            }
            "critical_balance_threshold" => {
                self.critical_balance_threshold = value.parse().unwrap_or(2.0)
            }
            "usage_warning_enabled" => self.usage_warning_enabled = parse_bool(value),
            "usage_warning_tokens" => self.usage_warning_tokens = value.parse().unwrap_or(10_000_000),
            "proxy_enabled" => self.proxy_enabled = parse_bool(value),
            "proxy_port" => self.proxy_port = value.parse().unwrap_or(8765),
            "currency" => self.currency = value.to_string(),
            "window_shape" => self.window_shape = value.to_string(),
            "monthly_budget" => self.monthly_budget = value.parse().unwrap_or(0.0),
            "weekly_budget" => self.weekly_budget = value.parse().unwrap_or(0.0),
            "window_size" => self.window_size = value.to_string(),
              "custom_theme_json" => self.custom_theme_json = value.to_string(),
              "bg_image" => self.bg_image = value.to_string(),
              "bg_opacity" => self.bg_opacity = value.parse().unwrap_or(0.30),
              "bg_blur" => self.bg_blur = value.parse().unwrap_or(0.0),
              "bg_brightness" => self.bg_brightness = value.parse().unwrap_or(1.0),
              "bg_fit" => self.bg_fit = value.to_string(),
              "currency_rates" => self.currency_rates = value.to_string(),
              "overview_modules" => self.overview_modules = value.to_string(),
              "auto_export_enabled" => self.auto_export_enabled = value == "true",
              "auto_export_interval_seconds" => {
                  self.auto_export_interval_seconds = value.parse().unwrap_or(300)
              }
              "auto_export_path" => self.auto_export_path = value.to_string(),
              "auto_export_format" => self.auto_export_format = value.to_string(),
              "auto_update_rates" => self.auto_update_rates = value == "true",
              "currency_rates_auto" => self.currency_rates_auto = value.to_string(),
              "currency_rates_auto_updated_at" => {
                  self.currency_rates_auto_updated_at = value.to_string()
              }
              "onboarded" => self.onboarded = value == "true",
              "update_repo" => self.update_repo = value.to_string(),
              "http_api_enabled" => self.http_api_enabled = value == "true",
              "http_api_port" => self.http_api_port = value.parse().unwrap_or(17321),
              "http_api_secret" => self.http_api_secret = value.to_string(),
              "auto_backup_enabled" => self.auto_backup_enabled = value == "true",
              "hub_url" => self.hub_url = value.to_string(),
              "hub_secret" => self.hub_secret = value.to_string(),
              "hub_sync_minutes" => self.hub_sync_minutes = value.parse().unwrap_or(0),
              "adaptive_refresh" => self.adaptive_refresh = value == "true",
              "tray_metric" => self.tray_metric = value.to_string(),
              "language" => self.language = value.to_string(),
            _ => {}
        }
    }
}

fn parse_bool(v: &str) -> bool {
    matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingEntry {
    #[serde(default = "default_provider")]
    pub provider_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub input_cache_hit: f64,
    #[serde(default)]
    pub input_cache_miss: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default = "default_currency")]
    pub currency: String,
    /// official | custom | example
    #[serde(default = "default_custom_basis")]
    pub basis: String,
    #[serde(default)]
    pub effective_from: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_custom_basis() -> String {
    "custom".into()
}

fn default_true() -> bool {
    true
}

fn default_currency() -> String {
    "CNY".into()
}

fn default_provider() -> String {
    "deepseek".into()
}

#[derive(Debug, Clone, Serialize)]
pub struct ProxyStatus {
    pub running: bool,
    pub port: u16,
}

#[derive(Debug, Serialize)]
  pub struct ExportResult {
      pub path: String,
      pub records: usize,
      /// True when the incremental export found nothing new (nothing rewritten).
      pub skipped: bool,
  }

  /// Result of a "check for updates" query against a GitHub releases feed.
  #[derive(Debug, Clone, Serialize)]
  pub struct UpdateCheck {
      pub ok: bool,
      pub message: String,
      pub has_update: bool,
      pub latest_version: Option<String>,
      pub download_url: Option<String>,
      pub current_version: String,
  }

  /// This device's identity, exposed via the HTTP API and Settings.
  #[derive(Debug, Clone, Serialize)]
  pub struct DeviceInfo {
      pub id: String,
      pub name: String,
      pub platform: String,
      pub version: String,
      pub last_seen: String,
  }

/// Result of a local snapshot export/import (6J). Snapshots are metadata-only
/// JSON files meant to be moved between the user's own devices manually; they
/// never contain API keys, prompt/response bodies or any credentials, and no
/// network transfer is ever performed.
#[derive(Debug, Clone, Serialize)]
pub struct SnapshotResult {
    pub path: String,
    /// usage records written into the snapshot (export) or inserted (import).
    pub records: usize,
    /// usage records skipped on import because request_id already existed.
    pub skipped_records: usize,
    /// pricing rows written (export) or inserted (import).
    pub pricing: usize,
    /// True when the snapshot file was created but contained no data.
    pub empty: bool,
}

/// Budget / forecast / anomaly snapshot (6G).
#[derive(Debug, Clone, Serialize)]
pub struct BudgetStatus {
    pub currency: String,
    pub month_used: f64,
    pub month_budget: f64,
    pub month_percent: Option<f64>,
    pub week_used: f64,
    pub week_budget: f64,
    pub week_percent: Option<f64>,
    pub forecast_month_end: f64,
    pub forecast_percent: Option<f64>,
    pub forecast_exhaust_date: Option<String>,
    pub anomaly_flagged: bool,
    pub anomaly_reason: Option<String>,
    pub month_unpriced_requests: i64,
}

/// One account row for the UI (credentials never cross this boundary).
#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub has_key: bool,
    pub is_active: bool,
}
