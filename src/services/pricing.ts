import type { PricingEntry, UsageRecordInput } from "../types";

const PER_MILLION = 1_000_000;

/**
 * Estimate the cost of a usage record using the pricing table.
 * Returns null when the model has no configured price (UI shows "N/A").
 */
export function estimateCost(
  pricing: PricingEntry[],
  record: Pick<
    UsageRecordInput,
    "model" | "prompt_cache_hit_tokens" | "prompt_cache_miss_tokens" | "completion_tokens"
  >,
): { cost: number; currency: string } | null {
  const entry = pricing.find((p) => p.model === record.model);
  if (!entry) return null;

  const hit = record.prompt_cache_hit_tokens ?? 0;
  const miss = record.prompt_cache_miss_tokens ?? 0;
  const out = record.completion_tokens ?? 0;

  const cost =
    (hit * entry.input_cache_hit + miss * entry.input_cache_miss + out * entry.output) /
    PER_MILLION;

  return { cost, currency: entry.currency };
}

/** Formats a price per 1M tokens. */
export function formatPricePerMillion(value: number, currency: string): string {
  const symbol = currency === "CNY" ? "¥" : currency === "USD" ? "$" : currency + " ";
  return `${symbol}${value.toFixed(value >= 1 ? 2 : 3)} / 1M`;
}
