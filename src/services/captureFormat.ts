/**
 * Pure display helpers for the Capture Manager (Phase 4.5).
 * No side effects — easy to unit test.
 */

import type { ToolDetection } from "../types";
import { t, type Lang } from "../i18n";

export function captureMethodLabel(method: string): string {
  switch ((method || "").toLowerCase()) {
    case "local_transcript":
      return "Local Transcript";
    case "local_proxy":
      return "Local Proxy";
    case "manual":
      return "Manual";
    case "unsupported":
      return "Unsupported";
    default:
      return method || "";
  }
}

export type ToolRowStatus =
  | { tone: "ok"; text: string }
  | { tone: "warn"; text: string }
  | { tone: "muted"; text: string };

/**
 * Plain-language one-line status for the Usage Tracking list.
 * Technical terms (protocol / proxy / base URL) never appear here.
 */
export function toolRowStatus(tool: ToolDetection, lang: Lang = "zh"): ToolRowStatus {
  if (!tool.installed) return { tone: "muted", text: t(lang, "capture.notDetected") };
  if (tool.can_capture) {
    return { tone: "ok", text: t(lang, "capture.capturing") };
  }
  if (tool.currently_configured) {
    return { tone: "ok", text: t(lang, "capture.connected") };
  }
  switch (tool.proxy_configuration) {
    case "supported":
      return { tone: "warn", text: t(lang, "capture.ready") };
    case "manual":
      return { tone: "muted", text: t(lang, "capture.manualSetup") };
    case "blocked":
      return { tone: "muted", text: t(lang, "capture.notSupported") };
    case "unverified":
      return { tone: "muted", text: t(lang, "capture.notVerified") };
    default:
      return { tone: "muted", text: t(lang, "capture.detected") };
  }
}

/** One plain-language reason line (max one sentence). null when none. */
export function toolReason(tool: ToolDetection, lang: Lang = "zh"): string | null {
  if (!tool.installed) return null;
  if (tool.can_capture) {
    return t(lang, "capture.reasonCapturing");
  }
  if (tool.currently_configured) {
    return t(lang, "capture.reasonConnected");
  }
  switch (tool.proxy_configuration) {
    case "supported":
      return t(lang, "capture.reasonSupported");
    case "manual":
      return t(lang, "capture.reasonManual");
    case "blocked":
      return blockedReason(tool.protocol, lang);
    case "unverified":
      return t(lang, "capture.reasonUnverified");
    default:
      return null;
  }
}

function blockedReason(protocol: string | null, lang: Lang): string {
  switch (protocol) {
    case "openai-responses":
      return t(lang, "capture.reasonResponses");
    case "anthropic-messages":
      return t(lang, "capture.reasonAnthropic");
    default:
      return t(lang, "capture.reasonUnsupported");
  }
}

/** The address a tool should point at TokenPulse (for manual fallback). */
export function proxyAddress(port: number): string {
  return `http://127.0.0.1:${port}/v1`;
}

/** Tools that TokenPulse can actually capture from right now, by name. */
export function activeCaptureToolNames(tools: ToolDetection[]): string[] {
  return tools
    .filter((t) => t.can_capture && t.capture_method === "local_transcript")
    .map((t) => t.display_name);
}

/** True when any installed tool can capture usage without user action. */
export function hasAutomaticCapture(tools: ToolDetection[]): boolean {
  return activeCaptureToolNames(tools).length > 0;
}

/** One-line overview text for the Settings header row. */
export function captureSummaryText(
  tools: ToolDetection[],
  proxyRunning: boolean,
  lang: Lang = "zh",
): string {
  const local = activeCaptureToolNames(tools);
  if (local.length > 0) {
    return `${local.join(", ")}: ${t(lang, "capture.summaryLocal")}`;
  }
  if (proxyRunning) {
    return t(lang, "capture.summaryProxy");
  }
  return t(lang, "capture.summaryNone");
}
