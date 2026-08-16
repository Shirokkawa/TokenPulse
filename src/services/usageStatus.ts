/**
 * Pure helpers that decide how the Usage data-source / proxy / empty-state
 * area should look. No side effects — easy to unit test.
 */

export interface UsageStatusInput {
  proxyRunning: boolean;
  hasKey: boolean;
  todayTokens: number;
  todayRequests: number;
  hasAnyRecords: boolean;
  lastCapturedAt: string | null;
  latestUsageSource: string | null;
  proxyPort: number;
  /** True when the Capture Manager can read usage without any user action
   *  (local transcripts and/or the running local proxy). */
  automaticCapture?: boolean;
  /** Display names of tools currently capturing from local transcripts. */
  captureToolLabels?: string[];
  now?: number;
}

export type UsageStatusResult =
  | {
      state: "no-key";
      proxyLabel: string;
      lastCapturedText: string;
      message: string;
      action: "open-settings";
    }
  | {
      state: "active";
      sourceLabel: string;
      proxyLabel: string;
      lastCapturedText: string;
      message: null;
      action: null;
    }
  | {
      state: "waiting";
      proxyLabel: string;
      lastCapturedText: string;
      message: string;
      action: "open-settings" | null;
    }
  | {
      state: "proxy-stopped";
      lastCapturedText: string;
      message: string;
      action: "enable-proxy";
    }
  | {
      state: "idle";
      sourceLabel: string | null;
      proxyLabel: string;
      lastCapturedText: string;
      message: string | null;
      action: null;
    };

import { t, type Lang } from "../i18n";

/** Translate a key and substitute {name} placeholders. */
function fmt(lang: Lang, key: string, vars?: Record<string, string | number>): string {
  let s = t(lang, key);
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      s = s.replaceAll(`{${k}}`, String(v));
    }
  }
  return s;
}

export function usageSourceLabel(source: string | null): string {
  return usageSourceLabelLang(source, "zh");
}

export function usageSourceLabelLang(source: string | null, lang: Lang): string {
  switch ((source || "").toLowerCase()) {
    case "local_proxy":
      return t(lang, "src.localProxy");
    case "manual":
      return t(lang, "src.manual");
    case "local_transcript":
      return t(lang, "src.localTranscript");
    case "provider_official_api":
      return t(lang, "src.providerOfficial");
    case "imported":
      return t(lang, "src.imported");
    default:
      return source || "";
  }
}

/** Compact "last captured" text. Never fabricates a time when there is none. */
export function formatLastCaptured(iso: string | null, now = Date.now(), lang: Lang = "zh"): string {
  if (!iso) return t(lang, "status.noCaptured");
  const ms = new Date(iso).getTime();
  if (Number.isNaN(ms)) return t(lang, "status.noCaptured");
  const diffMin = Math.max(0, Math.floor((now - ms) / 60_000));
  if (diffMin < 1) return fmt(lang, "status.justNow");
  if (diffMin < 60) return fmt(lang, "status.minAgo", { n: diffMin });

  const d = new Date(ms);
  const nowD = new Date(now);
  const hhmm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  const sameCalendarDay = (a: Date, b: Date) =>
    a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  if (sameCalendarDay(d, nowD)) return fmt(lang, "status.hrAgo", { n: Math.floor(diffMin / 60) });
  const yesterday = new Date(nowD.getFullYear(), nowD.getMonth(), nowD.getDate() - 1);
  if (sameCalendarDay(d, yesterday)) return fmt(lang, "status.yesterday", { time: hhmm });
  const mmdd = `${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  return `${mmdd} ${hhmm}`;
}

/**
 * Decide the usage status area content.
 * Does NOT change any aggregation semantics — it only reads counts/timestamps.
 */
export function computeUsageStatus(input: UsageStatusInput, lang: Lang = "zh"): UsageStatusResult {
  const proxyLabel = input.proxyRunning ? "Running" : "Stopped";
  const lastCapturedText = formatLastCaptured(input.lastCapturedAt, input.now, lang);
  const hasToday = input.todayTokens > 0 || input.todayRequests > 0;
  const automaticCapture = input.automaticCapture ?? false;
  const captureToolLabels = input.captureToolLabels ?? [];

  if (!input.hasKey) {
    return {
      state: "no-key",
      proxyLabel,
      lastCapturedText,
      message: fmt(lang, "status.noKey"),
      action: "open-settings",
    };
  }

  if (hasToday) {
    return {
      state: "active",
      sourceLabel: usageSourceLabelLang(input.latestUsageSource || "local_proxy", lang),
      proxyLabel,
      lastCapturedText,
      message: null,
      action: null,
    };
  }

  if (!input.hasAnyRecords) {
    // A local-transcript tool is capturing: never nag about the proxy.
    if (automaticCapture && captureToolLabels.length > 0) {
      return {
        state: "waiting",
        proxyLabel,
        lastCapturedText,
        message: `${captureToolLabels.join(", ")}: ${fmt(lang, "status.capturingNoUsage")}`,
        action: null,
      };
    }
    if (!input.proxyRunning) {
      return {
        state: "proxy-stopped",
        lastCapturedText,
        message: fmt(lang, "status.proxyStoppedNoRecords", { port: input.proxyPort }),
        action: "enable-proxy",
      };
    }
    return {
      state: "waiting",
      proxyLabel,
      lastCapturedText,
      message: fmt(lang, "status.proxyRunningNoUsage", { port: input.proxyPort }),
      action: "open-settings",
    };
  }

  // Historical records exist but today is 0 — usually just "not used today".
  if (automaticCapture) {
    return {
      state: "idle",
      sourceLabel: input.latestUsageSource
        ? usageSourceLabelLang(input.latestUsageSource, lang)
        : null,
      proxyLabel,
      lastCapturedText,
      message:
        captureToolLabels.length > 0
          ? fmt(lang, "status.autoTracking", { tools: captureToolLabels.join(", ") })
          : null,
      action: null,
    };
  }
  if (!input.proxyRunning) {
    return {
      state: "proxy-stopped",
      lastCapturedText,
      message: fmt(lang, "status.proxyStoppedLast", { last: lastCapturedText }),
      action: "enable-proxy",
    };
  }
  return {
    state: "idle",
    sourceLabel: input.latestUsageSource
      ? usageSourceLabelLang(input.latestUsageSource, lang)
      : null,
    proxyLabel,
    lastCapturedText,
    message: null,
    action: null,
  };
}
