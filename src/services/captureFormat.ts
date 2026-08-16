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
export function toolReason(t: ToolDetection): string | null {
  if (!t.installed) return null;
  if (t.can_capture) {
    return "TokenPulse 正在读取本地使用记录，不需要修改这个工具。";
  }
  if (t.currently_configured) {
    return "该工具已接入 TokenPulse（原配置已备份，可随时恢复）。";
  }
  switch (t.proxy_configuration) {
    case "supported":
      return "可以自动连接。点击 Configure 后，TokenPulse 会先备份原配置，且不会修改你的 API Key 或登录信息。";
    case "manual":
      return "自动捕获不可用。你可以手动把该工具的 API 地址指向 TokenPulse。";
    case "blocked":
      return blockedReason(t.protocol);
    case "unverified":
      return "本地数据格式或 API 协议尚未验证，TokenPulse 不会猜测或伪造支持。";
    default:
      return null;
  }
}

function blockedReason(protocol: string | null): string {
  switch (protocol) {
    case "openai-responses":
      return "该工具当前使用 Responses 协议，而 TokenPulse 本地中转只支持 Chat 协议，因此不会修改它的配置。";
    case "anthropic-messages":
      return "该工具使用 Anthropic Messages 协议，TokenPulse 本地中转暂不支持。";
    default:
      return "该工具使用的 API 协议目前不受 TokenPulse 本地中转支持。";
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
