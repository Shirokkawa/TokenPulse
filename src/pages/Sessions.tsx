import { useEffect, useMemo, useState } from "react";
import type { AppStateApi } from "../hooks/useAppState";
import type { SessionSummary, UsageRecord } from "../types";
import { formatAggregateCost } from "../services/costFormat";
import { formatAgo, formatDateTime, formatNumber, formatTime, formatTokens } from "../services/format";
import { usageSourceLabel } from "../services/usageStatus";
import { api } from "../services/api";
import { Card, StatLine } from "../components/ui";
import { normalizeLang, t, type Lang } from "../i18n";

/** Short session id: first and last 8 chars with ellipsis in the middle. */
function shortSessionId(id: string | null): string {
  if (!id) return "";
  if (id.length <= 20) return id;
  return `${id.slice(0, 8)}…${id.slice(-8)}`;
}

/** Human label for an attribution confidence value (high/medium/low/unknown). */
function confidenceLabel(c: string, lang: Lang): string {
  switch ((c || "").toLowerCase()) {
    case "high": return t(lang, "conf.high");
    case "medium": return t(lang, "conf.medium");
    case "low": return t(lang, "conf.low");
    default: return t(lang, "conf.unknown");
  }
}

/** Human label for an attribution source (git_root / workspace_cwd / ...). */
function sourceLabel2(s: string, lang: Lang): string {
  switch ((s || "").toLowerCase()) {
    case "git_root": return t(lang, "src.gitRepo");
    case "workspace_cwd": return t(lang, "src.workspace");
    default: return s;
  }
}

function sourceText(s: SessionSummary): string {
  const list = s.sources
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);
  if (list.length === 0) return "—";
  const first = usageSourceLabel(list[0]);
  return list.length > 1 ? `${first} +${list.length - 1}` : first;
}

function ranges(lang: Lang) {
  return [
    { value: "all", label: t(lang, "common.all") },
    { value: "90", label: t(lang, "models.range90") },
    { value: "30", label: t(lang, "models.range30") },
    { value: "7", label: t(lang, "models.range7") },
  ] as const;
}

function sinceDays(days: string): string | undefined {
  if (days === "all") return undefined;
  return new Date(Date.now() - Number(days) * 86_400_000).toISOString();
}

function SessionDetail({
  s,
  currency,
  lang,
}: {
  s: SessionSummary;
  currency: string;
  lang: Lang;
}) {
  const [records, setRecords] = useState<UsageRecord[] | null>(null);
  const cost = formatAggregateCost(
    {
      estimated_cost: s.estimated_cost,
      priced_request_count: s.priced_request_count,
      unpriced_request_count: s.unpriced_request_count,
      currency: s.currency,
    },
    currency,
    undefined,
    lang,
  );
  const models = s.models.split(",").map((m) => m.trim()).filter(Boolean).slice(0, 4);
  const sources = s.sources.split(",").map((x) => x.trim()).filter(Boolean);

  useEffect(() => {
    let cancelled = false;
    setRecords(null);
    void api
      .getSessionRecords(s.provider_id, s.account_id, s.session_id ?? "uncategorized", 200)
      .then((r) => {
        if (!cancelled) setRecords(r);
      })
      .catch(() => {
        if (!cancelled) setRecords([]);
      });
    return () => {
      cancelled = true;
    };
  }, [s]);

  return (
    <div className="session-detail">
      {!s.session_id && (
        <p className="session-cost-sub session-uncategorized-note">
          {t(lang, "sessions.uncatNote")}
        </p>
      )}
      <div className="session-detail-grid">
        <StatLine label={t(lang, "sessions.total")} value={formatNumber(s.total_tokens)} strong />
        <StatLine label={t(lang, "sessions.input")} value={formatNumber(s.prompt_tokens)} />
        <StatLine label={t(lang, "sessions.output")} value={formatNumber(s.completion_tokens)} />
        <StatLine label={t(lang, "sessions.cache")} value={`${formatNumber(s.prompt_cache_hit_tokens)} / ${formatNumber(s.prompt_cache_miss_tokens)}`} />
        <StatLine label={t(lang, "sessions.reasoning")} value={formatNumber(s.reasoning_tokens)} />
        <StatLine label={t(lang, "sessions.requests")} value={formatNumber(s.requests)} />
        <StatLine label={t(lang, "sessions.firstUsed")} value={formatDateTime(s.started_at)} />
        <StatLine label={t(lang, "common.lastUsed")} value={formatDateTime(s.last_activity_at)} />
        <StatLine label="Cost" value={<span title={cost.sub ? `${cost.note} · ${cost.sub}` : cost.note} className={cost.kind !== "value" ? "cost-na" : ""}>{cost.text}</span>} />
        {cost.sub && <p className="session-cost-sub">{cost.sub}</p>}
      </div>
      <div className="session-detail-meta">
        <span>Provider: <strong>{s.provider_id || "—"}</strong></span>
        <span
          title={
            s.workspace_root || s.repository_root || s.project_name || undefined
          }
        >
          {t(lang, "sessions.project")}<strong>{s.project_name ?? "Unknown"}</strong>
        </span>
        {s.attribution_confidence && (
          <span>
            {t(lang, "sessions.attrConfidence")}<strong>{confidenceLabel(s.attribution_confidence, lang)}</strong>
            <strong>{confidenceLabel(s.attribution_confidence, lang)}</strong>
          </span>
        )}
        {s.repository_root && <span>Repository: <strong>{s.repository_root}</strong></span>}
        {s.workspace_root && <span>Workspace: <strong>{s.workspace_root}</strong></span>}
        {s.attribution_source && (
          <span>
            {t(lang, "sessions.attrSource")}<strong>{sourceLabel2(s.attribution_source, lang)}</strong>
          </span>
        )}
        <span>{t(lang, "sessions.source")}<strong>{sources.length ? sources.map(usageSourceLabel).join(", ") : "—"}</strong></span>
        {models.length > 0 && <span>{t(lang, "sessions.models")}<strong>{models.join(", ")}</strong></span>}
        {s.unpriced_request_count > 0 && (
          <span className="session-cost-sub">
            {t(lang, "sessions.unpriced").replace("{n}", String(s.unpriced_request_count))}
          </span>
        )}
      </div>
      <div className="session-timeline">
        <div className="session-timeline-head">
          <span>{t(lang, "sessions.timeline")}</span>
        </div>
        {records === null ? (
          <p className="empty-note">{t(lang, "common.loading")}</p>
        ) : records.length === 0 ? (
          <p className="empty-note">{t(lang, "common.empty")}</p>
        ) : (
          <div className="session-request-list">
            {records.map((r) => (
              <RequestRow key={r.id} r={r} currency={currency} lang={lang} />
            ))}
            {records.length >= 200 && (
              <p className="empty-note">{t(lang, "sessions.showLimit")}</p>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function RequestRow({ r, currency, lang }: { r: UsageRecord; currency: string; lang: Lang }) {
  const cost = formatAggregateCost(
    {
      estimated_cost: r.estimated_cost ?? 0,
      priced_request_count: r.estimated_cost != null ? 1 : 0,
      unpriced_request_count: r.estimated_cost == null ? 1 : 0,
      currency: r.currency,
    },
    currency,
    undefined,
    lang,
  );
  const rid = r.request_id.length > 16 ? `${r.request_id.slice(0, 8)}…${r.request_id.slice(-6)}` : r.request_id;
  return (
    <div className="session-request">
      <span className="session-request-time">{formatTime(r.timestamp)}</span>
      <span className="session-request-model" title={r.model}>
        {r.model || "Unknown"}
      </span>
      <span className="session-request-tokens">
        In {formatNumber(r.prompt_tokens)} · Out {formatNumber(r.completion_tokens)}
        {r.prompt_cache_hit_tokens > 0
          ? ` · Cache ${formatNumber(r.prompt_cache_hit_tokens)}`
          : ""}
      </span>
      <span className={`session-request-cost ${cost.kind !== "value" ? "cost-na" : ""}`}>
        {cost.text}
      </span>
      <span className="session-request-src">{usageSourceLabel(r.usage_source)}</span>
      <span className="session-request-id" title={r.request_id}>
        {rid}
      </span>
    </div>
  );
}

export function Sessions({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);
  const [selected, setSelected] = useState<SessionSummary | null>(null);
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState("all");
  const [sort, setSort] = useState<"activity" | "tokens" | "cost" | "requests">("activity");
  const [range, setRange] = useState("all");

  const providers = useMemo(() => {
    const set = new Set<string>();
    for (const s of app.sessions) if (s.provider_id) set.add(s.provider_id);
    return [...set].sort();
  }, [app.sessions]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = app.sessions.filter((s) => {
      if (provider !== "all" && s.provider_id !== provider) return false;
      if (!q) return true;
      const haystack = [
        s.session_id ?? "",
        s.project_name ?? "",
        s.models,
        s.provider_id,
        s.sources,
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
    list.sort((a, b) => {
      switch (sort) {
        case "tokens":
          return b.total_tokens - a.total_tokens;
        case "cost":
          return b.estimated_cost - a.estimated_cost;
        case "requests":
          return b.requests - a.requests;
        default:
          return b.last_activity_at.localeCompare(a.last_activity_at);
      }
    });
    return list;
  }, [app.sessions, query, provider, sort]);

  return (
    <div className="page sessions-page">
      <Card
        title={t(lang, "sessions.title")}
        right={
          <button
            type="button"
            className="icon-btn"
            title={t(lang, "common.refresh")}
            onClick={() => void app.loadSessions(sinceDays(range))}
          >
            <span className={app.sessionsLoading ? "spin" : ""}>↻</span>
          </button>
        }
      >
        <p className="field-note">
          {t(lang, "sessions.intro")}
        </p>
        <div className="model-toolbar">
          <input
            className="text-field model-search"
            placeholder={t(lang, "sessions.search")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <select
            className="select model-filter"
            value={provider}
            onChange={(e) => setProvider(e.target.value)}
          >
            <option value="all">{t(lang, "sessions.allProviderTool")}</option>
            {providers.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
          <select
            className="select model-filter"
            value={sort}
            onChange={(e) => setSort(e.target.value as typeof sort)}
          >
            <option value="activity">{t(lang, "models.byLastUsed")}</option>
            <option value="tokens">{t(lang, "models.byTokens")}</option>
            <option value="cost">{t(lang, "models.byCost")}</option>
            <option value="requests">{t(lang, "models.byRequests")}</option>
          </select>
          <div className="analytics-tabs">
            {ranges(lang).map((r) => (
              <button
                key={r.value}
                type="button"
                className={`analytics-tab ${range === r.value ? "active" : ""}`}
                onClick={() => {
                  setRange(r.value);
                  void app.loadSessions(sinceDays(r.value));
                }}
              >
                {r.label}
              </button>
            ))}
          </div>
        </div>
        {app.sessions.length === 0 ? (
          <p className="empty-note">
            {app.sessionsLoading ? t(lang, "common.loading") : t(lang, "sessions.noData")}
          </p>
        ) : visible.length === 0 ? (
          <p className="empty-note">{t(lang, "sessions.noMatch")}</p>
        ) : (
          <div className="session-list">
            {visible.map((s) => {
              const cost = formatAggregateCost(
                {
                  estimated_cost: s.estimated_cost,
                  priced_request_count: s.priced_request_count,
                  unpriced_request_count: s.unpriced_request_count,
                  currency: s.currency,
                },
                app.settings.currency,
                undefined,
                lang,
              );
              const isSel = selected === s;
              return (
                <div key={`${s.provider_id}:${s.account_id}:${s.session_id ?? ""}`}>
                  <button
                    type="button"
                    className={`session-row ${isSel ? "active" : ""}`}
                    onClick={() => setSelected(isSel ? null : s)}
                  >
                    <span className="session-row-main">
                      <span className="session-row-name">
                        {s.session_title ||
                          (s.session_id ? shortSessionId(s.session_id) : t(lang, "sessions.uncategorized"))}
                      </span>
                      {s.session_title && s.session_id ? (
                        <span className="session-row-project">{shortSessionId(s.session_id)}</span>
                      ) : null}
                      {s.project_name && (
                        <span
                          className="session-row-project"
                          title={s.workspace_root || s.repository_root || undefined}
                        >
                          Project: {s.project_name}
                        </span>
                      )}
                      <span className="session-row-time">
                        {formatDateTime(s.last_activity_at)} · {formatAgo(s.last_activity_at, lang)}
                      </span>
                    </span>
                    <span className="session-row-tokens">{formatTokens(s.total_tokens)}</span>
                    <span className={`session-row-cost ${cost.kind !== "value" ? "cost-na" : ""}`}>
                      {cost.text}
                    </span>
                    <span className="session-row-meta">
                      {s.provider_id || "?"} · {sourceText(s)}
                    </span>
                  </button>
                  {isSel && (
                    <SessionDetail s={s} currency={app.settings.currency} lang={lang} />
                  )}
                </div>
              );
            })}
          </div>
        )}
      </Card>
    </div>
  );
}
