import type { UsageStats } from "../types";
import { formatTokens } from "../services/format";
import { formatAggregateCost } from "../services/costFormat";
import type { RatesMap } from "../services/format";
import { Card, StatLine } from "./ui";

export function UsageCard({
  title,
  stats,
  showCost = false,
  currency,
  rates,
}: {
  title: string;
  stats: UsageStats;
  showCost?: boolean;
  currency?: string;
  rates?: RatesMap;
}) {
  const total = stats.total_tokens;
  const costDisplay = showCost ? formatAggregateCost(stats, currency, rates) : null;
  return (
    <Card title={title}>
      <div className="usage-hero">{formatTokens(total)} Tokens</div>
      <div className="usage-grid">
        <StatLine label="输入" value={formatTokens(stats.prompt_tokens)} />
        <StatLine label="输出" value={formatTokens(stats.completion_tokens)} />
        {stats.prompt_cache_hit_tokens > 0 && (
          <StatLine label="缓存命中" value={formatTokens(stats.prompt_cache_hit_tokens)} />
        )}
        <StatLine label="请求数" value={stats.requests.toLocaleString()} />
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
