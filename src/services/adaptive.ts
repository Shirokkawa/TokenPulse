import type { DailyAnalytics } from "../types";

/**
 * Adaptive refresh interval (minutes) based on recent usage velocity.
 * Faster consumption -> shorter interval so the dashboard stays fresh;
 * idle -> keep the user's configured base interval.
 */
export function adaptiveIntervalMinutes(
  daily: DailyAnalytics[],
  baseMinutes: number,
): number {
  const recent = daily.slice(-2); // today + yesterday
  const tokens = recent.reduce((n, d) => n + d.total_tokens, 0);
  if (tokens > 100_000) return 1;
  if (tokens > 20_000) return 2;
  if (tokens > 3_000) return 5;
  return Math.max(1, baseMinutes);
}
