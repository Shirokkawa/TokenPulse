import { describe, expect, it } from "vitest";
import {
  computeUsageStatus,
  formatLastCaptured,
  usageSourceLabel,
  type UsageStatusInput,
} from "./usageStatus";

const base: UsageStatusInput = {
  proxyRunning: true,
  hasKey: true,
  todayTokens: 0,
  todayRequests: 0,
  hasAnyRecords: false,
  lastCapturedAt: null,
  latestUsageSource: null,
  proxyPort: 8765,
  now: new Date("2026-08-14T12:00:00").getTime(),
};

describe("computeUsageStatus", () => {
  it("proxy running + has usage -> active with Local Proxy source", () => {
    const s = computeUsageStatus({
      ...base,
      todayTokens: 12_540,
      todayRequests: 8,
      hasAnyRecords: true,
      lastCapturedAt: "2026-08-14T11:58:00",
      latestUsageSource: "local_proxy",
    }, "en");
    expect(s.state).toBe("active");
    if (s.state !== "active") return;
    expect(s.sourceLabel).toBe("Local Proxy");
    expect(s.proxyLabel).toBe("Running");
    expect(s.lastCapturedText).toBe("2 min ago");
    expect(s.message).toBeNull();
    expect(s.action).toBeNull();
  });

  it("proxy running + no usage -> waiting with guidance", () => {
    const s = computeUsageStatus(base, "en");
    expect(s.state).toBe("waiting");
    if (s.state !== "waiting") return;
    expect(s.message).toContain("127.0.0.1:8765");
    expect(s.message).toContain("no API requests");
    expect(s.action).toBe("open-settings");
  });

  it("proxy stopped + no usage -> proxy-stopped with enable action", () => {
    const s = computeUsageStatus({ ...base, proxyRunning: false }, "en");
    expect(s.state).toBe("proxy-stopped");
    if (s.state !== "proxy-stopped") return;
    expect(s.message).toContain("proxy is stopped");
    expect(s.action).toBe("enable-proxy");
  });

  it("history exists + today 0 + proxy running -> idle, no error message", () => {
    const s = computeUsageStatus({
      ...base,
      hasAnyRecords: true,
      lastCapturedAt: "2026-08-13T20:30:00",
      latestUsageSource: "local_proxy",
    }, "en");
    expect(s.state).toBe("idle");
    if (s.state !== "idle") return;
    expect(s.message).toBeNull();
    expect(s.lastCapturedText).toBe("Yesterday 20:30");
  });

  it("history exists + today 0 + proxy stopped -> still flags stopped proxy", () => {
    const s = computeUsageStatus({
      ...base,
      proxyRunning: false,
      hasAnyRecords: true,
      lastCapturedAt: "2026-08-13T20:30:00",
    }, "en");
    expect(s.state).toBe("proxy-stopped");
    if (s.state !== "proxy-stopped") return;
    expect(s.action).toBe("enable-proxy");
  });

  it("no api key -> no-key state with open-settings action", () => {
    const s = computeUsageStatus({ ...base, hasKey: false, proxyRunning: false }, "en");
    expect(s.state).toBe("no-key");
    if (s.state !== "no-key") return;
    expect(s.action).toBe("open-settings");
  });

  it("manual records never display as Local Proxy", () => {
    const s = computeUsageStatus({
      ...base,
      todayTokens: 100,
      todayRequests: 1,
      hasAnyRecords: true,
      lastCapturedAt: "2026-08-14T11:00:00",
      latestUsageSource: "manual",
    }, "en");
    expect(s.state).toBe("active");
    if (s.state !== "active") return;
    expect(s.sourceLabel).toBe("Manual");
    expect(s.sourceLabel).not.toBe("Local Proxy");
  });

  it("unknown/missing inputs do not crash", () => {
    const s = computeUsageStatus({ ...base, latestUsageSource: null, lastCapturedAt: null }, "en");
    expect(["waiting", "proxy-stopped", "idle"]).toContain(s.state);
  });

  it("local transcript capture + no records -> waiting, no proxy nag", () => {
    const s = computeUsageStatus({
      ...base,
      proxyRunning: false,
      automaticCapture: true,
      captureToolLabels: ["Claude Code", "Codex"],
    }, "en");
    expect(s.state).toBe("waiting");
    if (s.state !== "waiting") return;
    expect(s.message).toContain("Claude Code, Codex");
    expect(s.message).toContain("Capturing locally");
    // No proxy nagging when a transcript source is already capturing.
    expect(s.action).toBeNull();
  });

  it("local transcript capture + history + today 0 -> idle with note", () => {
    const s = computeUsageStatus({
      ...base,
      proxyRunning: false,
      hasAnyRecords: true,
      lastCapturedAt: "2026-08-13T20:30:00",
      automaticCapture: true,
      captureToolLabels: ["Codex"],
    }, "en");
    expect(s.state).toBe("idle");
    if (s.state !== "idle") return;
    expect(s.message).toContain("Codex");
    expect(s.action).toBeNull();
  });
});

describe("formatLastCaptured", () => {
  const now = new Date("2026-08-14T12:00:00").getTime();
  it("null -> No requests captured yet", () => {
    expect(formatLastCaptured(null, now, "en")).toBe("No requests captured yet");
  });
  it("under a minute -> just now", () => {
    expect(formatLastCaptured(new Date(now - 30_000).toISOString(), now, "en")).toBe("just now");
  });
  it("minutes", () => {
    expect(formatLastCaptured(new Date(now - 2 * 60_000).toISOString(), now, "en")).toBe("2 min ago");
  });
  it("hours", () => {
    expect(formatLastCaptured(new Date(now - 3 * 3600_000).toISOString(), now, "en")).toBe("3 hr ago");
  });
  it("yesterday", () => {
    expect(formatLastCaptured("2026-08-13T20:30:00", now, "en")).toBe("Yesterday 20:30");
  });
  it("older date", () => {
    expect(formatLastCaptured("2026-08-01T09:05:00", now, "en")).toBe("08-01 09:05");
  });
});

describe("usageSourceLabel", () => {
  it("maps known sources", () => {
    expect(usageSourceLabel("local_proxy")).toBe("本地代理");
    expect(usageSourceLabel("manual")).toBe("手动");
    expect(usageSourceLabel("local_transcript")).toBe("本地转录");
    expect(usageSourceLabel("provider_official_api")).toBe("Provider 官方 API");
    expect(usageSourceLabel("imported")).toBe("导入");
  });
});
