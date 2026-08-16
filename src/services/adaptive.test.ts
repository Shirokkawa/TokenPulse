import { describe, expect, it } from "vitest";
import { adaptiveIntervalMinutes } from "./adaptive";
import type { DailyAnalytics } from "../types";

function day(total_tokens: number): DailyAnalytics {
  return {
    day: "2026-08-15",
    total_tokens,
    estimated_cost: 0,
    requests: 1,
    cache_hit_tokens: 0,
    cache_miss_tokens: 0,
    reasoning_tokens: 0,
    cache_hit_rate: null,
  };
}

describe("adaptiveIntervalMinutes", () => {
  it("refreshes faster while usage is heavy", () => {
    expect(adaptiveIntervalMinutes([day(60_000), day(90_000)], 5)).toBe(1);
    expect(adaptiveIntervalMinutes([day(15_000), day(15_000)], 5)).toBe(2);
    expect(adaptiveIntervalMinutes([day(4_000)], 5)).toBe(5);
  });

  it("falls back to the base interval when idle or empty", () => {
    expect(adaptiveIntervalMinutes([day(0), day(0)], 5)).toBe(5);
    expect(adaptiveIntervalMinutes([day(0), day(0)], 10)).toBe(10);
    expect(adaptiveIntervalMinutes([], 15)).toBe(15);
  });

  it("never returns less than 1 minute", () => {
    expect(adaptiveIntervalMinutes([day(0)], 0)).toBe(1);
  });
});
