import type { UsageStatusResult } from "../services/usageStatus";
import { Button } from "./ui";
import { normalizeLang, t } from "../i18n";

/**
 * Compact, single-purpose status strip for the Usage data source.
 * Normal state: one row (source · proxy · last captured).
 * Abnormal/empty states: one extra line + a single action button.
 */
export function UsageStatusBar({
  status,
  onOpenSettings,
  onEnableProxy,
  lang = "zh",
}: {
  status: UsageStatusResult;
  onOpenSettings: () => void;
  onEnableProxy: () => void;
  lang?: Parameters<typeof normalizeLang>[0];
}) {
  const L = normalizeLang(lang);
  return (
    <div className={`usage-status usage-status-${status.state}`}>
      <div className="usage-status-row">
        {"sourceLabel" in status && status.sourceLabel && (
          <span className="usage-status-item">
            {t(L, "ut.usageSource")}: {status.sourceLabel}
          </span>
        )}
        {"proxyLabel" in status && (
          <span className="usage-status-item">
            <span className={`dot ${status.proxyLabel === "Running" ? "st-ok" : "st-warn"}`} />
            {t(L, "ut.proxy")}:{" "}
            {status.proxyLabel === "Running"
              ? t(L, "ut.statusRunning")
              : t(L, "ut.statusStopped")}
          </span>
        )}
        <span className="usage-status-item">
          {t(L, "ut.lastCaptured")}: {status.lastCapturedText}
        </span>
      </div>
      {status.message && (
        <div className="usage-status-msg">
          <span>{status.message}</span>
          {status.action === "enable-proxy" && (
            <Button variant="primary" className="usage-status-action" onClick={onEnableProxy}>
              {t(L, "ut.enableProxy")}
            </Button>
          )}
          {status.action === "open-settings" && (
            <Button variant="secondary" className="usage-status-action" onClick={onOpenSettings}>
              {t(L, "ov.goSettings")}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
