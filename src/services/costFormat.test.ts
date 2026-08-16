import { describe, expect, it } from "vitest";
import {
  costConfidence,
  costNaReason,
  confidenceLabel,
  costSourceLabel,
  formatAggregateCost,
  formatCost,
} from "./costFormat";

describe("formatCost (single record)", () => {
  it("known model / calculated shows the amount", () => {
    const d = formatCost(0.83, "calculated", "CNY");
    expect(d.kind).toBe("value");
    expect(d.text).toBe("¥ 0.83");
    expect(d.confidence).toBe("estimated");
    expect(d.note).toContain("Calculated");
  });

  it("unknown model (NULL cost) shows N/A, never ¥0.00", () => {
    const d = formatCost(null, "unavailable", "CNY");
    expect(d.kind).toBe("unavailable");
    expect(d.text).toBe("Unknown pricing");
    expect(d.confidence).toBe("unknown");
    expect(d.note).toBe("Unknown pricing");
    expect(d.text).not.toMatch(/0|¥/);
  });

  it("undefined cost does not crash", () => {
    const d = formatCost(undefined, "unavailable");
    expect(d.kind).toBe("unavailable");
    expect(d.text).toBe("Unknown pricing");
  });

  it("legacy unknown never renders as zero", () => {
    // legacy rows carry estimated_cost = 0 but cost_source = 'unknown'
    const d = formatCost(0, "unknown", "CNY");
    expect(d.kind).toBe("legacy");
    expect(d.text).toBe("Unknown pricing");
    expect(d.note).toBe("Legacy / Unknown cost");
  });

  it("official source label", () => {
    expect(costSourceLabel("official")).toBe("Official");
    expect(costSourceLabel("estimated")).toBe("Estimated");
    expect(costSourceLabel("unavailable")).toBe("Unknown pricing");
    expect(costSourceLabel("unknown")).toBe("Legacy / Unknown");
  });

  it("costConfidence maps sources", () => {
    expect(costConfidence("official")).toBe("exact");
    expect(costConfidence("calculated")).toBe("estimated");
    expect(costConfidence("estimated")).toBe("estimated");
    expect(costConfidence("unavailable")).toBe("unknown");
    expect(costConfidence("unknown")).toBe("unknown");
    expect(confidenceLabel("exact")).toBe("Exact");
    expect(confidenceLabel("estimated")).toBe("Estimated");
    expect(confidenceLabel("unknown")).toBe("Unknown");
  });

  it("official cost is Exact", () => {
    const d = formatCost(1.0, "official", "USD");
    expect(d.confidence).toBe("exact");
    expect(d.text).toBe("$ 1.00");
  });

  it("N/A reason explains provider/model/pricing", () => {
    expect(
      costNaReason({ provider_resolved: null, model: "m", model_canonical: null }),
    ).toContain("Provider");
    expect(
      costNaReason({ provider_resolved: "deepseek", model: "", model_canonical: null }),
    ).toContain("模型未识别");
    expect(
      costNaReason({
        provider_resolved: "deepseek",
        model: "deepseek-v4-flash",
        model_canonical: "deepseek-v4-flash",
      }),
    ).toContain("未配置可用价格");
  });

  it("currency mismatch never fabricates a conversion", () => {
    const d = formatCost(8.82, "calculated", "CNY", "USD");
    expect(d.text).toBe("¥ 8.82");
    expect(d.reason).toContain("无可靠汇率");
    expect(d.text).not.toContain("$");
  });
});

describe("formatAggregateCost (period / model totals)", () => {
  it("all requests unpriced => N/A, not ¥0.00", () => {
    const d = formatAggregateCost({
      estimated_cost: 0,
      priced_request_count: 0,
      unpriced_request_count: 10,
      currency: "CNY",
    });
    expect(d.kind).toBe("unavailable");
    expect(d.text).toBe("Unknown pricing");
    expect(d.note).toBe("Unknown pricing");
    expect(d.sub).toBe("10 requests had unavailable pricing");
  });

  it("partial pricing => amount + unpriced count", () => {
    const d = formatAggregateCost({
      estimated_cost: 1.23,
      priced_request_count: 8,
      unpriced_request_count: 2,
      currency: "CNY",
    });
    expect(d.kind).toBe("value");
    expect(d.text).toBe("¥ 1.23");
    expect(d.note).toContain("Calculated");
    expect(d.sub).toBe("2 requests had unavailable pricing");
  });

  it("all priced => amount without unpriced note", () => {
    const d = formatAggregateCost({
      estimated_cost: 0.5,
      priced_request_count: 3,
      unpriced_request_count: 0,
      currency: "CNY",
    });
    expect(d.kind).toBe("value");
    expect(d.text).toBe("¥ 0.50");
    expect(d.sub).toBeUndefined();
    expect(d.confidence).toBe("estimated");
  });

  it("single unpriced request uses singular wording", () => {
    const d = formatAggregateCost({
      estimated_cost: 0,
      priced_request_count: 0,
      unpriced_request_count: 1,
      currency: "CNY",
    });
    expect(d.sub).toBe("1 request had unavailable pricing");
  });
});
