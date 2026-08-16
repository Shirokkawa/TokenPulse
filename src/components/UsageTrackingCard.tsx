import { useState } from "react";
import { RefreshCw, RotateCcw, Wand2 } from "lucide-react";
import { ask } from "@tauri-apps/plugin-dialog";
import type { AppStateApi } from "../hooks/useAppState";
import type { ToolDetection } from "../types";
import {
  captureSummaryText,
  proxyAddress,
  toolReason,
  toolRowStatus,
} from "../services/captureFormat";
import { usageSourceLabel } from "../services/usageStatus";
import { Button, Card } from "./ui";
import { normalizeLang, t, type Lang } from "../i18n";

/**
 * Settings → Usage Tracking.
 *
 * Shows how TokenPulse captures usage (local transcript / local proxy),
 * which AI tools were detected, and — only for tools whose protocol the
 * proxy actually supports — a confirmed "Configure automatically" action
 * that backs up the original file first.
 */
export function UsageTrackingCard({ app }: { app: AppStateApi }) {
  const lang: Lang = normalizeLang(app.settings.language);
  const [busy, setBusy] = useState<string | null>(null);
  const tools = app.capture?.tools ?? [];
  const proxyPort = app.settings.proxy_port;
  const proxyRunning = app.proxy?.running ?? false;
  const us = app.usageStatus;
  const sourceLabel =
    "sourceLabel" in us && us.sourceLabel
      ? us.sourceLabel
      : app.lastRecord
        ? usageSourceLabel(app.lastRecord.usage_source)
        : "—";

  const run = async (toolId: string, fn: () => Promise<unknown>) => {
    setBusy(toolId);
    try {
      await fn();
    } finally {
      setBusy(null);
    }
  };

  const copyAddress = async () => {
    const url = proxyAddress(proxyPort);
    try {
      await navigator.clipboard.writeText(url);
      app.pushToast({ kind: "success", text: `${t(lang, "common.copied")} ${url}` });
    } catch {
      // Fallback for webviews without async clipboard access.
      try {
        const ta = document.createElement("textarea");
        ta.value = url;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
        app.pushToast({ kind: "success", text: `${t(lang, "common.copied")} ${url}` });
      } catch {
        app.pushToast({
          kind: "error",
          text: t(lang, "ut.copyFail").replace("{url}", url),
        });
      }
    }
  };

  const confirmConfigure = async (tool: ToolDetection) => {
    const ok = await ask(
      [
        t(lang, "ut.confirmIntro").replace("{tool}", tool.display_name),
        "",
        t(lang, "ut.confirmBackup"),
        t(lang, "ut.confirmSafe"),
      ].join("\n"),
      {
        title: t(lang, "ut.confirmTitle").replace("{tool}", tool.display_name),
        kind: "info",
        okLabel: t(lang, "ut.configure"),
        cancelLabel: t(lang, "common.cancel"),
      },
    );
    if (ok) await run(tool.tool_id, () => app.configureTool(tool.tool_id));
  };

  const confirmRestore = async (tool: ToolDetection) => {
    const ok = await ask(
      t(lang, "ut.restoreIntro").replace("{tool}", tool.display_name),
      {
        title: t(lang, "ut.restoreTitle").replace("{tool}", tool.display_name),
        kind: "warning",
        okLabel: t(lang, "ut.restore"),
        cancelLabel: t(lang, "common.cancel"),
      },
    );
    if (ok) await run(tool.tool_id, () => app.restoreToolConfig(tool.tool_id));
  };

  const automatic = app.capture?.automatic ?? false;

  return (
    <Card
      title={t(lang, "set.usageTracking")}
      right={
        <button
          type="button"
          className="icon-btn"
          title={t(lang, "ut.scanNow")}
          onClick={() => void run("__scan__", () => app.scanTranscripts())}
          disabled={busy !== null}
        >
          <RefreshCw size={14} className={busy === "__scan__" ? "spin" : ""} />
        </button>
      }
    >
      <div className="capture-header">
        <span className={`capture-pill ${automatic ? "on" : "off"}`}>
          <span className="dot" /> {automatic ? t(lang, "ut.automatic") : t(lang, "ut.manual")}
        </span>
        <span className="capture-summary">
          {captureSummaryText(tools, app.proxy?.running ?? false, lang)}
        </span>
      </div>
      <p className="field-note">{t(lang, "ut.intro")}</p>

      <div className="capture-status-strip">
        <span className="usage-status-item">
          {t(lang, "ut.usageSource")}: {sourceLabel}
        </span>
        <span className="usage-status-item">
          <span className={`dot ${proxyRunning ? "st-ok" : "st-warn"}`} />
          {t(lang, "ut.proxy")}:{" "}
          {proxyRunning ? t(lang, "ut.statusRunning") : t(lang, "ut.statusStopped")}
        </span>
        <span className="usage-status-item">
          {t(lang, "ut.lastCaptured")}: {us.lastCapturedText}
        </span>
      </div>
      {us.message && (
        <div className="usage-status-msg">
          <span>{us.message}</span>
          {us.action === "enable-proxy" && (
            <Button
              variant="primary"
              className="usage-status-action"
              onClick={() => void app.enableProxy()}
            >
              {t(lang, "ut.enableProxy")}
            </Button>
          )}
        </div>
      )}

      <div className="capture-tools">
        {tools.map((tool) => {
          const status = toolRowStatus(tool, lang);
          const reason = toolReason(tool, lang);
          const isBusy = busy === tool.tool_id;
          const showCopy = tool.installed && tool.preferred_method === "manual";
          const showConfigure =
            tool.installed &&
            tool.proxy_configuration === "supported" &&
            !tool.currently_configured;
          return (
            <div key={tool.tool_id} className="capture-tool">
              <div className="capture-tool-main">
                <span className="capture-tool-name">{tool.display_name}</span>
                <span className={`dot st-${status.tone === "ok" ? "ok" : status.tone === "warn" ? "warn" : "muted"}`} />
                <span className="capture-tool-status">{status.text}</span>
              </div>
              <div className="capture-tool-actions">
                {showConfigure && (
                  <Button
                    variant="secondary"
                    className="capture-btn"
                    disabled={isBusy}
                    onClick={() => void confirmConfigure(tool)}
                    title={t(lang, "ut.configureHint")}
                  >
                    <Wand2 size={12} /> {t(lang, "ut.configure")}
                  </Button>
                )}
                {showCopy && (
                  <Button
                    variant="secondary"
                    className="capture-btn"
                    onClick={() => void copyAddress()}
                    title={t(lang, "ut.copyAddress")}
                  >
                    {t(lang, "ut.copyAddress")}
                  </Button>
                )}
                {tool.currently_configured && (
                  <Button
                    variant="secondary"
                    className="capture-btn"
                    disabled={isBusy}
                    onClick={() => void confirmRestore(tool)}
                    title={t(lang, "ut.restoreHint")}
                  >
                    <RotateCcw size={12} /> {t(lang, "ut.restore")}
                  </Button>
                )}
              </div>
              {reason && <p className="capture-tool-detail">{reason}</p>}
              <details className="capture-tool-advanced">
                <summary>{t(lang, "ut.advanced")}</summary>
                <ul>
                  {tool.protocol && <li>Protocol: {tool.protocol}</li>}
                  {tool.detection_method && <li>Detection: {tool.detection_method}</li>}
                  {tool.data_path && <li>Data: {tool.data_path}</li>}
                  {tool.config_path && <li>Config: {tool.config_path}</li>}
                  {tool.detail && <li>{tool.detail}</li>}
                </ul>
              </details>
            </div>
          );
        })}
      </div>
    </Card>
  );
}
