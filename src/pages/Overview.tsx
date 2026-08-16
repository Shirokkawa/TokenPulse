import { RefreshCw, TriangleAlert } from "lucide-react";
import type { AppStateApi } from "../hooks/useAppState";
import { BalanceCard } from "../components/BalanceCard";
import { CostSummary } from "../components/CostSummary";
import { TokenChart } from "../components/TokenChart";
import { UsageCard } from "../components/UsageCard";
import { Button } from "../components/ui";
import {
  formatAgo,
  formatMoney,
  formatTime,
  formatTokens,
  effectiveRates,
} from "../services/format";
import { formatAggregateCost } from "../services/costFormat";
import { usageSourceLabel } from "../services/usageStatus";
import { parseOverviewModules } from "../services/storage";
import type { UsageRecord } from "../types";
import { normalizeLang, t, type Lang } from "../i18n";

export function Overview({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);
  const {
    balance,
    balanceLoading,
    stats,
    settings,
    series,
    seriesMode,
    seriesCount,
    refreshAll,
    changeSeries,
    lastRefreshAt,
    hasKey,
  } = app;

  const status = balance?.status ?? (hasKey ? "connecting" : "no-key");
  const offline = status === "offline" || status === "error";
  const lastSuccess = balance?.last_success_at;
  const rates = effectiveRates(app.settings);
  const size = settings.window_size || "normal";
  // Keep the homepage glanceable: fewer rows on smaller windows so the nav
  // never gets pushed far below the fold.
  const listLimit = size === "expanded" ? 6 : 4;
  const modules = parseOverviewModules(settings.overview_modules);

  // Lightweight anomaly hint only — the full Usage Source / Proxy / Last
  // Captured status now lives in Settings → Usage Tracking.
  const us = app.usageStatus;
  const needsAttention =
    us.state === "no-key" ||
    us.state === "proxy-stopped" ||
    (us.state === "waiting" && us.action === "open-settings");

  return (
    <div className="page overview">
      {offline && (
        <div className="offline-banner">
          <TriangleAlert size={13} />
          <span>
            ⚠ {t(lang, "ov.refreshFail")}
            {lastSuccess ? t(lang, "ov.showStale").replace("{ago}", formatAgo(lastSuccess, lang)) : ""}
          </span>
        </div>
      )}

      {needsAttention && (
        <div className="overview-hint">
          <TriangleAlert size={13} />
          <span className="overview-hint-text">{us.message}</span>
          {us.state === "proxy-stopped" && (
            <Button
              variant="primary"
              className="usage-status-action"
              onClick={() => void app.enableProxy()}
            >
              Enable Proxy
            </Button>
          )}
          {(us.state === "no-key" || us.state === "waiting") && (
            <Button
              variant="secondary"
              className="usage-status-action"
              onClick={() => app.setPage("settings")}
            >
              Open Settings
            </Button>
          )}
        </div>
      )}

      {!settings.onboarded && !hasKey && (
        <div className="overview-hint" style={{ borderColor: "var(--border)" }}>
          <span className="overview-hint-text">
            {t(lang, "ov.welcome")}
          </span>
          <Button
            variant="secondary"
            className="usage-status-action"
            onClick={() => app.setPage("settings")}
          >
            {t(lang, "ov.goSettings")}
          </Button>
          <Button
            variant="ghost"
            className="usage-status-action"
            onClick={() => void app.saveSettings({ ...settings, onboarded: true })}
          >
            {t(lang, "ov.gotIt")}
          </Button>
        </div>
      )}

      {modules.map((k) => {
        switch (k) {
          case "provider":
            return (
              <ProviderStatusRow key={k} status={status} lastSuccess={lastSuccess} lang={lang} />
            );
          case "balance":
            return <BalanceCard key={k} balance={balance} settings={settings} />;
          case "usage":
            return (
              <div key={k} className="page-grid">
                <UsageCard title={t(lang, "ov.today")} stats={stats.today} currency={settings.currency} rates={rates} lang={lang} />
                <UsageCard
                  title={t(lang, "ov.month")}
                  stats={stats.this_month}
                  showCost
                  currency={settings.currency}
                  rates={rates}
                />
              </div>
            );
          case "cost":
            return (
              <CostSummary
                key={k}
                today={stats.today}
                month={stats.this_month}
                currency={settings.currency}
                rates={rates}
                lang={lang}
              />
            );
          case "top_recent":
            return (
              <div key={k} className="overview-grid-2">
                <TopModelsCard
                  models={app.models}
                  currency={settings.currency}
                  rates={rates}
                  limit={listLimit}
                  onOpen={() => app.setPage("models")}
                  lang={lang}
                />
                <RecentActivityCard
                  records={app.recentActivity.slice(0, listLimit)}
                  currency={settings.currency}
                  rates={rates}
                  lang={lang}
                />
              </div>
            );
          case "budget":
            return app.budget &&
              (app.budget.month_budget > 0 || app.budget.anomaly_flagged) ? (
              <div key={k} className="overview-budget">
                {app.budget.anomaly_flagged && app.budget.anomaly_reason && (
                  <div className="overview-hint">
                    <TriangleAlert size={13} />
                    <span className="overview-hint-text">{app.budget.anomaly_reason}</span>
                  </div>
                )}
                {app.budget.month_budget > 0 && (
                  <div className="budget-line">
                    <span>
                      {t(lang, "ov.budgetMonth").replace(
                        "{amount}",
                        formatMoney(app.budget.month_budget, app.budget.currency),
                      )}
                    </span>
                    <span>
                      {t(lang, "ov.budgetUsed")
                        .replace(
                          "{amount}",
                          formatMoney(app.budget.month_used, app.budget.currency),
                        )
                        .replace("{pct}", String(Math.round(app.budget.month_percent ?? 0)))}
                    </span>
                    <span>
                      {t(lang, "ov.budgetForecast").replace(
                        "{amount}",
                        formatMoney(app.budget.forecast_month_end, app.budget.currency),
                      )}
                    </span>
                    {app.budget.forecast_exhaust_date && (
                      <span>
                        {t(lang, "ov.budgetExhaust").replace(
                          "{date}",
                          app.budget.forecast_exhaust_date,
                        )}
                      </span>
                    )}
                    <div className="budget-bar">
                      <div
                        className="budget-bar-fill"
                        style={{
                          width: `${Math.min(100, Math.max(0, app.budget.month_percent ?? 0))}%`,
                        }}
                      />
                    </div>
                  </div>
                )}
              </div>
            ) : null;
          case "chart":
            return (
              <TokenChart
                key={k}
                series={series}
                range={{ mode: seriesMode, count: seriesCount }}
                onRange={(mode, count) => void changeSeries(mode, count)}
              />
            );
          default:
            return null;
        }
      })}

      <div className="overview-footer">
        <div className="updated">
          {lastRefreshAt ? (
            <>
              Updated <strong>{formatTime(lastRefreshAt)}</strong>
              <span className="updated-ago">{t(lang, "ov.updatedAgo").replace("{ago}", formatAgo(lastRefreshAt, lang))}</span>
            </>
          ) : (
            t(lang, "ov.notRefreshed")
          )}
        </div>
        <Button
          variant="ghost"
          onClick={() => void refreshAll()}
          disabled={balanceLoading}
          className="refresh-btn"
          title={t(lang, "ov.refreshNow")}
        >
          <RefreshCw size={14} className={balanceLoading ? "spin" : ""} />
        </Button>
      </div>
      <p className="local-usage-note">{t(lang, "usage.localUsageNote")}</p>
    </div>
  );
}

const PROVIDER_STATUS: Record<string, { label: string; tone: string }> = {
  connected: { label: "pst.connected", tone: "ok" },
  connecting: { label: "pst.connecting", tone: "warn" },
  offline: { label: "pst.offline", tone: "warn" },
  error: { label: "pst.error", tone: "error" },
  "no-key": { label: "pst.noKey", tone: "warn" },
  unknown: { label: "pst.unknown", tone: "neutral" },
};

function ProviderStatusRow({
  status,
  lastSuccess,
  lang,
}: {
  status: string;
  lastSuccess?: string | null;
  lang: Lang;
}) {
  const meta = PROVIDER_STATUS[status] ?? { label: status, tone: "neutral" };
  return (
    <div className="provider-status-row">
      <span className={`st-${meta.tone}`}>
        <span className="dot" />
      </span>
      <span className="provider-status-name">DeepSeek</span>
      <span className="provider-status-label">{t(lang, meta.label)}</span>
      {lastSuccess && (
        <span className="provider-status-since">
          {t(lang, "ov.lastSuccess").replace("{ago}", formatAgo(lastSuccess, lang))}
        </span>
      )}
    </div>
  );
}

function TopModelsCard({
  models,
  currency,
  rates,
  limit,
  onOpen,
  lang,
}: {
  models: AppStateApi["models"];
  currency: string;
  rates: ReturnType<typeof effectiveRates>;
  limit: number;
  onOpen: () => void;
  lang: Lang;
}) {
  const top = [...models]
    .sort((a, b) => b.total_tokens - a.total_tokens)
    .slice(0, limit);
  return (
    <div className="overview-card">
      <div className="overview-card-head">
          <span>{t(lang, "ov.topModels")}</span>
        <button type="button" className="icon-btn" title={t(lang, "ov.viewAllModels")} onClick={onOpen}>
          →
        </button>
      </div>
      {top.length === 0 ? (
              <p className="empty-note">{t(lang, "ov.noModels")}</p>
      ) : (
        <div className="top-models">
          {top.map((m) => {
            const cost = formatAggregateCost(
              { ...m, currency },
              currency,
              rates,
              lang,
            );
            return (
              <div key={m.model} className="top-model-row">
                <span className="top-model-name" title={m.model}>
                  {m.model || "Unknown"}
                </span>
                <span className="top-model-tokens">{formatTokens(m.total_tokens)}</span>
                <span className={`top-model-cost ${cost.kind !== "value" ? "cost-na" : ""}`}>
                  {cost.text}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

function RecentActivityCard({
  records,
  currency,
  rates,
  lang,
}: {
  records: UsageRecord[];
  currency: string;
  rates: ReturnType<typeof effectiveRates>;
  lang: Lang;
}) {
  return (
    <div className="overview-card">
      <div className="overview-card-head">
          <span>{t(lang, "ov.recent")}</span>
      </div>
      {records.length === 0 ? (
              <p className="empty-note">{t(lang, "ov.noUsage")}</p>
      ) : (
        <div className="recent-activity">
          {records.map((r) => {
            const cost = formatAggregateCost(
              {
                estimated_cost: r.estimated_cost ?? 0,
                priced_request_count: r.estimated_cost != null ? 1 : 0,
                unpriced_request_count: r.estimated_cost == null ? 1 : 0,
                currency: r.currency,
              },
              currency,
              rates,
              lang,
            );
            return (
              <div key={r.id} className="recent-row" title={r.request_id}>
                <span className="recent-time">{formatTime(r.timestamp)}</span>
                <span className="recent-main">
                  <span className="recent-model">{r.model || "Unknown"}</span>
                  <span className="recent-meta">
                    {r.provider_resolved ?? r.provider_id} · {usageSourceLabel(r.usage_source)}
                  </span>
                </span>
                <span className="recent-tokens">{formatTokens(r.total_tokens)}</span>
                <span className={`recent-cost ${cost.kind !== "value" ? "cost-na" : ""}`}>
                  {cost.text}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
