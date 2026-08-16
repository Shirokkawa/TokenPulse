import type { UsageStats } from "../types";
import {
  confidenceLabel,
  formatAggregateCost,
  type CostDisplay,
} from "../services/costFormat";
import type { RatesMap } from "../services/format";
import { Card } from "./ui";
import { normalizeLang, t } from "../i18n";

export function CostSummary({
  today,
  month,
  currency,
  rates,
  lang = "zh",
}: {
  today: UsageStats;
  month: UsageStats;
  currency?: string;
  rates?: RatesMap;
  lang?: string;
}) {
  const L = normalizeLang(lang);
  const todayCost = formatAggregateCost(today, currency, rates);
  const monthCost = formatAggregateCost(month, currency, rates);
  return (
    <Card title="费用">
      <div className="cost-grid">
        <CostItem label="今日" display={todayCost} />
        <CostItem label="本月" display={monthCost} />
      </div>
      <p className="cost-note">{t(L, "cost.note")}</p>
    </Card>
  );
}

function CostItem({ label, display }: { label: string; display: CostDisplay }) {
  return (
    <div className="cost-item" title={display.sub ? `${display.note} · ${display.sub}` : display.note}>
      <span className="cost-label">{label}</span>
      <strong className={`cost-value ${display.kind !== "value" ? "cost-na" : ""}`}>
        {display.text}
      </strong>
      <span className={`cost-conf conf-${display.confidence}`}>{confidenceLabel(display.confidence)}</span>
    </div>
  );
}
