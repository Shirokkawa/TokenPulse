import { describe, expect, it } from "vitest";
import {
  activeCaptureToolNames,
  captureMethodLabel,
  captureSummaryText,
  hasAutomaticCapture,
  proxyAddress,
  toolReason,
  toolRowStatus,
} from "./captureFormat";
import type { ToolDetection } from "../types";

function tool(overrides: Partial<ToolDetection>): ToolDetection {
  return {
    tool_id: "codex",
    display_name: "Codex",
    installed: false,
    detection_method: "~/.codex",
    data_path: null,
    config_path: null,
    capture_method: "local_transcript",
    local_capture: "unavailable",
    proxy_configuration: "unavailable",
    preferred_method: "unavailable",
    protocol: null,
    configuration_supported: false,
    currently_configured: false,
    can_capture: false,
    status: "not_detected",
    detail: "",
    last_activity_at: null,
    ...overrides,
  };
}

describe("captureFormat", () => {
  it("maps capture methods to labels", () => {
    expect(captureMethodLabel("local_transcript")).toBe("Local Transcript");
    expect(captureMethodLabel("local_proxy")).toBe("Local Proxy");
    expect(captureMethodLabel("manual")).toBe("Manual");
    expect(captureMethodLabel("unsupported")).toBe("Unsupported");
    expect(captureMethodLabel("")).toBe("");
  });

  it("activeCaptureToolNames only includes capturing transcript tools", () => {
    const tools = [
      tool({ tool_id: "claude_code", display_name: "Claude Code", installed: true, can_capture: true, capture_method: "local_transcript", status: "capturing" }),
      tool({ tool_id: "codex", display_name: "Codex", installed: true, can_capture: false }),
      tool({ tool_id: "cursor", display_name: "Cursor", installed: true, can_capture: false, capture_method: "unsupported" }),
    ];
    expect(activeCaptureToolNames(tools)).toEqual(["Claude Code"]);
    expect(hasAutomaticCapture(tools)).toBe(true);
  });

  it("hasAutomaticCapture is false when nothing captures", () => {
    const tools = [tool({ installed: true }), tool({ installed: false })];
    expect(hasAutomaticCapture(tools)).toBe(false);
  });

  it("toolRowStatus covers states", () => {
    expect(toolRowStatus(tool({ installed: false }), "en").text).toBe("Not detected");
    expect(
      toolRowStatus(tool({ installed: true, can_capture: true, status: "capturing" }), "en").text,
    ).toBe("Capturing locally");
    expect(
      toolRowStatus(tool({ installed: true, currently_configured: true }), "en").text,
    ).toBe("Connected to TokenPulse");
    expect(
      toolRowStatus(tool({ installed: true, proxy_configuration: "supported" }), "en").text,
    ).toBe("Ready to connect");
    expect(
      toolRowStatus(tool({ installed: true, proxy_configuration: "manual" }), "en").text,
    ).toBe("Manual setup required");
    expect(
      toolRowStatus(tool({ installed: true, proxy_configuration: "blocked" }), "en").text,
    ).toBe("Not supported");
    expect(
      toolRowStatus(tool({ installed: true, proxy_configuration: "unverified" }), "en").text,
    ).toBe("Not verified");
  });

  it("toolReason explains blocked protocols without jargon", () => {
    const blocked = tool({
      installed: true,
      proxy_configuration: "blocked",
      protocol: "openai-responses",
    });
    const r = toolReason(blocked);
    expect(r).toContain("Responses");
    expect(r).toContain("不会修改");
    const anth = toolReason(
      tool({ installed: true, proxy_configuration: "blocked", protocol: "anthropic-messages" }),
    );
    expect(anth).toContain("Anthropic Messages");
    expect(
      toolReason(tool({ installed: true, proxy_configuration: "blocked", protocol: null })),
    ).toContain("不受 TokenPulse");
  });

  it("toolReason stays null when not installed", () => {
    expect(toolReason(tool({ installed: false }))).toBeNull();
  });

  it("proxyAddress uses the configured port", () => {
    expect(proxyAddress(8765)).toBe("http://127.0.0.1:8765/v1");
  });

  it("captureSummaryText prefers local transcripts, then proxy, then none", () => {
    const local = [tool({ display_name: "Claude Code", installed: true, can_capture: true, capture_method: "local_transcript", status: "capturing" })];
    expect(captureSummaryText(local, true, "en")).toContain("Claude Code: Capturing locally");
    expect(captureSummaryText([tool({ installed: true })], true, "en")).toBe("Local Proxy: running");
    expect(captureSummaryText([tool({ installed: true })], false, "en")).toBe(
      "No automatic capture available yet",
    );
  });
});
