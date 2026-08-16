import { useMemo, useState } from "react";
import type { AppStateApi } from "../hooks/useAppState";
import { Button, Card } from "../components/ui";
import { formatAgo, formatTokens } from "../services/format";
import { formatAggregateCost } from "../services/costFormat";
import type { ModelStat } from "../types";
import { api } from "../services/api";
import { normalizeLang, t } from "../i18n";
import type { Lang } from "../i18n";

type SortKey = "tokens" | "requests" | "cost" | "last_used";

function sinceDays(days: string): string | undefined {
  if (days === "all") return undefined;
  return new Date(Date.now() - Number(days) * 86_400_000).toISOString();
}

export function Models({ app }: { app: AppStateApi }) {
  const { models, modelsLoading } = app;
  const lang = normalizeLang(app.settings.language);
  const RANGES = [
    { value: "all", label: t(lang, "common.all") },
    { value: "90", label: t(lang, "models.range90") },
    { value: "30", label: t(lang, "models.range30") },
    { value: "7", label: t(lang, "models.range7") },
  ] as const;
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState("all");
  const [sort, setSort] = useState<SortKey>("tokens");
  const [range, setRange] = useState("all");
  const [discovering, setDiscovering] = useState(false);

  const discover = async () => {
    setDiscovering(true);
    try {
      const models = await api.refreshModels();
      app.pushToast({
        kind: "success",
        text: t(lang, "models.discovered").replace("{n}", String(models.length)),
      });
      void app.loadModels();
    } catch (e) {
      app.pushToast({
        kind: "error",
        text: t(lang, "models.refreshFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
    } finally {
      setDiscovering(false);
    }
  };

  const providers = useMemo(() => {
    const set = new Set<string>();
    for (const m of models) if (m.provider) set.add(m.provider);
    return [...set].sort();
  }, [models]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = models.filter(
      (m) =>
        (provider === "all" || m.provider === provider) &&
        (!q || m.model.toLowerCase().includes(q)),
    );
    list.sort((a, b) => {
      switch (sort) {
        case "requests":
          return b.requests - a.requests;
        case "cost":
          return b.estimated_cost - a.estimated_cost;
        case "last_used":
          return (b.last_used_at ?? "").localeCompare(a.last_used_at ?? "");
        default:
          return b.total_tokens - a.total_tokens;
      }
    });
    return list;
  }, [models, query, provider, sort]);

  return (
    <div className="page models-page">
      <Card title="Models">
        <div className="model-toolbar">
          <div className="model-toolbar-row">
            <input
              className="text-field model-search"
              placeholder={t(lang, "models.search")}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <select
              className="select model-filter"
              value={provider}
              onChange={(e) => setProvider(e.target.value)}
            >
              <option value="all">{t(lang, "models.allProvider")}</option>
              {providers.map((p) => (
                <option key={p} value={p}>
                  {p}
                </option>
              ))}
            </select>
            <select
              className="select model-filter"
              value={sort}
              onChange={(e) => setSort(e.target.value as SortKey)}
            >
              <option value="tokens">{t(lang, "models.byTokens")}</option>
              <option value="requests">{t(lang, "models.byRequests")}</option>
              <option value="cost">{t(lang, "models.byCost")}</option>
              <option value="last_used">{t(lang, "models.byLastUsed")}</option>
            </select>
          </div>
          <div className="model-toolbar-row">
            <div className="analytics-tabs">
              {RANGES.map((r) => (
                <button
                  key={r.value}
                  type="button"
                  className={`analytics-tab ${range === r.value ? "active" : ""}`}
                  onClick={() => {
                    setRange(r.value);
                    void app.loadModels(sinceDays(r.value));
                  }}
                >
                  {r.label}
                </button>
              ))}
            </div>
            <Button variant="secondary" className="capture-btn" disabled={discovering} onClick={() => void discover()}>
              {discovering ? t(lang, "common.loading") : t(lang, "common.refresh")}
            </Button>
          </div>
        </div>
        {modelsLoading ? (
          <div className="empty">{t(lang, "common.loading")}</div>
        ) : visible.length === 0 ? (
          <div className="empty">{t(lang, "models.empty")}</div>
        ) : (
          <div className="model-list">
            <div className="model-row model-head">
              <span>{t(lang, "models.model")}</span>
              <span>{t(lang, "common.provider")}</span>
              <span>{t(lang, "common.tokens")}</span>
              <span>{t(lang, "common.requests")}</span>
              <span>{t(lang, "common.cost")}</span>
              <span>{t(lang, "common.lastUsed")}</span>
            </div>
            {visible.map((m) => (
              <ModelRow key={m.model} m={m} currency={app.settings.currency} lang={lang} />
            ))}
          </div>
        )}
      </Card>
      <p className="local-usage-note">{t(lang, "models.note")}</p>
    </div>
  );
}

function ModelRow({ m, currency, lang }: { m: ModelStat; currency: string; lang: Lang }) {
  const cost = formatAggregateCost(
    { ...m, currency },
    currency,
    undefined,
    lang,
  );
  return (
    <div
      className="model-row"
      title={cost.sub ? `${cost.note} · ${cost.sub}` : cost.note}
    >
      <span className="model-name" title={m.model}>
        {m.model || "Unknown"}
      </span>
      <span className="model-provider" title={m.provider}>
        {m.provider || "—"}
      </span>
      <span>{formatTokens(m.total_tokens)}</span>
      <span>{m.requests.toLocaleString()}</span>
      <span className={cost.kind !== "value" ? "cost-na" : ""}>{cost.text}</span>
      <span className="model-last" title={m.last_used_at ?? undefined}>
        {m.last_used_at ? formatAgo(m.last_used_at, lang) : "—"}
      </span>
    </div>
  );
}
