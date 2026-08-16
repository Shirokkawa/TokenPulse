import { convertAmount, formatMoney, type RatesMap } from "./format";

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
}): string {
  const provider = input.provider_resolved;
  const model = input.model || input.model_canonical;
  const source = (input.cost_source || "").toLowerCase();
  if (source === "unknown") {
    return "Legacy 历史成本未知";
  }
  if (!provider) {
    return "Provider 未能可靠识别，无法匹配价格。可在 Settings → Pricing 手动配置。";
  }
  if (!model) {
    return "模型未识别，无法匹配价格。";
  }
  return "已识别 Provider/模型，但未配置可用价格（示例价格不会当作真实成本）。请在 Settings → Pricing 添加该模型价格。";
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
): CostDisplay {
  const source = (costSource || "").toLowerCase();
  if (source === "unknown") {
    return {
      kind: "legacy",
      text: "Unknown pricing",
      note: "Legacy / Unknown cost",
      confidence: "unknown",
      reason: "Legacy 历史成本未知",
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
      ? `${note} (按参考汇率 ${(currency || "CNY").toUpperCase()} → ${(displayCurrency as string).toUpperCase()})`
      : mismatch
        ? `${note} (${currency}，未配置汇率不换算)`
        : note;
  return {
    kind: "value",
    text,
    note: convertedNote,
    confidence,
    reason:
      converted != null
        ? `已按参考汇率从 ${(currency || "CNY").toUpperCase()} 换算为 ${(displayCurrency as string).toUpperCase()}。`
        : mismatch
          ? `记录货币 ${currency} ≠ 显示货币 ${displayCurrency}，无可靠汇率，显示原始货币。`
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
}, displayCurrency?: string, rates?: RatesMap): CostDisplay {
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
        ? `${note} (按参考汇率 ${stats.currency.toUpperCase()} → ${(displayCurrency as string).toUpperCase()})`
        : mismatch
          ? `${note} (${stats.currency}，未配置汇率不换算)`
          : note,
    confidence,
    reason:
      converted != null
        ? `已按参考汇率从 ${stats.currency.toUpperCase()} 换算为 ${(displayCurrency as string).toUpperCase()}。`
        : mismatch
          ? `记录货币 ${stats.currency} ≠ 显示货币 ${displayCurrency}，无可靠汇率，显示原始货币。`
          : undefined,
    sub,
  };
}
