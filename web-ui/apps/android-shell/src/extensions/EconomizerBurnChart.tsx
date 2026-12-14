import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { formatCompactTokens, type EconomizerBurnPoint } from "./types.js";

export interface EconomizerBurnChartProps {
  data: EconomizerBurnPoint[];
}

export default function EconomizerBurnChart({ data }: EconomizerBurnChartProps) {
  if (data.length === 0) return null;

  return (
    <div className="h-36 w-full" data-economizer-chart="recharts">
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={data} margin={{ top: 6, right: 6, left: -20, bottom: 0 }}>
          <defs>
            <linearGradient id="acEconEffectiveGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="var(--color-usage-chart-1)" stopOpacity={0.35} />
              <stop offset="95%" stopColor="var(--color-usage-chart-1)" stopOpacity={0.02} />
            </linearGradient>
            <linearGradient id="acEconSavedGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="var(--color-usage-chart-2)" stopOpacity={0.35} />
              <stop offset="95%" stopColor="var(--color-usage-chart-2)" stopOpacity={0.02} />
            </linearGradient>
          </defs>
          <CartesianGrid strokeDasharray="3 3" stroke="var(--color-border)" vertical={false} />
          <XAxis
            dataKey="turn"
            tick={{ fontSize: 10, fill: "var(--color-foreground-subtle)" }}
            tickLine={false}
            axisLine={false}
          />
          <YAxis
            tickFormatter={(v: number) => formatCompactTokens(v)}
            tick={{ fontSize: 10, fill: "var(--color-foreground-subtle)" }}
            tickLine={false}
            axisLine={false}
            width={44}
          />
          <Tooltip
            contentStyle={{
              backgroundColor: "var(--color-tooltip)",
              borderColor: "var(--color-border)",
              color: "var(--color-tooltip-foreground)",
              borderRadius: "8px",
              fontSize: "11px",
              padding: "6px 8px",
            }}
            formatter={(value: unknown, name: unknown) => [
              formatCompactTokens(typeof value === "number" ? value : Number(value) || 0),
              name === "saved" ? "Saved" : "Effective",
            ]}
          />
          <Area
            type="monotone"
            dataKey="effective"
            stroke="var(--color-usage-chart-1)"
            strokeWidth={1.75}
            fill="url(#acEconEffectiveGrad)"
            isAnimationActive={false}
          />
          <Area
            type="monotone"
            dataKey="saved"
            stroke="var(--color-usage-chart-2)"
            strokeWidth={1.75}
            fill="url(#acEconSavedGrad)"
            isAnimationActive={false}
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}
