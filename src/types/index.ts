/**
 * Shared type definitions for TokenPulse.
 *
 * All Rust-side structs that cross the IPC boundary use the same field names
 * (serde default = camelCase field names in JSON unless annotated).
 */

export type ApiStatus =
  | "no-key"
  | "connecting"
  | "connected"
  | "offline"
  | "error";

export type BalanceLevel = "available" | "low" | "critical" | "unknown";

export type Theme =
  | "dark"
  | "light"
  | "system"
  | "midnight"
  | "graphite"
  | "ocean"
  | "forest"
  | "lavender"
  | "rose"
  | "amber"
  | "obsidian"
  | "slate"
  | "arctic"
  | "sage"
  | "monochrome";

export interface BalanceInfo {
  currency: string;
  total_balance: string;
  granted_balance: string;
  topped_up_balance: string;
}

export interface BalanceData {
  is_available: boolean;
  balance_infos: BalanceInfo[];
}

export interface BalanceResult {
  status: ApiStatus;
  data: BalanceData | null;
  last_success_at: string | null;
  error: string | null;
  account_id: string | null;
}

export interface AccountView {
  id: string;
  name: string;
  has_key: boolean;
  is_active: boolean;
}

/** Provider registry entry (Settings → Providers). */
export interface ProviderDef {
  id: string;
  name: string;
  /** "deepseek" | "openai_compatible" (nothing else is advertised as wired). */
  api_type: string;
  base_url: string;
  default_model: string;
  enabled: boolean;
  builtin: boolean;
}

/** Whether a custom provider already has an API key in the Credential
 * Manager (keys never leave secure storage). */
export interface ProviderKeyStatus {
  provider_id: string;
  has_key: boolean;
}

/** Live per-provider stats derived from usage_records. */
export interface ProviderStat {
  provider: string;
  requests: number;
  total_tokens: number;
  estimated_cost: number;
  priced_request_count: number;
  unpriced_request_count: number;
  last_used_at: string | null;
  sources: string;
}

/** Result of the "check for updates" query. */
export interface UpdateCheckResult {
  ok: boolean;
  message: string;
  has_update: boolean;
  latest_version: string | null;
  download_url: string | null;
  current_version: string;
}

/** This device's identity (HTTP API + Settings). */
export interface DeviceInfo {
  id: string;
  name: string;
  platform: string;
  version: string;
  last_seen: string;
}

/** WSL availability (Windows Subsystem for Linux). */
export interface WslInfo {
  available: boolean;
  distros: string[];
}

/** Manual subscription record + the account's actual month usage cost. */
export interface SubscriptionSummary {
  id: string;
  provider_id: string;
  account_id: string;
  plan: string;
  price: number;
  currency: string;
  start_date: string | null;
  renewal_date: string | null;
  expiration_date: string | null;
  duration_days: number | null;
  month_usage_cost: number;
  month_usage_currency: string;
  break_even_multiple: number | null;
}

export interface KeyStatus {
  has_key: boolean;
}

export interface ConnectionTestResult {
  ok: boolean;
  message: string;
  status_code: number | null;
}

export interface UsageRecord {
  id: number;
  timestamp: string; // ISO 8601 local time "YYYY-MM-DDTHH:MM:SS"
  request_id: string;
  model: string;
  model_canonical: string | null;
  provider_resolved: string | null;
  provider_confidence: string | null;
  provider_evidence: string | null;
  project_id: string | null;
  project_name: string | null;
  workspace_root: string | null;
  repository_root: string | null;
  attribution_confidence: string | null;
  attribution_source: string | null;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  prompt_cache_hit_tokens: number;
  prompt_cache_miss_tokens: number;
  reasoning_tokens: number;
  estimated_cost: number | null;
  currency: string;
  status: string;
  provider_id: string;
  account_id: string;
  session_id: string | null;
  session_title: string | null;
  usage_source: string;
  cost_source: string;
}

export interface UsageRecordInput {
  timestamp?: string;
  request_id?: string;
  model: string;
  model_canonical?: string;
  provider_resolved?: string;
  provider_confidence?: string;
  provider_evidence?: string;
  cwd?: string;
  project_id?: string;
  project_name?: string;
  workspace_root?: string;
  repository_root?: string;
  attribution_confidence?: string;
  attribution_source?: string;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  prompt_cache_hit_tokens?: number;
  prompt_cache_miss_tokens?: number;
  reasoning_tokens?: number;
  estimated_cost?: number;
  currency?: string;
  status?: string;
  provider_id?: string;
  account_id?: string;
  session_id?: string;
  session_title?: string;
  usage_source?: string;
  cost_source?: string;
}

export type UsagePeriod = "today" | "this_week" | "this_month" | "all_time";

export interface UsageStats {
  period: UsagePeriod;
  total_tokens: number;
  prompt_tokens: number;
  completion_tokens: number;
  prompt_cache_hit_tokens: number;
  prompt_cache_miss_tokens: number;
  reasoning_tokens: number;
  requests: number;
  estimated_cost: number;
  currency: string;
  /** Requests whose cost is known (cost_source official/calculated/estimated). */
  priced_request_count: number;
  /** Requests whose cost is unavailable or legacy-unknown. */
  unpriced_request_count: number;
}

export interface SeriesPoint {
  label: string;
  total_tokens: number;
  prompt_tokens: number;
  completion_tokens: number;
  requests: number;
}

export interface ModelStat {
  model: string;
  /** Resolved provider when available, otherwise raw provider_id. */
  provider: string;
  total_tokens: number;
  prompt_tokens: number;
  completion_tokens: number;
  requests: number;
  estimated_cost: number;
  priced_request_count: number;
  unpriced_request_count: number;
  /** ISO timestamp of the most recent request using this model. */
  last_used_at: string | null;
}

export interface SessionSummary {
  provider_id: string;
  account_id: string;
  session_id: string | null;
  session_title: string | null;
  started_at: string;
  last_activity_at: string;
  prompt_tokens: number;
  completion_tokens: number;
  prompt_cache_hit_tokens: number;
  prompt_cache_miss_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  requests: number;
  estimated_cost: number;
  currency: string;
  priced_request_count: number;
  unpriced_request_count: number;
  sources: string;
  models: string;
  project_name: string | null;
  workspace_root: string | null;
  repository_root: string | null;
  attribution_confidence: string | null;
  attribution_source: string | null;
}

export interface AppSettings {
  auto_refresh: boolean;
  refresh_interval_minutes: number; // 0 = manual
  always_on_top: boolean;
  opacity: number; // 0.7 .. 1.0
  theme: Theme;
  start_with_windows: boolean;
  minimize_to_tray: boolean;
  show_notifications: boolean;
  low_balance_warning_enabled: boolean;
  low_balance_threshold: number;
  critical_balance_warning_enabled: boolean;
  critical_balance_threshold: number;
  usage_warning_enabled: boolean;
  usage_warning_tokens: number;
  proxy_enabled: boolean;
  proxy_port: number;
  /** Display currency code (USD/CNY/JPY/...). */
  currency: string;
  /** Window shape: "rounded" | "sharp". */
  window_shape: "rounded" | "sharp";
  /** Optional monthly budget (0 = off) in the display currency. */
  monthly_budget: number;
  /** Optional weekly budget (0 = off) in the display currency. */
  weekly_budget: number;
  /** Window size preset: "compact" | "normal" | "expanded". */
  window_size: "compact" | "normal" | "expanded";
  /** User theme overrides as JSON. Empty = off. */
  custom_theme_json: string;
  /** Custom background image file name in the app data dir. Empty = off. */
  bg_image: string;
  bg_opacity: number;
  bg_blur: number;
    bg_brightness: number;
    bg_fit: "cover" | "contain" | "fill";
    /** Optional exchange rates as JSON: {"CNY":{"USD":0.14,...}} = 1 base -> N target. */
    currency_rates: string;
    /**
     * Overview homepage module order/visibility as a JSON array of module
     * keys (e.g. ["provider","balance","usage","cost","top_recent",
     * "budget","chart"]). Keys present = shown, in order; missing = hidden.
     */
    overview_modules: string;
    /** Auto-export usage records to a file on a timer (off by default). */
    auto_export_enabled: boolean;
    auto_export_interval_seconds: number;
    auto_export_path: string;
    auto_export_format: "csv" | "json";
    /** Auto-fetch exchange rates daily (fills gaps when manual rate missing). */
    auto_update_rates: boolean;
    /** Last successful auto rate refresh (ISO) — read-only display. */
    currency_rates_auto: string;
    currency_rates_auto_updated_at: string;
    /** First-run onboarding was acknowledged. */
    onboarded: boolean;
    /** GitHub repo "owner/name" used by Check for Updates ("" = not set). */
    update_repo: string;
    /** Local read-only HTTP API (off by default). */
    http_api_enabled: boolean;
    http_api_port: number;
    http_api_secret: string;
    /** Daily auto backup of the SQLite database (keeps the last 7). */
    auto_backup_enabled: boolean;
    /** Hub auto-sync: remote URL + secret + interval minutes (0 = off). */
    hub_url: string;
    hub_secret: string;
    hub_sync_minutes: number;
    /** Adapt the refresh interval to recent usage velocity. */
    adaptive_refresh: boolean;
    /** Tray summary metric: "tokens" | "cost" | "balance" | "quota". */
    tray_metric: "tokens" | "cost" | "balance" | "quota";
    /** UI language code ("zh" | "en" | "ja" | ...). Default Chinese. */
    language: string;
}

export interface BudgetStatus {
  currency: string;
  month_used: number;
  month_budget: number;
  month_percent: number | null;
  week_used: number;
  week_budget: number;
  week_percent: number | null;
  forecast_month_end: number;
  forecast_percent: number | null;
  forecast_exhaust_date: string | null;
  anomaly_flagged: boolean;
  anomaly_reason: string | null;
  month_unpriced_requests: number;
}

export interface CostHealthItem {
  reason: string;
  count: number;
}

export interface BackfillResult {
  scanned_files: number;
  updated_records: number;
}

export interface DailyAnalytics {
  day: string;
  total_tokens: number;
  estimated_cost: number;
  requests: number;
  cache_hit_tokens: number;
  cache_miss_tokens: number;
  reasoning_tokens: number;
  cache_hit_rate: number | null;
}

export interface DimensionStat {
  key: string;
  total_tokens: number;
  estimated_cost: number;
  requests: number;
  priced_request_count: number;
  unpriced_request_count: number;
  cache_hit_rate: number | null;
}

export interface SourceCount {
  source: string;
  count: number;
}

export interface DiagnosticsReport {
  db_version: number;
  record_count: number;
  records_by_source: SourceCount[];
  total_tokens: number;
  priced_requests: number;
  unpriced_requests: number;
}

export interface PricingEntry {
  provider_id: string;
  model: string;
  input_cache_hit: number;
  input_cache_miss: number;
  output: number;
  currency: string;
  /** official | custom | example */
  basis: string;
  effective_from: string | null;
  enabled: boolean;
}

export interface ProxyStatus {
  running: boolean;
  port: number;
}

export type CaptureMethod =
  | "local_transcript"
  | "local_proxy"
  | "manual"
  | "unsupported";

export interface ToolDetection {
  tool_id: string;
  display_name: string;
  installed: boolean;
  detection_method: string;
  data_path: string | null;
  config_path: string | null;
  capture_method: CaptureMethod;
  /** supported | unavailable | unverified | not_installed */
  local_capture: string;
  /** supported | blocked | manual | unverified | not_installed */
  proxy_configuration: string;
  /** local_transcript | proxy | manual | unavailable */
  preferred_method: string;
  /** openai-chat | openai-responses | anthropic-messages | null */
  protocol: string | null;
  configuration_supported: boolean;
  currently_configured: boolean;
  can_capture: boolean;
  status: string;
  detail: string;
  last_activity_at: string | null;
}

export interface CaptureStatusReport {
  automatic: boolean;
  tools: ToolDetection[];
}

export interface ScanResult {
  tool_id: string;
  scanned: boolean;
  new_records: number;
  message: string;
}

export interface ConfigureResult {
  tool_id: string;
  ok: boolean;
  message: string;
  backup_path: string | null;
  verified: boolean;
}

export interface RestoreResult {
  tool_id: string;
  ok: boolean;
  message: string;
  restored_path: string | null;
}

export interface ExportResult {
  path: string;
  records: number;
  skipped: boolean;
}

/** Result of a local snapshot export/import (6J, metadata-only, local-only). */
export interface SnapshotResult {
  path: string;
  records: number;
  skipped_records: number;
  pricing: number;
  empty: boolean;
}

export interface AppSnapshot {
  settings: AppSettings;
  pricing: PricingEntry[];
  balance: BalanceResult;
  has_key: boolean;
  proxy: ProxyStatus;
}

export interface ToastMessage {
  kind: "info" | "success" | "warning" | "error";
  text: string;
}
