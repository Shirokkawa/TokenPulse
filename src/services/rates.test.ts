import { describe, expect, it } from "vitest";
import { convertAmount, effectiveRates, parseRates } from "./format";

const RATES = {
  CNY: { USD: 0.14, JPY: 21 },
};

describe("convertAmount", () => {
  it("returns the amount unchanged for the same currency", () => {
    expect(convertAmount(100, "CNY", "CNY", RATES)).toBe(100);
  });

  it("converts using a configured rate", () => {
    expect(convertAmount(100, "CNY", "USD", RATES)).toBeCloseTo(14, 6);
  });

  it("returns null when no rate exists (never fabricate)", () => {
    expect(convertAmount(100, "CNY", "EUR", RATES)).toBeNull();
    expect(convertAmount(100, "EUR", "USD", RATES)).toBeNull();
  });

  it("is case-insensitive", () => {
    expect(convertAmount(10, "cny", "usd", RATES)).toBeCloseTo(1.4, 6);
  });

  it("rejects zero/negative/invalid rates", () => {
    expect(convertAmount(10, "CNY", "JPY", { CNY: { JPY: 0 } })).toBeNull();
    expect(convertAmount(10, "CNY", "JPY", { CNY: { JPY: -5 } })).toBeNull();
  });
});

describe("parseRates", () => {
  it("parses valid JSON and tolerates malformed input", () => {
    expect(parseRates(JSON.stringify(RATES))).toEqual(RATES);
    expect(parseRates("not json")).toEqual({});
    expect(parseRates("")).toEqual({});
    expect(parseRates(null)).toEqual({});
  });
});

describe("effectiveRates", () => {
  it("manual rates win over auto rates per currency", () => {
    const rates = effectiveRates({
      currency_rates_auto: JSON.stringify({ CNY: { USD: 0.15, JPY: 21 } }),
      currency_rates: JSON.stringify({ CNY: { USD: 0.2 } }),
    });
    expect(rates.CNY.USD).toBe(0.2);
    expect(rates.CNY.JPY).toBe(21); // auto fills the gap
  });

  it("uses only auto rates when no manual rates are set", () => {
    const rates = effectiveRates({
      currency_rates_auto: JSON.stringify({ CNY: { USD: 0.15 } }),
      currency_rates: "",
    });
    expect(rates.CNY.USD).toBe(0.15);
  });

  it("returns empty when nothing is configured", () => {
    expect(effectiveRates({})).toEqual({});
  });
});
