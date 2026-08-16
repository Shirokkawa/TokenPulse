import type { SeriesPoint, UsagePeriod, UsageStats } from "../types";

export const PERIOD_LABELS: Record<UsagePeriod, string> = {
  today: "Today",
  this_week: "This Week",
  this_month: "This Month",
  all_time: "All Time",
};

export const EMPTY_STATS: UsageStats = {
  period: "today",
  total_tokens: 0,
  prompt_tokens: 0,
  completion_tokens: 0,
  prompt_cache_hit_tokens: 0,
  prompt_cache_miss_tokens: 0,
  reasoning_tokens: 0,
  requests: 0,
  estimated_cost: 0,
  currency: "CNY",
  priced_request_count: 0,
  unpriced_request_count: 0,
};

export const EMPTY_SERIES: SeriesPoint[] = [];

/** Down-sample hourly points to at most `maxPoints` buckets by merging. */
export function downsample(points: SeriesPoint[], maxPoints: number): SeriesPoint[] {
  if (points.length <= maxPoints) return points;
  const bucketSize = Math.ceil(points.length / maxPoints);
  const out: SeriesPoint[] = [];
  for (let i = 0; i < points.length; i += bucketSize) {
    const slice = points.slice(i, i + bucketSize);
    out.push({
      label: slice[0].label,
      total_tokens: slice.reduce((s, p) => s + p.total_tokens, 0),
      prompt_tokens: slice.reduce((s, p) => s + p.prompt_tokens, 0),
      completion_tokens: slice.reduce((s, p) => s + p.completion_tokens, 0),
      requests: slice.reduce((s, p) => s + p.requests, 0),
    });
  }
  return out;
}
