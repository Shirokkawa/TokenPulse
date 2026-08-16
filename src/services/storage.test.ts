import { describe, expect, it } from "vitest";
import { DEFAULT_OVERVIEW_MODULES, parseOverviewModules } from "./storage";

describe("parseOverviewModules", () => {
  it("returns the default order for empty/malformed input", () => {
    expect(parseOverviewModules("")).toEqual([...DEFAULT_OVERVIEW_MODULES]);
    expect(parseOverviewModules("not json")).toEqual([...DEFAULT_OVERVIEW_MODULES]);
    expect(parseOverviewModules('{"a":1}')).toEqual([...DEFAULT_OVERVIEW_MODULES]);
    expect(parseOverviewModules(null as unknown as string)).toEqual([
      ...DEFAULT_OVERVIEW_MODULES,
    ]);
  });

  it("honours order and drops unknown/duplicate keys", () => {
    expect(parseOverviewModules('["chart","balance","usage","nope","balance"]')).toEqual([
      "chart",
      "balance",
      "usage",
    ]);
  });

  it("allows hiding modules by omission", () => {
    expect(parseOverviewModules('["balance"]')).toEqual(["balance"]);
  });
});
