import { convertAmount, formatMoney, type RatesMap } from "./format";
import { t, type Lang } from "../i18n";

export type CostConfidence = "exact" | "estimated" | "unknown";

export type CostDisplay = {
  /** "value" = show the amount; "unavailable" / "legacy" = show N/A. */
  kind: "value" | "unavailable" | "legacy";
  text: string;
  note: string;
  /** exact | estimated | unknown (never rely on color alone). */
  confidence: CostConfidence;
  /** Human "why is this N/A / why this confidence" (tooltip/detail). */
  reason?: string;
  /** Optional aggregate detail, e.g. "2 requests had unavailable pricing". */
  sub?: string;
};

/** Human label for the four business cost sources (+ the legacy marker). */
export function costSourceLabel(source: string): string {
  switch ((source || "").toLowerCase()) {
    case "official":
      return "Official";
    case "calculated":
      return "Calculated";
    case "estimated":
      return "Estimated";
    case "unavailable":
      return "Unknown pricing";
    case "unknown":
      return "Legacy / Unknown";
    default:
      return source || "";
  }
}

/** Cost Confidence: official -> Exact; calculated/estimated -> Estimated;
 *  unavailable/unknown -> Unknown. */
export function costConfidence(source: string): CostConfidence {
  switch ((source || "").toLowerCase()) {
    case "official":
      return "exact";
    case "calculated":
    case "estimated":
      return "estimated";
    default:
      return "unknown";
  }
}

export function confidenceLabel(c: CostConfidence): string {
  switch (c) {
    case "exact":
      return "Exact";
    case "estimated":
      return "Estimated";
    default:
      return "Unknown";
  }
}

/**
 * Why a cost is N/A, derived from record-level resolution state.
 * Always explains how to fix it — never a bare "N/A".
 */
export function costNaReason(input: {
  provider_resolved: string | null | undefined;
  model: string | null | undefined;
  model_canonical: string | null | undefined;
  cost_source?: string | null;
}, lang: Lang = "zh"): string {
  const provider = input.provider_resolved;
  const model = input.model || input.model_canonical;
  const source = (input.cost_source || "").toLowerCase();
  if (source === "unknown") {
    return t(lang, "cost.legacyUnknown");
  }
  if (!provider) {
    return t(lang, "cost.providerUnknown");
  }
  if (!model) {
    return t(lang, "cost.modelUnknown");
  }
  return t(lang, "cost.pricingMissing");
}

/**
 * Single-record cost display. Never renders ¥0.00 (or any zero) for an
 * unknown price — unknown => N/A.
 */
export function formatCost(
  value: number | null | undefined,
  costSource: string,
  currency = "CNY",
  displayCurrency?: string,
  rates?: RatesMap,
  lang: Lang = "zh",
): CostDisplay {
  const source = (costSource || "").toLowerCase();
  if (source === "unknown") {
    return {
      kind: "legacy",
      text: "Unknown pricing",
      note: "Legacy / Unknown cost",
      confidence: "unknown",
      reason: t(lang, "cost.legacyUnknown"),
    };
  }
  if (value == null || source === "unavailable") {
    return {
      kind: "unavailable",
      text: "Unknown pricing",
      note: "Unknown pricing",
      confidence: "unknown",
    };
  }
  const confidence = costConfidence(source);
  const note = `${costSourceLabel(source)} · ${confidenceLabel(confidence)}`;
  // Convert only when a user-configured rate exists; never fabricate.
  const mismatch =
    displayCurrency &&
    displayCurrency.toUpperCase() !== (currency || "CNY").toUpperCase();
  const converted =
    mismatch && rates
      ? convertAmount(value, currency, displayCurrency as string, rates)
      : null;
  const text =
    converted != null
      ? formatMoney(converted, displayCurrency as string)
      : formatMoney(value, currency);
  const convertedNote =
    converted != null
      ? `${note}${t(lang, "cost.convertedNote").replace("{from}", (currency || "CNY").toUpperCase()).replace("{to}", (displayCurrency as string).toUpperCase())}`
      : mismatch
        ? `${note}${t(lang, "cost.noRateNote").replace("{cur}", currency)}`
        : note;
  return {
    kind: "value",
    text,
    note: convertedNote,
    confidence,
    reason:
      converted != null
        ? t(lang, "cost.convertedReason").replace("{from}", (currency || "CNY").toUpperCase()).replace("{to}", (displayCurrency as string).toUpperCase())
        : mismatch
          ? t(lang, "cost.noRateReason").replace("{from}", currency).replace("{to}", displayCurrency)
          : undefined,
  };
}

/**
 * Aggregate cost display (today / month / model totals).
 * - priced > 0        => show the summed amount (+ how many had no price)
 * - priced == 0       => N/A (never ¥0.00)
 */
export function formatAggregateCost(stats: {
  estimated_cost: number;
  priced_request_count: number;
  unpriced_request_count: number;
  currency: string;
}, displayCurrency?: string, rates?: RatesMap, lang: Lang = "zh"): CostDisplay {
  const unpriced = Math.max(0, stats.unpriced_request_count || 0);
  const priced = Math.max(0, stats.priced_request_count || 0);
  const sub =
    unpriced > 0
      ? `${unpriced} request${unpriced === 1 ? "" : "s"} had unavailable pricing`
      : undefined;
  if (priced <= 0) {
    return {
      kind: "unavailable",
      text: "Unknown pricing",
      note: "Unknown pricing",
      confidence: "unknown",
      sub,
    };
  }
  const confidence: CostConfidence = unpriced > 0 ? "estimated" : "estimated";
  const mismatch =
    displayCurrency &&
    displayCurrency.toUpperCase() !== (stats.currency || "CNY").toUpperCase();
  const note = `Calculated · ${confidenceLabel(confidence)}`;
  const converted =
    mismatch && rates
      ? convertAmount(stats.estimated_cost, stats.currency, displayCurrency as string, rates)
      : null;
  return {
    kind: "value",
    text:
      converted != null
        ? formatMoney(converted, displayCurrency as string)
        : formatMoney(stats.estimated_cost, stats.currency),
    note:
      converted != null
        ? `${note}${t(lang, "cost.convertedNote").replace("{from}", stats.currency.toUpperCase()).replace("{to}", (displayCurrency as string).toUpperCase())}`
        : mismatch
          ? `${note}${t(lang, "cost.noRateNote").replace("{cur}", stats.currency)}`
          : note,
    confidence,
    reason:
      converted != null
        ? t(lang, "cost.convertedReason").replace("{from}", stats.currency.toUpperCase()).replace("{to}", (displayCurrency as string).toUpperCase())
        : mismatch
          ? t(lang, "cost.noRateReason").replace("{from}", stats.currency).replace("{to}", displayCurrency)
          : undefined,
    sub,
  };
}
