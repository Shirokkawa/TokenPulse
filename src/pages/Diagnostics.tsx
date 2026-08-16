import { useEffect, useState } from "react";
import type { AppStateApi } from "../hooks/useAppState";
import { Card, StatLine } from "../components/ui";
import { formatExact, formatTokens } from "../services/format";
import { usageSourceLabel } from "../services/usageStatus";
import { api } from "../services/api";
import type { WslInfo } from "../types";
import { normalizeLang, t } from "../i18n";

function healthLabels(lang: ReturnType<typeof normalizeLang>) {
  return {
    priced: { label: t(lang, "diag.healthPriced"), fix: "—", tone: "ok" },
    provider_unknown: {
      label: t(lang, "diag.healthProviderUnknown"),
      fix: t(lang, "diag.fixPricing"),
      tone: "warn",
    },
    model_unknown: {
      label: t(lang, "diag.healthModelUnknown"),
      fix: t(lang, "diag.fixModel"),
      tone: "warn",
    },
    pricing_missing: {
      label: t(lang, "diag.healthPricingMissing"),
      fix: t(lang, "diag.fixPricing"),
      tone: "warn",
    },
    example_pricing_only: {
      label: t(lang, "diag.healthExampleOnly"),
      fix: t(lang, "diag.fixExample"),
      tone: "warn",
    },
  };
}

export function Diagnostics({ app }: { app: AppStateApi }) {
  const d = app.diagnostics;
  const lang = normalizeLang(app.settings.language);
  const labels = healthLabels(lang);
  const balance = app.balance;
  const balanceStatus = balance?.status ?? (app.hasKey ? "connecting" : "no-key");
  const [wsl, setWsl] = useState<WslInfo | null>(null);
  useEffect(() => {
    void api.getWslStatus().then(setWsl);
  }, []);

  return (
    <div className="page diagnostics-page">
      <Card title={t(lang, "diag.system")}>
        <StatLine
          label="WSL"
          value={
            wsl === null
              ? t(lang, "common.loading")
              : wsl.available
                ? t(lang, "diag.wslAvailable").replace("{distros}", wsl.distros.join(", ") || t(lang, "diag.noDistro"))
                : t(lang, "diag.wslUnavailable")
          }
        />
      </Card>
      <Card title={t(lang, "diag.db")}>
        <div className="usage-grid">
          <StatLine label={t(lang, "diag.dbVersion")} value={d ? `v${d.db_version}` : "—"} />
          <StatLine label={t(lang, "diag.records")} value={d ? formatExact(d.record_count) : "—"} />
          <StatLine label={t(lang, "diag.totalTokens")} value={d ? formatTokens(d.total_tokens) : "—"} />
          <StatLine
            label={t(lang, "diag.pricedUnpriced")}
            value={d ? `${d.priced_requests} / ${d.unpriced_requests}` : "—"}
          />
        </div>
      </Card>

      <Card title={t(lang, "diag.provider")}>
        <div className="usage-grid">
          <StatLine label="DeepSeek Balance" value={balanceStatus} />
          {balance?.last_success_at && (
            <StatLine label={t(lang, "diag.lastSuccess")} value={balance.last_success_at.replace("T", " ")} />
          )}
          {balance?.error && <p className="field-note">{balance.error}</p>}
        </div>
      </Card>

      <Card title={t(lang, "diag.health")}>
        {app.costHealth.length === 0 ? (
          <p className="empty-note">{t(lang, "diag.noData")}</p>
        ) : (
          <div className="health-list">
            {app.costHealth.map((h) => {
              const meta = (
                labels as Record<string, { label: string; fix: string; tone: string }>
              )[h.reason] ?? {
                label: h.reason,
                fix: t(lang, "diag.unknownFix"),
                tone: "warn",
              };
              return (
                <div key={h.reason} className="health-row">
                  <span className={`health-dot st-${meta.tone}`} />
                  <span className="health-label">{meta.label}</span>
                  <span className="health-count">{h.count.toLocaleString()}</span>
                  <span className="health-fix">{meta.fix}</span>
                </div>
              );
            })}
          </div>
        )}
      </Card>

      <Card title={t(lang, "diag.tools")}>
        <div className="health-list">
          {(app.capture?.tools ?? []).map((t) => (
            <div key={t.tool_id} className="health-row">
              <span
                className={`health-dot ${t.can_capture ? "st-ok" : "st-warn"}`}
              />
              <span className="health-label">{t.display_name}</span>
              <span className="health-count">{t.status}</span>
              <span className="health-fix">
                local={t.local_capture} · proxy={t.proxy_configuration}
              </span>
            </div>
          ))}
        </div>
      </Card>

      <Card title={t(lang, "diag.sources")}>
        <div className="health-list">
          {(d?.records_by_source ?? []).map((s) => (
            <div key={s.source} className="health-row">
              <span className="health-dot st-neutral" />
              <span className="health-label">{usageSourceLabel(s.source)}</span>
              <span className="health-count">{s.count.toLocaleString()}</span>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
