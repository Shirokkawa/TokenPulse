import type { AppSettings } from "../types";

/**
 * Reference exchange rates relative to CNY (1 CNY = X <target>).
 * Approximate defaults so Display Currency works out of the box; every value
 * is user-editable in Settings → Currency and clearly labelled as reference.
 */
export const DEFAULT_CURRENCY_RATES: Record<string, Record<string, number>> = {
  CNY: {
    USD: 0.14,
    EUR: 0.13,
    GBP: 0.11,
    JPY: 21.0,
    KRW: 192.0,
    TWD: 4.5,
    HKD: 1.09,
  },
};

/** Overview homepage modules, in default display order. */
export const DEFAULT_OVERVIEW_MODULES = [
  "provider",
  "balance",
  "usage",
  "cost",
  "top_recent",
  "budget",
  "chart",
] as const;

/** Parse the overview_modules setting defensively; always returns valid keys. */
export function parseOverviewModules(json: string): string[] {
  if (!json || !json.trim()) return [...DEFAULT_OVERVIEW_MODULES];
  try {
    const v = JSON.parse(json) as unknown;
    if (Array.isArray(v)) {
      const valid = new Set<string>(DEFAULT_OVERVIEW_MODULES);
      const seen = new Set<string>();
      const out: string[] = [];
      for (const k of v) {
        if (typeof k === "string" && valid.has(k) && !seen.has(k)) {
          seen.add(k);
          out.push(k);
        }
      }
      return out;
    }
  } catch {
    /* fall through to default */
  }
  return [...DEFAULT_OVERVIEW_MODULES];
}

export const DEFAULT_SETTINGS: AppSettings = {
  auto_refresh: true,
  refresh_interval_minutes: 5,
  always_on_top: true,
  opacity: 0.95,
  theme: "dark",
  start_with_windows: false,
  minimize_to_tray: true,
  show_notifications: true,
  low_balance_warning_enabled: true,
  low_balance_threshold: 10,
  critical_balance_warning_enabled: true,
  critical_balance_threshold: 2,
  usage_warning_enabled: false,
  usage_warning_tokens: 10_000_000,
  proxy_enabled: false,
  proxy_port: 8765,
  currency: "CNY",
  window_shape: "rounded",
  monthly_budget: 0,
  weekly_budget: 0,
  window_size: "normal",
  custom_theme_json: "",
  bg_image: "",
  bg_opacity: 0.30,
  bg_blur: 0,
  bg_brightness: 1,
  bg_fit: "cover",
  currency_rates: JSON.stringify(DEFAULT_CURRENCY_RATES),
  overview_modules: JSON.stringify(DEFAULT_OVERVIEW_MODULES),
  auto_export_enabled: false,
  auto_export_interval_seconds: 300,
  auto_export_path: "",
  auto_export_format: "csv",
  auto_update_rates: true,
  currency_rates_auto: "",
  currency_rates_auto_updated_at: "",
  onboarded: false,
  update_repo: "",
  http_api_enabled: false,
  http_api_port: 17321,
  http_api_secret: "",
  auto_backup_enabled: true,
  hub_url: "",
  hub_secret: "",
  hub_sync_minutes: 0,
  adaptive_refresh: false,
  tray_metric: "tokens",
  language: "zh",
};

/** Merge server-provided settings over defaults (defensive). */
export function mergeSettings(partial: Partial<AppSettings>): AppSettings {
  return { ...DEFAULT_SETTINGS, ...partial };
}
