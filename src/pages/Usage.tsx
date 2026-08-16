import { useEffect, useState } from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { AppStateApi } from "../hooks/useAppState";
import { Card, StatLine } from "../components/ui";
import { UsageStatusBar } from "../components/UsageStatusBar";
import { formatExact, formatTokens, effectiveRates } from "../services/format";
import { formatAggregateCost } from "../services/costFormat";
import type { UsagePeriod } from "../types";
import { normalizeLang, t } from "../i18n";
import type { Lang } from "../i18n";

const ORDER: UsagePeriod[] = ["today", "this_week", "this_month", "all_time"];
const ANALYTICS_RANGES = [
  { value: 7, label: "7D" },
  { value: 30, label: "30D" },
  { value: 90, label: "90D" },
  { value: 365, label: "1Y" },
] as const;
const DIMENSIONS = [
  { value: "model", label: "Model" },
  { value: "provider", label: "Provider" },
  { value: "tool", label: "Tool" },
  { value: "project", label: "Project" },
] as const;
const DIST_COLORS = [
  "#4f8cff",
  "#34c759",
  "#ffb020",
  "#af52de",
  "#ff5f57",
  "#2aa7a0",
  "#8e8e93",
  "#5ac8fa",
];

function HistorySection({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);
  const [range, setRange] = useState<number>(30);
  const [dim, setDim] = useState<string>("model");
  const [metric, setMetric] = useState<"tokens" | "cost">("tokens");

  useEffect(() => {
    void app.loadDailyAnalytics(range);
    // loadDailyAnalytics is a stable useCallback; `app` itself is recreated
    // every render and must NOT be a dependency (it caused an infinite
    // fetch/re-render loop that blanked the charts).
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [range]);
  useEffect(() => {
    void app.loadDimension(dim);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dim]);

  const data = app.dailyAnalytics.map((d) => ({
    day: d.day.slice(5),
    tokens: d.total_tokens,
    cost: Number(d.estimated_cost.toFixed(2)),
  }));
  const chartDataKey = metric === "tokens" ? "tokens" : "cost";
  const totalHit = app.dailyAnalytics.reduce((n, d) => n + d.cache_hit_tokens, 0);
  const totalMiss = app.dailyAnalytics.reduce((n, d) => n + d.cache_miss_tokens, 0);
  const cacheRate =
    totalHit + totalMiss > 0 ? ((totalHit / (totalHit + totalMiss)) * 100).toFixed(1) : null;
  const totalTokens = app.dimensionStats.reduce((n, s) => n + s.total_tokens, 0);

  return (
    <Card
      title={t(lang, "usage.history")}
      right={
        <div className="analytics-tabs">
          {ANALYTICS_RANGES.map((r) => (
            <button
              key={r.value}
              type="button"
              className={`analytics-tab ${range === r.value ? "active" : ""}`}
              onClick={() => setRange(r.value)}
            >
              {r.label}
            </button>
          ))}
        </div>
      }
    >
      <div className="analytics-chart">
        <ResponsiveContainer width="100%" height={140} minHeight={140}>
          <BarChart data={data}>
            <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,128,0.15)" />
            <XAxis dataKey="day" tick={{ fontSize: 10 }} interval="preserveStartEnd" />
            <YAxis tick={{ fontSize: 10 }} width={42} />
            <Tooltip
              contentStyle={{
                fontSize: 11,
                background: "var(--bg-solid)",
                border: "1px solid var(--border)",
                borderRadius: 8,
                color: "var(--text)",
              }}
              formatter={(v) => {
                const c = Number(v ?? 0);
                return metric === "cost"
                  ? formatAggregateCost({
                      estimated_cost: c,
                      priced_request_count: c > 0 ? 1 : 0,
                      unpriced_request_count: c > 0 ? 0 : 1,
                      currency: app.settings.currency,
                    }, undefined, undefined, lang).text
                  : formatExact(c);
              }}
            />
            <Bar
              dataKey={chartDataKey}
              fill="var(--accent)"
              radius={[2, 2, 0, 0]}
              name={metric === "cost" ? "Cost" : "Tokens"}
            />
          </BarChart>
        </ResponsiveContainer>
      </div>
      <div className="analytics-tabs chart-metric-tabs">
        {(["tokens", "cost"] as const).map((m) => (
          <button
            key={m}
            type="button"
            className={`analytics-tab ${metric === m ? "active" : ""}`}
            onClick={() => setMetric(m)}
          >
            {m === "tokens" ? "Tokens" : "Cost"}
          </button>
        ))}
      </div>
      {cacheRate && (
        <p className="analytics-cache">
          {t(lang, "usage.cacheRate").replace("{n}", String(app.analyticsRange))}：
          <strong>{cacheRate}%</strong>
        </p>
      )}

      <UsageHeatmap days={app.dailyAnalytics} currency={app.settings.currency} lang={lang} />

      <div className="analytics-dim">
        <span className="analytics-dim-label">{t(lang, "usage.rankBy")}</span>
        <div className="analytics-tabs">
          {DIMENSIONS.map((d) => (
            <button
              key={d.value}
              type="button"
              className={`analytics-tab ${dim === d.value ? "active" : ""}`}
              onClick={() => setDim(d.value)}
            >
              {d.label}
            </button>
          ))}
        </div>
      </div>
      {app.dimensionStats.length > 0 && (
        <div className="distribution-card">
          <div className="analytics-dim-label">{t(lang, "usage.distribution")}</div>
          <div className="distribution-body">
            <ResponsiveContainer width="45%" height={120} minHeight={120}>
              <PieChart>
                <Pie
                  data={app.dimensionStats.map((s) => ({ name: s.key, value: s.total_tokens }))}
                  dataKey="value"
                  nameKey="name"
                  innerRadius={26}
                  outerRadius={46}
                  paddingAngle={2}
                  strokeWidth={0}
                >
                  {app.dimensionStats.map((s, i) => (
                    <Cell key={s.key} fill={DIST_COLORS[i % DIST_COLORS.length]} />
                  ))}
                </Pie>
                <Tooltip
                  contentStyle={{
                    fontSize: 11,
                    background: "var(--bg-solid)",
                    border: "1px solid var(--border)",
                    borderRadius: 8,
                    color: "var(--text)",
                  }}
                  formatter={(v, name) => [`${formatExact(Number(v))} tokens`, String(name)]}
                />
              </PieChart>
            </ResponsiveContainer>
            <div className="distribution-legend">
              {app.dimensionStats.slice(0, 6).map((s, i) => (
                <span key={s.key} className="distribution-legend-item" title={s.key}>
                  <span
                    className="distribution-dot"
                    style={{ background: DIST_COLORS[i % DIST_COLORS.length] }}
                  />
                  <span className="distribution-name">{s.key}</span>
                  <span className="distribution-pct">
                    {Math.round((s.total_tokens / totalTokens) * 100)}%
                  </span>
                </span>
              ))}
            </div>
          </div>
        </div>
      )}
      <div className="analytics-rank">
        {app.dimensionStats.map((s, i) => {
          const cost = formatAggregateCost({
            estimated_cost: s.estimated_cost,
            priced_request_count: s.priced_request_count,
            unpriced_request_count: s.unpriced_request_count,
            currency: app.settings.currency,
          }, undefined, undefined, lang);
          return (
            <div key={s.key} className="analytics-rank-row">
              <span className="analytics-rank-idx">{i + 1}</span>
              <span className="analytics-rank-key" title={s.key}>
                {s.key}
              </span>
              <span className="analytics-rank-tokens">{formatTokens(s.total_tokens)}</span>
              <span className={`analytics-rank-cost ${cost.kind !== "value" ? "cost-na" : ""}`}>
                {cost.text}
              </span>
              {s.cache_hit_rate != null && (
                <span
                  className="analytics-rank-cache"
                  title={t(lang, "usage.cacheRateTitle")}
                >
                  Cache {Math.round(s.cache_hit_rate * 100)}%
                </span>
              )}
              <span className="analytics-rank-req">{s.requests.toLocaleString()} req</span>
            </div>
          );
        })}
        {app.dimensionStats.length === 0 && (
          <p className="empty-note">{t(lang, "usage.noAnalytics")}</p>
        )}
      </div>
    </Card>
  );
}

function UsageHeatmap({
  days,
  currency,
  lang,
}: {
  days: AppStateApi["dailyAnalytics"];
  currency: string;
  lang: Lang;
}) {
  const recent = days.slice(-14);
  if (recent.length === 0) return null;
  const max = Math.max(1, ...recent.map((d) => d.total_tokens));
  return (
    <div className="usage-heatmap">
      <div className="analytics-dim-label">{t(lang, "usage.heatmap14d")}</div>
      <div className="heatmap-grid">
        {recent.map((d) => {
          const ratio = d.total_tokens / max;
          const intensity = d.total_tokens > 0 ? 0.25 + 0.75 * ratio : 0.06;
          return (
            <div
              key={d.day}
              className="heatmap-cell"
              title={`${d.day}\nTokens: ${formatExact(d.total_tokens)}\nCost: ${formatAggregateCost({
                estimated_cost: d.estimated_cost,
                priced_request_count: d.estimated_cost > 0 ? 1 : 0,
                unpriced_request_count: d.estimated_cost > 0 ? 0 : 1,
  currency,
              }, undefined, undefined, lang).text}`}
              style={{
                background: d.total_tokens > 0 ? `var(--accent)` : "var(--input-bg)",
                opacity: intensity,
                boxShadow: d.estimated_cost > 0 ? `0 0 0 1px var(--warn) inset` : undefined,
              }}
            >
              <span className="heatmap-day">{d.day.slice(8)}</span>
            </div>
          );
        })}
      </div>
      <p className="analytics-cache" style={{ marginTop: 4 }}>
        {t(lang, "usage.heatmapLegend")}
      </p>
    </div>
  );
}

export function Usage({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);
  const { stats } = app;
  const rates = effectiveRates(app.settings);
  const displayCurrency = app.settings.currency || "CNY";
  return (
    <div className="page usage-page">
      <UsageStatusBar
        status={app.usageStatus}
        onOpenSettings={() => app.setPage("settings")}
        onEnableProxy={() => void app.enableProxy()}
        lang={app.settings.language}
      />
      {ORDER.map((p) => {
        const s = stats[p];
        const cost = formatAggregateCost(s, displayCurrency, rates, lang);
        return (
          <Card
            key={p}
            title={
              p === "today"
                ? t(lang, "ov.today")
                : p === "this_week"
                  ? t(lang, "ov.week")
                  : p === "this_month"
                    ? t(lang, "ov.month")
                    : t(lang, "ov.all")
            }
          >
            <div className="usage-hero">{formatTokens(s.total_tokens)} tokens</div>
            <div className="usage-grid">
              <StatLine label={t(lang, "usage.input")} value={formatTokens(s.prompt_tokens)} />
              <StatLine label={t(lang, "usage.output")} value={formatTokens(s.completion_tokens)} />
              <StatLine label={t(lang, "usage.cacheHit")} value={formatTokens(s.prompt_cache_hit_tokens)} />
              <StatLine label={t(lang, "usage.cacheMiss")} value={formatTokens(s.prompt_cache_miss_tokens)} />
              <StatLine label={t(lang, "usage.reasoning")} value={formatTokens(s.reasoning_tokens)} />
              <StatLine label="Requests" value={s.requests.toLocaleString()} />
            </div>
            <div className="usage-cost">
              <span>
                {cost.note}
                {cost.sub ? ` · ${cost.sub}` : ""}
              </span>
              <strong className={cost.kind !== "value" ? "cost-na" : ""}>{cost.text}</strong>
            </div>
          </Card>
        );
      })}
      <HistorySection app={app} />
      <p className="local-usage-note">
        {t(lang, "usage.localUsageNote")}
      </p>
    </div>
  );
}
