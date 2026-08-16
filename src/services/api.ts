import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AccountView,
  BackfillResult,
  BalanceResult,
  BudgetStatus,
  CaptureStatusReport,
  ConfigureResult,
  ConnectionTestResult,
  CostHealthItem,
  DailyAnalytics,
  DeviceInfo,
  DiagnosticsReport,
  DimensionStat,
  ExportResult,
  KeyStatus,
  ModelStat,
  PricingEntry,
  ProviderDef,
  ProviderKeyStatus,
  ProviderStat,
  ProxyStatus,
  RestoreResult,
  SessionSummary,
  ScanResult,
  SeriesPoint,
  SnapshotResult,
  SubscriptionSummary,
  ToolDetection,
  UpdateCheckResult,
  UsageRecord,
  WslInfo,
  UsageRecordInput,
  UsageStats,
  UsagePeriod,
} from "../types";

type SubscriptionDef = Omit<
  SubscriptionSummary,
  "month_usage_cost" | "month_usage_currency" | "break_even_multiple"
>;

/** Safe wrapper that converts Tauri errors into readable JS errors. */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    // Tauri errors are strings by default
    const msg = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    throw new Error(msg);
  }
}

export const api = {
  // ---------- API key ----------
  getApiKeyStatus: () => call<KeyStatus>("get_api_key_status"),
  saveApiKey: (key: string) => call<void>("save_api_key", { key }),
  clearApiKey: () => call<void>("clear_api_key"),
  testConnection: (key?: string) =>
    call<ConnectionTestResult>("test_connection", key ? { key } : undefined),

  // ---------- Balance ----------
  refreshBalance: () => call<BalanceResult>("refresh_balance"),
  getBalance: () => call<BalanceResult>("get_balance"),

  // ---------- Accounts (6E) ----------
  getAccounts: () => call<AccountView[]>("get_accounts"),
  addAccount: (name: string, apiKey: string) =>
    call<AccountView>("add_account", { name, apiKey }),
  removeAccount: (accountId: string) =>
    call<void>("remove_account", { accountId }),
  setActiveAccount: (accountId: string) =>
    call<void>("set_active_account", { accountId }),

  // ---------- Providers (Phase 9) ----------
  getProviders: () => call<ProviderDef[]>("get_providers"),
  getProviderStats: () => call<ProviderStat[]>("get_provider_stats"),
  addProvider: (
    name: string,
    apiType: string,
    baseUrl: string,
    defaultModel: string,
  ) => call<ProviderDef>("add_provider", { name, apiType, baseUrl, defaultModel }),
  updateProvider: (
    id: string,
    patch: {
      name?: string;
      baseUrl?: string;
      defaultModel?: string;
      enabled?: boolean;
    },
  ) =>
    call<ProviderDef>("update_provider", {
      id,
      name: patch.name,
      baseUrl: patch.baseUrl,
      defaultModel: patch.defaultModel,
      enabled: patch.enabled,
    }),
  removeProvider: (id: string) => call<void>("remove_provider", { id }),
  getProviderKeyStatuses: () => call<ProviderKeyStatus[]>("get_provider_key_statuses"),
  saveProviderApiKey: (providerId: string, key: string) =>
    call<void>("save_provider_api_key", { providerId, key }),
  clearProviderApiKey: (providerId: string) =>
    call<void>("clear_provider_api_key", { providerId }),
  testCustomProvider: (providerId: string) =>
    call<ConnectionTestResult>("test_custom_provider", { providerId }),
  refreshCustomProviderModels: (providerId: string) =>
    call<string[]>("refresh_custom_provider_models", { providerId }),

  // ---------- Subscriptions (Phase 20) ----------
  getSubscriptions: () => call<SubscriptionSummary[]>("get_subscriptions"),
  addSubscription: (input: {
    providerId: string;
    accountId: string;
    plan: string;
    price: number;
    currency: string;
    startDate?: string;
    renewalDate?: string;
    expirationDate?: string;
    durationDays?: number;
  }) =>
    call<SubscriptionDef>("add_subscription", {
      providerId: input.providerId,
      accountId: input.accountId,
      plan: input.plan,
      price: input.price,
      currency: input.currency,
      startDate: input.startDate,
      renewalDate: input.renewalDate,
      expirationDate: input.expirationDate,
      durationDays: input.durationDays,
    }),
  updateSubscription: (
    id: string,
    patch: {
      plan?: string;
      price?: number;
      currency?: string;
      renewalDate?: string | null;
      expirationDate?: string | null;
      durationDays?: number | null;
    },
  ) =>
    call<SubscriptionDef>("update_subscription", {
      id,
      plan: patch.plan,
      price: patch.price,
      currency: patch.currency,
      renewalDate: patch.renewalDate,
      expirationDate: patch.expirationDate,
      durationDays: patch.durationDays,
    }),
  removeSubscription: (id: string) => call<void>("remove_subscription", { id }),

  // ---------- Settings / pricing ----------
  getSettings: () => call<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings, mutationId?: number) =>
    call<void>("save_settings", { settings, mutationId: mutationId ?? 0 }),
  setWindowOpacity: (opacity: number) => call<void>("set_window_opacity", { opacity }),
  refreshCurrencyRates: () => call<string>("refresh_currency_rates"),
  refreshModels: () => call<string[]>("refresh_models"),
  checkUpdate: () => call<UpdateCheckResult>("check_update"),
  hubPush: (url: string, secret?: string) =>
    call<SnapshotResult>("hub_push", { url, secret }),
  hubPull: (url: string, secret?: string) =>
    call<SnapshotResult>("hub_pull", { url, secret }),
  getDeviceInfo: () => call<DeviceInfo>("get_device_info"),
  setDeviceName: (name: string) => call<void>("set_device_name", { name }),
  getWslStatus: () => call<WslInfo>("get_wsl_status"),
  getPricing: () => call<PricingEntry[]>("get_pricing"),
  savePricing: (entries: PricingEntry[]) => call<void>("save_pricing", { entries }),
  getModelAliases: () => call<Record<string, string>>("get_model_aliases"),
  getRecordedModels: () => call<string[]>("get_recorded_models"),
  saveModelAliases: (aliases: Record<string, string>) =>
    call<{ updated_records: number }>("save_model_aliases", { aliases }),

  // ---------- Usage / stats ----------
  getUsageStats: (period: UsagePeriod) =>
    call<UsageStats>("get_usage_stats", { period }),
  getUsageSeries: (mode: "hourly" | "daily", count: number) =>
    call<SeriesPoint[]>("get_usage_series", { mode, count }),
  getModelStats: (since?: string) =>
    call<ModelStat[]>("get_model_stats", since ? { since } : {}),
  getSessions: (since?: string) =>
    call<SessionSummary[]>("get_sessions", since ? { since } : {}),
  getSessionRecords: (
    providerId: string,
    accountId: string,
    sessionId: string,
    limit: number,
  ) => call<UsageRecord[]>("get_session_records", { providerId, accountId, sessionId, limit }),
  backfillResolve: () => call<BackfillResult>("backfill_resolution"),
  getCostHealth: () => call<CostHealthItem[]>("get_cost_health"),
  getDailyAnalytics: (days: number) =>
    call<DailyAnalytics[]>("get_daily_analytics", { days }),
  getDimensionRanking: (dimension: string, limit: number) =>
    call<DimensionStat[]>("get_dimension_ranking", { dimension, limit }),
  getDiagnostics: () => call<DiagnosticsReport>("get_diagnostics"),
  getBudgetStatus: () => call<BudgetStatus>("get_budget_status"),
  insertUsageRecord: (record: UsageRecordInput) =>
    call<number>("insert_usage_record", { record }),
  getRecentRecords: (limit: number) =>
    call<UsageRecord[]>("get_recent_records", { limit }),
  exportUsage: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_usage", { path, format }),
    exportSessions: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_sessions", { path, format }),
  exportModels: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_models", { path, format }),
  exportCosts: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_costs", { path, format }),
  exportProjects: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_projects", { path, format }),
  exportSubscriptions: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_subscriptions", { path, format }),
  exportProviders: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_providers", { path, format }),
  exportAccounts: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_accounts", { path, format }),
  exportUsageIncremental: (path: string, format: "csv" | "json") =>
    call<ExportResult>("export_usage_incremental", { path, format }),
  exportSnapshot: (path: string) => call<SnapshotResult>("export_snapshot", { path }),
  importSnapshot: (path: string) => call<SnapshotResult>("import_snapshot", { path }),
  backupDatabase: (path: string) => call<string>("backup_database", { path }),
  restoreDatabase: (path: string) => call<string>("restore_database", { path }),
  clearUsageHistory: () => call<void>("clear_usage_history"),

  // ---------- Proxy ----------
  getProxyStatus: () => call<ProxyStatus>("get_proxy_status"),
  setProxyEnabled: (enabled: boolean) =>
    call<ProxyStatus>("set_proxy_enabled", { enabled }),

  // ---------- Capture Manager (Phase 4.5) ----------
  detectTools: () => call<ToolDetection[]>("detect_tools"),
  getCaptureStatus: () => call<CaptureStatusReport>("get_capture_status"),
  scanTranscripts: () => call<ScanResult[]>("scan_transcripts"),
  configureTool: (toolId: string) =>
    call<ConfigureResult>("configure_tool", { toolId }),
  restoreToolConfig: (toolId: string) =>
    call<RestoreResult>("restore_tool_config", { toolId }),

  // ---------- Custom background (Phase 14) ----------
  setBackgroundImage: (sourcePath: string) =>
    call<string>("set_background_image", { sourcePath }),
  clearBackgroundImage: () => call<void>("clear_background_image"),
  getBackgroundPath: () => call<string>("get_background_path"),
  openExternalUrl: (url: string) => call<void>("open_external_url", { url }),
};
