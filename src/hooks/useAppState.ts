import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api } from "../services/api";
import {
  activeCaptureToolNames,
  hasAutomaticCapture,
} from "../services/captureFormat";
import { mergeSettings } from "../services/storage";
import { EMPTY_SERIES, EMPTY_STATS } from "../services/usage";
import { computeUsageStatus, type UsageStatusResult } from "../services/usageStatus";
import { adaptiveIntervalMinutes } from "../services/adaptive";
import { normalizeLang, t } from "../i18n";
import type {
  AppSettings,
  AccountView,
  BalanceResult,
  BudgetStatus,
  CostHealthItem,
  CaptureStatusReport,
  ConfigureResult,
  ConnectionTestResult,
  DailyAnalytics,
  DiagnosticsReport,
  DimensionStat,
  ModelStat,
  PricingEntry,
  ProviderDef,
  ProviderKeyStatus,
  ProviderStat,
  ProxyStatus,
  SessionSummary,
  SeriesPoint,
  SubscriptionSummary,
  ToastMessage,
  UsagePeriod,
  UsageRecord,
  UsageStats,
} from "../types";

export type PageId =
  | "overview"
  | "usage"
  | "models"
  | "sessions"
  | "diagnostics"
  | "settings";

/** Monotonic id for settings mutations — last user action wins. */
let settingsMutationSeq = 0;

interface AppState {
  ready: boolean;
  page: PageId;
  settings: AppSettings;
  pricing: PricingEntry[];
  hasKey: boolean;
  balance: BalanceResult | null;
  balanceLoading: boolean;
  stats: Record<UsagePeriod, UsageStats>;
  series: SeriesPoint[];
  seriesMode: "hourly" | "daily";
  seriesCount: number;
  models: ModelStat[];
  modelsLoading: boolean;
  modelsSince: string | null;
  costHealth: CostHealthItem[];
  dailyAnalytics: DailyAnalytics[];
  analyticsRange: number;
  dimensionStats: DimensionStat[];
  dimension: string;
  diagnostics: DiagnosticsReport | null;
  budget: BudgetStatus | null;
  accounts: AccountView[];
  providers: ProviderDef[];
  providerKeyStatuses: ProviderKeyStatus[];
  providerStats: ProviderStat[];
  subscriptions: SubscriptionSummary[];
  sessions: SessionSummary[];
  sessionsLoading: boolean;
  sessionsSince: string | null;
  proxy: ProxyStatus | null;
  capture: CaptureStatusReport | null;
  lastRecord: UsageRecord | null;
  recentActivity: UsageRecord[];
  bgUrl: string | null;
  toasts: ToastMessage[];
  lastRefreshAt: string | null;
}

const EMPTY_STATS_MAP: Record<UsagePeriod, UsageStats> = {
  today: { ...EMPTY_STATS, period: "today" },
  this_week: { ...EMPTY_STATS, period: "this_week" },
  this_month: { ...EMPTY_STATS, period: "this_month" },
  all_time: { ...EMPTY_STATS, period: "all_time" },
};

export function useAppState() {
  const [state, setState] = useState<AppState>({
    ready: false,
    page: "overview",
    settings: mergeSettings({}),
    pricing: [],
    hasKey: false,
    balance: null,
    balanceLoading: false,
    stats: EMPTY_STATS_MAP,
    series: EMPTY_SERIES,
    seriesMode: "hourly",
    seriesCount: 24,
    models: [],
    modelsLoading: false,
    modelsSince: null,
    costHealth: [],
    dailyAnalytics: [],
    analyticsRange: 30,
    dimensionStats: [],
    dimension: "model",
    diagnostics: null,
    budget: null,
    accounts: [],
    providers: [],
    providerKeyStatuses: [],
    providerStats: [],
    subscriptions: [],
    sessions: [],
    sessionsLoading: false,
    sessionsSince: null,
    proxy: null,
    capture: null,
    lastRecord: null,
    recentActivity: [],
    bgUrl: null,
    toasts: [],
    lastRefreshAt: null,
  });

  const stateRef = useRef(state);
  stateRef.current = state;
  const lang = normalizeLang(state.settings.language);

  const pushToast = useCallback((toast: Omit<ToastMessage, "id">) => {
    const full = { ...toast } as ToastMessage;
    setState((s) => ({ ...s, toasts: [...s.toasts.slice(-2), full] }));
    window.setTimeout(() => {
      setState((s) => ({ ...s, toasts: s.toasts.filter((t) => t !== full) }));
    }, 4200);
  }, []);

  const loadStats = useCallback(async (periods: UsagePeriod[]) => {
    try {
      const results = await Promise.all(
        periods.map((p) => api.getUsageStats(p).catch(() => ({ ...EMPTY_STATS, period: p }))),
      );
      const map: Record<UsagePeriod, UsageStats> = { ...EMPTY_STATS_MAP };
      for (const r of results) map[r.period] = r;
      setState((s) => ({ ...s, stats: map }));
    } catch {
      /* keep last known stats */
    }
  }, []);

  const loadSeries = useCallback(
    async (mode: "hourly" | "daily", count: number) => {
      try {
        const series = await api.getUsageSeries(mode, count);
        setState((s) => ({ ...s, series, seriesMode: mode, seriesCount: count }));
      } catch {
        setState((s) => ({ ...s, series: EMPTY_SERIES }));
      }
    },
    [],
  );

  const loadModels = useCallback(async (since?: string) => {
    const effectiveSince = since ?? stateRef.current.modelsSince;
    setState((s) => ({ ...s, modelsLoading: true }));
    try {
      const models = await api.getModelStats(effectiveSince ?? undefined);
      setState((s) => ({ ...s, models, modelsLoading: false, modelsSince: effectiveSince }));
    } catch {
      setState((s) => ({
        ...s,
        models: [],
        modelsLoading: false,
        modelsSince: effectiveSince,
      }));
    }
  }, []);

  const loadCostHealth = useCallback(async () => {
    try {
      const costHealth = await api.getCostHealth();
      setState((s) => ({ ...s, costHealth }));
    } catch {
      setState((s) => ({ ...s, costHealth: [] }));
    }
  }, []);

  const loadDailyAnalytics = useCallback(async (range: number) => {
    try {
      const dailyAnalytics = await api.getDailyAnalytics(range);
      setState((s) => ({ ...s, dailyAnalytics, analyticsRange: range }));
    } catch {
      setState((s) => ({ ...s, dailyAnalytics: [] }));
    }
  }, []);

  const loadDimension = useCallback(async (dimension: string) => {
    try {
      const dimensionStats = await api.getDimensionRanking(dimension, 8);
      setState((s) => ({ ...s, dimensionStats, dimension }));
    } catch {
      setState((s) => ({ ...s, dimensionStats: [] }));
    }
  }, []);

  const loadDiagnostics = useCallback(async () => {
    try {
      const diagnostics = await api.getDiagnostics();
      setState((s) => ({ ...s, diagnostics }));
    } catch {
      setState((s) => ({ ...s, diagnostics: null }));
    }
  }, []);

  const loadBudget = useCallback(async () => {
    try {
      const budget = await api.getBudgetStatus();
      setState((s) => ({ ...s, budget }));
    } catch {
      setState((s) => ({ ...s, budget: null }));
    }
  }, []);

  const loadAccounts = useCallback(async () => {
    try {
      const accounts = await api.getAccounts();
      setState((s) => ({ ...s, accounts }));
    } catch {
      setState((s) => ({ ...s, accounts: [] }));
    }
  }, []);

  const loadProviders = useCallback(async () => {
    try {
      const [providers, providerStats, providerKeyStatuses] = await Promise.all([
        api.getProviders(),
        api.getProviderStats(),
        api.getProviderKeyStatuses(),
      ]);
      setState((s) => ({ ...s, providers, providerStats, providerKeyStatuses }));
    } catch {
      setState((s) => ({
        ...s,
        providers: [],
        providerStats: [],
        providerKeyStatuses: [],
      }));
    }
  }, []);

  const loadSubscriptions = useCallback(async () => {
    try {
      const subscriptions = await api.getSubscriptions();
      setState((s) => ({ ...s, subscriptions }));
    } catch {
      setState((s) => ({ ...s, subscriptions: [] }));
    }
  }, []);

  const loadSessions = useCallback(async (since?: string) => {
    const effectiveSince = since ?? stateRef.current.sessionsSince;
    setState((s) => ({ ...s, sessionsLoading: true }));
    try {
      const sessions = await api.getSessions(effectiveSince ?? undefined);
      setState((s) => ({ ...s, sessions, sessionsLoading: false, sessionsSince: effectiveSince }));
    } catch {
      setState((s) => ({
        ...s,
        sessions: [],
        sessionsLoading: false,
        sessionsSince: effectiveSince,
      }));
    }
  }, []);

  const refreshBalance = useCallback(
    async (showLoading = true) => {
      setState((s) => ({ ...s, balanceLoading: showLoading }));
      try {
        const balance = await api.refreshBalance();
        setState((s) => ({
          ...s,
          balance,
          balanceLoading: false,
          lastRefreshAt: new Date().toISOString(),
        }));
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        setState((s) => ({
          ...s,
          balance: {
            status: "error",
            data: s.balance?.data ?? null,
            last_success_at: s.balance?.last_success_at ?? null,
            error: msg,
            account_id: s.balance?.account_id ?? null,
          },
          balanceLoading: false,
        }));
        pushToast({ kind: "error", text: t(lang, "toast.refreshFail").replace("{msg}", msg) });
      }
    },
    [pushToast],
  );

  const loadEverything = useCallback(async () => {
    const [recent, last] = await Promise.all([
      api.getRecentRecords(8).catch(() => []),
      api.getRecentRecords(1).catch(() => []),
    ]);
    await Promise.all([
      loadStats(["today", "this_week", "this_month", "all_time"]),
      loadSeries(stateRef.current.seriesMode, stateRef.current.seriesCount),
      loadModels(),
      loadCostHealth(),
      loadDiagnostics(),
      loadBudget(),
      loadAccounts(),
      loadProviders(),
      loadSubscriptions(),
      loadSessions(),
    ]);
    setState((s) => ({ ...s, lastRecord: last[0] ?? null, recentActivity: recent }));
  }, [loadStats, loadSeries, loadModels, loadSessions, loadCostHealth, loadDiagnostics, loadBudget, loadAccounts, loadProviders, loadSubscriptions]);

  const refreshBackground = useCallback(async (fileName: string) => {
    if (!fileName) {
      setState((s) => ({ ...s, bgUrl: null }));
      return;
    }
    try {
      const path = await api.getBackgroundPath();
      setState((s) => ({ ...s, bgUrl: path ? convertFileSrc(path) : null }));
    } catch {
      setState((s) => ({ ...s, bgUrl: null }));
    }
  }, []);

  const usageStatus = useMemo<UsageStatusResult>(
    () =>
      computeUsageStatus(
        {
          proxyRunning: state.proxy?.running ?? false,
          hasKey: state.hasKey,
          todayTokens: state.stats.today.total_tokens,
          todayRequests: state.stats.today.requests,
          hasAnyRecords: !!state.lastRecord,
          lastCapturedAt: state.lastRecord?.timestamp ?? null,
          latestUsageSource: state.lastRecord?.usage_source ?? null,
          proxyPort: state.settings.proxy_port,
          automaticCapture:
            (state.proxy?.running ?? false) ||
            hasAutomaticCapture(state.capture?.tools ?? []),
          captureToolLabels: activeCaptureToolNames(state.capture?.tools ?? []),
        },
        normalizeLang(state.settings.language),
      ),
    [state.proxy, state.hasKey, state.stats.today, state.lastRecord, state.settings.proxy_port, state.capture],
  );

  const refreshCaptureStatus = useCallback(async () => {
    try {
      const capture = await api.getCaptureStatus();
      setState((s) => ({ ...s, capture }));
    } catch {
      /* keep last known capture status */
    }
  }, []);

  const refreshAll = useCallback(async () => {
    await Promise.all([refreshBalance(false), loadEverything()]);
  }, [refreshBalance, loadEverything]);

  const addAccount = useCallback(
    async (name: string, apiKey: string) => {
      try {
        await api.addAccount(name, apiKey);
        await loadAccounts();
      pushToast({ kind: "success", text: t(lang, "toast.accountAdded") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.accountAddFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadAccounts],
  );

  const removeAccount = useCallback(
    async (accountId: string) => {
      try {
        await api.removeAccount(accountId);
        await loadAccounts();
        await loadEverything();
      pushToast({ kind: "info", text: t(lang, "toast.accountDeleted") });
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.accountDeleteFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
      }
    },
    [pushToast, loadAccounts, loadEverything],
  );

  const setActiveAccount = useCallback(
    async (accountId: string) => {
      try {
        await api.setActiveAccount(accountId);
        await loadAccounts();
        // hasKey reflects the ACTIVE account's key status, not the previous one.
        const keyStatus = await api.getApiKeyStatus();
        setState((s) => ({ ...s, hasKey: keyStatus.has_key }));
        void refreshBalance(false);
      pushToast({ kind: "success", text: t(lang, "toast.accountSwitched") });
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.accountSwitchFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
      }
    },
    [pushToast, loadAccounts, refreshBalance],
  );

  const addProvider = useCallback(
    async (
      name: string,
      apiType: string,
      baseUrl: string,
      defaultModel: string,
    ): Promise<ProviderDef | null> => {
      try {
        const def = await api.addProvider(name, apiType, baseUrl, defaultModel);
        await loadProviders();
      pushToast({ kind: "success", text: t(lang, "toast.providerAdded").replace("{name}", def.name) });
        return def;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerAddFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return null;
      }
    },
    [pushToast, loadProviders],
  );

  const updateProvider = useCallback(
    async (
      id: string,
      patch: { name?: string; baseUrl?: string; defaultModel?: string; enabled?: boolean },
    ) => {
      try {
        await api.updateProvider(id, patch);
        await loadProviders();
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerUpdateFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadProviders],
  );

  const removeProvider = useCallback(
    async (id: string) => {
      try {
        await api.removeProvider(id);
        await loadProviders();
      pushToast({ kind: "info", text: t(lang, "toast.providerDeleted") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerDeleteFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadProviders],
  );

  const saveProviderApiKey = useCallback(
    async (providerId: string, key: string): Promise<boolean> => {
      try {
        await api.saveProviderApiKey(providerId, key);
        await loadProviders();
      pushToast({ kind: "success", text: t(lang, "toast.providerKeySaved") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerKeySaveFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadProviders],
  );

  const clearProviderApiKey = useCallback(
    async (providerId: string): Promise<boolean> => {
      try {
        await api.clearProviderApiKey(providerId);
        await loadProviders();
      pushToast({ kind: "info", text: t(lang, "toast.providerKeyCleared") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerKeyClearFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadProviders],
  );

  const testCustomProvider = useCallback(
    async (providerId: string): Promise<ConnectionTestResult | null> => {
      try {
        return await api.testCustomProvider(providerId);
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.providerTestFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return null;
      }
    },
    [pushToast],
  );

  const refreshCustomProviderModels = useCallback(
    async (providerId: string): Promise<string[] | null> => {
      try {
        const models = await api.refreshCustomProviderModels(providerId);
        await loadProviders();
      pushToast({ kind: "success", text: t(lang, "toast.modelsPulled").replace("{n}", String(models.length)) });
        return models;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.modelsPullFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return null;
      }
    },
    [pushToast, loadProviders],
  );

  const addSubscription = useCallback(
    async (input: Parameters<typeof api.addSubscription>[0]) => {
      try {
        await api.addSubscription(input);
        await loadSubscriptions();
      pushToast({ kind: "success", text: t(lang, "toast.subAdded") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.subAddFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadSubscriptions],
  );

  const updateSubscription = useCallback(
    async (id: string, patch: Parameters<typeof api.updateSubscription>[1]) => {
      try {
        await api.updateSubscription(id, patch);
        await loadSubscriptions();
      pushToast({ kind: "success", text: t(lang, "toast.subUpdated") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.subUpdateFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadSubscriptions],
  );

  const removeSubscription = useCallback(
    async (id: string) => {
      try {
        await api.removeSubscription(id);
        await loadSubscriptions();
      pushToast({ kind: "info", text: t(lang, "toast.subDeleted") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.subDeleteFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, loadSubscriptions],
  );

  const backfillResolve = useCallback(async () => {
    try {
      const result = await api.backfillResolve();
      pushToast({
        kind: "success",
        text: t(lang, "toast.backfillDone").replace("{n}", String(result.updated_records)),
      });
      void refreshAll();
      void loadCostHealth();
      return result;
    } catch (e) {
      pushToast({
        kind: "error",
        text: t(lang, "toast.backfillFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
      return null;
    }
  }, [pushToast, refreshAll, loadCostHealth]);

  const scanTranscripts = useCallback(async () => {
    try {
      const results = await api.scanTranscripts();
      const newTotal = results.reduce((n, r) => n + r.new_records, 0);
      if (newTotal > 0) {
      pushToast({ kind: "success", text: t(lang, "toast.importedRecords").replace("{n}", String(newTotal)) });
        void refreshAll();
      } else {
      pushToast({ kind: "info", text: t(lang, "toast.noNewRecords") });
      }
      void refreshCaptureStatus();
      return results;
    } catch (e) {
      pushToast({
        kind: "error",
        text: t(lang, "toast.scanFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
      return [];
    }
  }, [pushToast, refreshAll, refreshCaptureStatus]);

  const configureTool = useCallback(
    async (toolId: string): Promise<ConfigureResult | null> => {
      try {
        const result = await api.configureTool(toolId);
        pushToast({
          kind: result.ok ? "success" : "warning",
          text: result.message,
        });
        void refreshCaptureStatus();
        void refreshAll();
        return result;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.configureFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return null;
      }
    },
    [pushToast, refreshCaptureStatus, refreshAll],
  );

  const restoreToolConfig = useCallback(
    async (toolId: string) => {
      try {
        const result = await api.restoreToolConfig(toolId);
        pushToast({
          kind: result.ok ? "success" : "warning",
          text: result.message,
        });
        void refreshCaptureStatus();
        void refreshAll();
        return result;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.restoreFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return null;
      }
    },
    [pushToast, refreshCaptureStatus, refreshAll],
  );

  const enableProxy = useCallback(async () => {
    try {
      const status = await api.setProxyEnabled(true);
      setState((s) => ({ ...s, proxy: status }));
      pushToast({ kind: "success", text: t(lang, "toast.proxyStarted") });
      return true;
    } catch (e) {
      pushToast({
        kind: "error",
        text: t(lang, "toast.proxyStartFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
      return false;
    }
  }, [pushToast]);

  // Initial load
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [settings, pricing, keyStatus, balance, proxy, capture] = await Promise.all([
          api.getSettings(),
          api.getPricing(),
          api.getApiKeyStatus(),
          api.getBalance().catch(() => null),
          api.getProxyStatus().catch(() => null),
          api.getCaptureStatus().catch(() => null),
        ]);
        if (cancelled) return;
        const merged = mergeSettings(settings);
        setState((s) => ({
          ...s,
          ready: true,
          settings: merged,
          pricing,
          hasKey: keyStatus.has_key,
          balance,
          proxy,
          capture,
          seriesMode: "hourly",
          seriesCount: 24,
        }));
        void refreshBackground(merged.bg_image);
        void loadEverything();
        // If no API key, do not hammer the API.
        if (keyStatus.has_key) {
          void refreshBalance(false);
        } else {
          setState((s) => ({
            ...s,
            balance: {
              status: "no-key",
              data: null,
              last_success_at: null,
              error: null,
              account_id: null,
            },
          }));
        }
      } catch (e) {
        if (cancelled) return;
        const msg = e instanceof Error ? e.message : String(e);
      pushToast({ kind: "error", text: t(lang, "toast.initFail").replace("{msg}", msg) });
        setState((s) => ({ ...s, ready: true }));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [loadEverything, pushToast, refreshBalance, refreshBackground]);

  // Auto refresh timer
  useEffect(() => {
    let timer: number | undefined;
    const tick = () => {
      const s = stateRef.current.settings;
      const base = s.refresh_interval_minutes;
      if (!s.auto_refresh || base <= 0) return;
      let minutes = base;
      if (s.adaptive_refresh) {
        minutes = adaptiveIntervalMinutes(stateRef.current.dailyAnalytics, base);
      }
      timer = window.setTimeout(() => {
        void refreshAll();
        tick();
      }, minutes * 60_000);
    };
    tick();
    return () => {
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [refreshAll]);

  // Listen for Rust events
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    void listen("usage-recorded", () => {
      void loadEverything();
    }).then((un) => unlisteners.push(un));
    void listen("balance-updated", (e) => {
      const balance = e.payload as BalanceResult;
      setState((s) => ({ ...s, balance }));
    }).then((un) => unlisteners.push(un));
    void listen("refresh-requested", () => {
      void refreshAll();
    }).then((un) => unlisteners.push(un));
    void listen("open-settings", () => {
      setState((s) => ({ ...s, page: "settings" }));
    }).then((un) => unlisteners.push(un));
    void listen("show-window", () => {
      void getCurrentWindow().show();
    }).then((un) => unlisteners.push(un));
    return () => unlisteners.forEach((un) => un());
  }, [loadEverything, refreshAll]);

  const saveSettings = useCallback(async (settings: AppSettings) => {
    const merged = mergeSettings(settings);
    const mutationId = ++settingsMutationSeq;
    // Optimistic: the last click takes effect in the UI immediately.
    setState((s) => ({ ...s, settings: merged }));
    try {
      await api.saveSettings(merged, mutationId);
      // A stale (older) response must never overwrite a newer mutation.
      if (mutationId !== settingsMutationSeq) return;
      setState((s) => ({ ...s, settings: merged }));
      void api.getProxyStatus().then((proxy) => setState((s) => ({ ...s, proxy })));
    } catch {
      // Keep the optimistic value; the Rust side serializes saves and the last
      // mutation id always wins, so a transient failure here must not revert.
    }
  }, []);

  /** Instant native opacity preview (no persistence). */
  const setWindowOpacity = useCallback((opacity: number) => {
    void api.setWindowOpacity(opacity).catch(() => {
      /* non-fatal: the persisted save applies the final value anyway */
    });
  }, []);

  const reloadSettings = useCallback(async () => {
    try {
      const s = await api.getSettings();
      setState((prev) => ({ ...prev, settings: mergeSettings(s) }));
    } catch {
      /* keep current settings */
    }
  }, []);

  const savePricing = useCallback(async (entries: PricingEntry[]) => {
    await api.savePricing(entries);
    setState((s) => ({ ...s, pricing: entries }));
  }, []);

  const setBackgroundImage = useCallback(
    async (sourcePath: string): Promise<boolean> => {
      try {
        const fileName = await api.setBackgroundImage(sourcePath);
        const merged = mergeSettings({ ...stateRef.current.settings, bg_image: fileName });
        setState((s) => ({ ...s, settings: merged }));
        await api.saveSettings(merged, ++settingsMutationSeq);
        void refreshBackground(fileName);
      pushToast({ kind: "success", text: t(lang, "toast.bgSet") });
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.bgSetFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, refreshBackground],
  );

  const clearBackgroundImage = useCallback(async () => {
    try {
      await api.clearBackgroundImage();
      const merged = mergeSettings({ ...stateRef.current.settings, bg_image: "" });
      setState((s) => ({ ...s, settings: merged }));
      await api.saveSettings(merged, ++settingsMutationSeq);
      setState((s) => ({ ...s, bgUrl: null }));
      pushToast({ kind: "info", text: t(lang, "toast.bgRemoved") });
    } catch (e) {
      pushToast({
        kind: "error",
        text: t(lang, "toast.bgRemoveFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
    }
  }, [pushToast]);

  const saveApiKey = useCallback(
    async (key: string) => {
      try {
        await api.saveApiKey(key);
        setState((s) => ({ ...s, hasKey: true }));
      pushToast({ kind: "success", text: t(lang, "toast.keySaved") });
        void refreshBalance(false);
        return true;
      } catch (e) {
        pushToast({
          kind: "error",
        text: t(lang, "toast.keySaveFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        });
        return false;
      }
    },
    [pushToast, refreshBalance],
  );

  const clearApiKey = useCallback(async () => {
    await api.clearApiKey();
    setState((s) => ({ ...s, hasKey: false, balance: null }));
      pushToast({ kind: "info", text: t(lang, "toast.keyCleared") });
  }, [pushToast]);

  const testConnection = useCallback(
    async (key?: string): Promise<ConnectionTestResult> => {
      return await api.testConnection(key);
    },
    [],
  );

  const setPage = useCallback((page: PageId) => {
    setState((s) => ({ ...s, page }));
  }, []);

  const changeSeries = useCallback(
    async (mode: "hourly" | "daily", count: number) => {
      await loadSeries(mode, count);
    },
    [loadSeries],
  );

  const dismissToast = useCallback((toast: ToastMessage) => {
    setState((s) => ({ ...s, toasts: s.toasts.filter((t) => t !== toast) }));
  }, []);

  return {
    ...state,
    usageStatus,
    enableProxy,
    refreshCaptureStatus,
    scanTranscripts,
    configureTool,
    restoreToolConfig,
    refreshAll,
    refreshBalance,
    saveSettings,
    setWindowOpacity,
    reloadSettings,
    savePricing,
    saveApiKey,
    clearApiKey,
    testConnection,
    setPage,
    changeSeries,
    loadModels,
    loadSessions,
    backfillResolve,
    loadCostHealth,
    loadDailyAnalytics,
    loadDimension,
    loadDiagnostics,
    loadBudget,
    loadAccounts,
    loadProviders,
    loadSubscriptions,
    addAccount,
    removeAccount,
    setActiveAccount,
    addProvider,
    updateProvider,
    removeProvider,
    saveProviderApiKey,
    clearProviderApiKey,
    testCustomProvider,
    refreshCustomProviderModels,
    addSubscription,
    updateSubscription,
    removeSubscription,
    setBackgroundImage,
    clearBackgroundImage,
    pushToast,
    dismissToast,
  };
}

export type AppStateApi = ReturnType<typeof useAppState>;
