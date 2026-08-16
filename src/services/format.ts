/**
 * Number / money formatting helpers used across the UI.
 */

const UNIT_SUFFIXES = [
  { value: 1_000_000_000, suffix: "B" },
  { value: 1_000_000, suffix: "M" },
  { value: 1_000, suffix: "K" },
];

/** 1280 -> "1.28K", 1240000 -> "1.24M" */
export function formatTokens(n: number, fractionDigits = 2): string {
  const num = Math.max(0, Math.round(n));
  for (const { value, suffix } of UNIT_SUFFIXES) {
    if (num >= value) {
      const v = num / value;
      const digits = v >= 100 ? 0 : v >= 10 ? 1 : fractionDigits;
      return `${v.toFixed(digits)}${suffix}`;
    }
  }
  return String(num);
}

/** 1284 -> "1,284" */
export function formatNumber(n: number): string {
  return Math.round(n).toLocaleString("en-US");
}

/** currency symbol map; falls back to the raw code. */
export function currencySymbol(currency: string): string {
  switch ((currency || "CNY").toUpperCase()) {
    case "CNY":
      return "¥";
    case "USD":
      return "$";
    case "EUR":
      return "€";
    case "JPY":
      return "¥";
    case "GBP":
      return "£";
    default:
      return (currency || "CNY").toUpperCase();
  }
}

/** Supported display currencies (order = settings dropdown). */
export const CURRENCIES = [
  "USD",
  "CNY",
  "JPY",
  "KRW",
  "TWD",
  "HKD",
  "EUR",
  "GBP",
] as const;

export type CurrencyCode = (typeof CURRENCIES)[number];

/** Decimal digits per currency (JPY/KRW typically 0). */
export function currencyDigits(currency: string): number {
  switch ((currency || "CNY").toUpperCase()) {
    case "JPY":
    case "KRW":
      return 0;
    default:
      return 2;
  }
}

/** 38.42, "CNY" -> "¥ 38.42" */
export function formatMoney(
  amount: number,
  currency = "CNY",
  digits?: number,
): string {
  const symbol = currencySymbol(currency);
  const formatted = amount.toLocaleString("en-US", {
    minimumFractionDigits: digits ?? currencyDigits(currency),
    maximumFractionDigits: digits ?? currencyDigits(currency),
  });
  return `${symbol} ${formatted}`;
}

/** ISO datetime string -> "HH:MM:SS" */
export function formatTime(iso: string | null | undefined): string {
  if (!iso) return "--:--:--";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleTimeString("zh-CN", { hour12: false });
}

/** ISO datetime string -> "20:42" */
export function formatTimeShort(iso: string | null | undefined): string {
  if (!iso) return "--:--";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false });
}

/** "2026-08-13T14:30:00" -> "08-13 14:30" */
export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "--";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${mm}-${dd} ${formatTimeShort(iso)}`;
}

/** Relative time e.g. "12 seconds ago" / "5 minutes ago" */
import { t, type Lang } from "../i18n";
export function formatAgo(iso: string | null | undefined, lang: Lang = "zh", now = Date.now()): string {
  if (!iso) return t(lang, "time.never");
  const ts = new Date(iso).getTime();
  if (Number.isNaN(ts)) return t(lang, "time.unknown");
  const diff = Math.max(0, Math.floor((now - ts) / 1000));
  if (diff < 60) return t(lang, "time.secondsAgo").replace("{n}", String(diff));
  if (diff < 3600) return t(lang, "time.minutesAgo").replace("{n}", String(Math.floor(diff / 60)));
  if (diff < 86400) return t(lang, "time.hoursAgo").replace("{n}", String(Math.floor(diff / 3600)));
  return t(lang, "time.daysAgo").replace("{n}", String(Math.floor(diff / 86400)));
}

/** Render a number with full grouping, used in tooltips. */
export function formatExact(n: number): string {
  return Math.round(n).toLocaleString("en-US");
}

/** Exchange-rate map: base currency -> target currency -> rate (1 base = N target). */
export type RatesMap = Record<string, Record<string, number>>;

/** Parse the settings `currency_rates` JSON defensively; never throws. */
export function parseRates(json: string | null | undefined): RatesMap {
  if (!json) return {};
  try {
    const v = JSON.parse(json) as unknown;
    if (v && typeof v === "object") return v as RatesMap;
  } catch {
    /* ignore malformed rates */
  }
  return {};
}

/**
 * Effective rates = user-editable manual rates (win per currency) merged over
 * the daily auto-fetched rates (fill gaps). Never fabricates a pair that has
 * neither a manual nor an auto rate.
 */
export function effectiveRates(settings: {
  currency_rates?: string | null;
  currency_rates_auto?: string | null;
}): RatesMap {
  const auto = parseRates(settings.currency_rates_auto);
  const manual = parseRates(settings.currency_rates);
  const out: RatesMap = {};
  for (const [base, targets] of Object.entries(auto)) {
    out[base] = { ...targets };
  }
  for (const [base, targets] of Object.entries(manual)) {
    out[base] = { ...(out[base] ?? {}), ...targets };
  }
  return out;
}

/**
 * Convert `amount` from `from` to `to` using `rates`. Returns null when the
 * currencies are the same (identity, amount returned unchanged) or when no
 * reliable rate exists — callers must NOT fabricate a conversion.
 */
export function convertAmount(
  amount: number,
  from: string,
  to: string,
  rates: RatesMap,
): number | null {
  const f = (from || "CNY").toUpperCase();
  const t = (to || "CNY").toUpperCase();
  if (f === t) return amount;
  const rate = rates[f]?.[t];
  if (typeof rate === "number" && Number.isFinite(rate) && rate > 0) {
    return amount * rate;
  }
  return null;
}
