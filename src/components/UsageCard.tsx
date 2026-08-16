import type { UsageStats } from "../types";
import { formatTokens } from "../services/format";
import { formatAggregateCost } from "../services/costFormat";
import type { RatesMap } from "../services/format";
import { Card, StatLine } from "./ui";
import { normalizeLang, t } from "../i18n";

export function UsageCard({
  title,
  stats,
  showCost = false,
  currency,
  rates,
  lang = "zh",
}: {
  title: string;
  stats: UsageStats;
  showCost?: boolean;
  currency?: string;
  rates?: RatesMap;
  lang?: string;
}) {
  const L = normalizeLang(lang);
  const total = stats.total_tokens;
  const costDisplay = showCost ? formatAggregateCost(stats, currency, rates, L) : null;
  return (
    <Card title={title}>
      <div className="usage-hero">{formatTokens(total)} Tokens</div>
      <div className="usage-grid">
        <StatLine label={t(L, "usage.input")} value={formatTokens(stats.prompt_tokens)} />
        <StatLine label={t(L, "usage.output")} value={formatTokens(stats.completion_tokens)} />
        {stats.prompt_cache_hit_tokens > 0 && (
          <StatLine label={t(L, "usage.cacheHit")} value={formatTokens(stats.prompt_cache_hit_tokens)} />
        )}
        <StatLine label={t(L, "usage.requests")} value={stats.requests.toLocaleString()} />
      </div>
      {showCost && (
        <div className="usage-cost">
          <span>
            {costDisplay?.note}
            {costDisplay?.sub ? ` · ${costDisplay.sub}` : ""}
          </span>
          <strong className={costDisplay && costDisplay.kind !== "value" ? "cost-na" : ""}>
            {costDisplay?.text}
          </strong>
        </div>
      )}
    </Card>
  );
}
