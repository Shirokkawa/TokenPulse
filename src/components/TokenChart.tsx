import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { SeriesPoint } from "../types";
import { formatExact, formatTokens } from "../services/format";
import { Card } from "./ui";
import { normalizeLang, t } from "../i18n";

const RANGES = [
  { label: "1h", mode: "hourly", count: 1 },
  { label: "6h", mode: "hourly", count: 6 },
  { label: "24h", mode: "hourly", count: 24 },
  { label: "7d", mode: "daily", count: 7 },
  { label: "30d", mode: "daily", count: 30 },
] as const;

function ChartTooltip({
  active,
  payload,
  label,
}: {
  active?: boolean;
  payload?: Array<{ value: number; name: string; color: string }>;
  label?: string;
}) {
  if (!active || !payload?.length) return null;
  return (
    <div className="chart-tooltip">
      <div className="chart-tooltip-label">{label}</div>
      {payload.map((p) => (
        <div key={p.name} className="chart-tooltip-row">
          <span className="chart-tooltip-dot" style={{ background: p.color }} />
          <span>{p.name}</span>
          <strong>{formatExact(p.value)}</strong>
        </div>
      ))}
    </div>
  );
}

export function TokenChart({
  series,
  range,
  onRange,
  lang = "zh",
}: {
  series: SeriesPoint[];
  range: { mode: "hourly" | "daily"; count: number };
  onRange: (mode: "hourly" | "daily", count: number) => void;
  lang?: string;
}) {
  const L = normalizeLang(lang);
  const data = series.map((p) => ({
    ...p,
    label: p.label,
  }));
  const max = Math.max(1, ...data.map((d) => d.total_tokens));

  return (
    <Card
      title={t(L, "chart.title")}
      right={
        <div className="chart-ranges">
          {RANGES.map((r) => {
            const active = r.mode === range.mode && r.count === range.count;
            return (
              <button
                key={`${r.mode}-${r.count}`}
                className={`chart-range ${active ? "active" : ""}`}
                onClick={() => onRange(r.mode, r.count)}
              >
                {r.label}
              </button>
            );
          })}
        </div>
      }
    >
      <div className="chart">
        {data.length === 0 ? (
          <div className="chart-empty">{t(L, "chart.empty")}</div>
        ) : (
          <ResponsiveContainer width="100%" height={110}>
            <AreaChart data={data} margin={{ top: 6, right: 4, left: 4, bottom: 0 }}>
              <defs>
                <linearGradient id="tokGrad" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor="var(--accent)" stopOpacity={0.45} />
                  <stop offset="100%" stopColor="var(--accent)" stopOpacity={0.02} />
                </linearGradient>
              </defs>
              <CartesianGrid stroke="var(--border)" strokeDasharray="3 3" vertical={false} />
              <XAxis
                dataKey="label"
                tick={{ fill: "var(--text-dim)", fontSize: 9 }}
                tickLine={false}
                axisLine={false}
                minTickGap={24}
              />
              <YAxis
                tick={{ fill: "var(--text-dim)", fontSize: 9 }}
                tickLine={false}
                axisLine={false}
                width={34}
                tickFormatter={(v: number) => formatTokens(v, 0)}
                domain={[0, max]}
              />
              <Tooltip content={<ChartTooltip />} />
              <Area
                type="monotone"
                dataKey="total_tokens"
                name="Tokens"
                stroke="var(--accent)"
                strokeWidth={2}
                fill="url(#tokGrad)"
                dot={false}
              />
            </AreaChart>
          </ResponsiveContainer>
        )}
      </div>
    </Card>
  );
}
