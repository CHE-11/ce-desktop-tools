import { useMemo, useState } from "react";
import type { AiToolId, DailyBucket } from "../../../../../types/ai-usage";
import { cn } from "../../../lib/cn";
import { AI_TOOLS, OTHER_MODEL, formatCost, formatDay, formatTokens, modelColor, slug } from "./ai-usage-format";

export type ChartMetric = "tokens" | "cost";
export type ChartGroup = "tool" | "model";

type Series = { key: string; label: string; color: string };

type UsageChartProps = {
  daily: DailyBucket[];
  dailyModels: string[];
  metric: ChartMetric;
  group: ChartGroup;
  onMetric: (metric: ChartMetric) => void;
  onGroup: (group: ChartGroup) => void;
};

const SLOT = 10;
const GAP = 2;
const HEIGHT = 100;

function segmentValues(bucket: DailyBucket, metric: ChartMetric, group: ChartGroup): Record<string, number> {
  if (group === "tool") {
    return (metric === "tokens" ? bucket.byTool : bucket.byToolCost) as Record<string, number>;
  }
  return metric === "tokens" ? bucket.byModel : bucket.byModelCost;
}

export function UsageChart({ daily, dailyModels, metric, group, onMetric, onGroup }: UsageChartProps) {
  const [hovered, setHovered] = useState<number | null>(null);

  const series: Series[] = useMemo(() => {
    if (group === "tool") {
      const used = new Set<AiToolId>();
      for (const bucket of daily) {
        for (const tool of Object.keys(bucket.byTool) as AiToolId[]) {
          used.add(tool);
        }
      }
      return AI_TOOLS.filter((tool) => used.has(tool.id)).map((tool) => ({
        key: tool.id,
        label: tool.label,
        color: tool.color,
      }));
    }
    const hasOther = daily.some((bucket) => (bucket.byModel[OTHER_MODEL] ?? 0) > 0);
    const names = hasOther ? [...dailyModels, OTHER_MODEL] : dailyModels;
    return names.map((model) => ({ key: model, label: model, color: modelColor(model, dailyModels) }));
  }, [daily, dailyModels, group]);

  const totals = daily.map((bucket) => (metric === "tokens" ? bucket.tokens : bucket.cost));
  const max = Math.max(...totals, 0);
  const format = metric === "tokens" ? formatTokens : formatCost;
  const width = Math.max(daily.length, 1) * SLOT;
  const focus = hovered ?? (daily.length > 0 ? daily.length - 1 : null);
  const focusBucket = focus != null ? daily[focus] : null;
  const focusValues = focusBucket ? segmentValues(focusBucket, metric, group) : {};

  return (
    <section id="ai-usage-chart" className="flex flex-col gap-2 rounded-lg border border-zinc-800 bg-zinc-900/40 p-3">
      <header id="ai-usage-chart-header" className="flex flex-wrap items-center gap-2">
        <h2 id="ai-usage-chart-title" className="text-sm font-semibold text-zinc-200">
          Daily usage
        </h2>
        <Toggle
          id="ai-usage-chart-metric"
          options={[
            { id: "tokens", label: "Tokens" },
            { id: "cost", label: "Cost" },
          ]}
          value={metric}
          onChange={(value) => onMetric(value as ChartMetric)}
        />
        <Toggle
          id="ai-usage-chart-group"
          options={[
            { id: "tool", label: "By tool" },
            { id: "model", label: "By model" },
          ]}
          value={group}
          onChange={(value) => onGroup(value as ChartGroup)}
        />
        {focusBucket ? (
          <span id="ai-usage-chart-focus" className="ml-auto text-xs text-zinc-300 tabular-nums">
            <span id="ai-usage-chart-focus-day" className="text-zinc-500">
              {formatDay(focusBucket.day)}
            </span>{" "}
            {format(metric === "tokens" ? focusBucket.tokens : focusBucket.cost)}
          </span>
        ) : null}
      </header>

      {max <= 0 ? (
        <p id="ai-usage-chart-empty" className="py-10 text-center text-sm text-zinc-500">
          No usage in this range.
        </p>
      ) : (
        <div id="ai-usage-chart-plot" className="flex gap-2">
          <div
            id="ai-usage-chart-axis"
            className="flex w-12 shrink-0 flex-col justify-between text-right text-[11px] text-zinc-500 tabular-nums"
          >
            <span id="ai-usage-chart-axis-max">{format(max)}</span>
            <span id="ai-usage-chart-axis-mid">{format(max / 2)}</span>
            <span id="ai-usage-chart-axis-zero">0</span>
          </div>
          <div id="ai-usage-chart-canvas" className="flex min-w-0 flex-1 flex-col gap-1">
            <svg
              id="ai-usage-chart-svg"
              viewBox={`0 0 ${width} ${HEIGHT}`}
              preserveAspectRatio="none"
              className="h-40 w-full"
              role="img"
              aria-label={`Daily ${metric} by ${group}`}
              onMouseLeave={() => setHovered(null)}
            >
              <line
                id="ai-usage-chart-mid-line"
                x1={0}
                x2={width}
                y1={HEIGHT / 2}
                y2={HEIGHT / 2}
                className="stroke-zinc-800"
                strokeWidth={1}
                vectorEffect="non-scaling-stroke"
              />
              {daily.map((bucket, index) => {
                const values = segmentValues(bucket, metric, group);
                let top = HEIGHT;
                return (
                  <g id={`ai-usage-chart-day-${bucket.day}`} key={bucket.day}>
                    <rect
                      id={`ai-usage-chart-hit-${bucket.day}`}
                      x={index * SLOT}
                      y={0}
                      width={SLOT}
                      height={HEIGHT}
                      className={cn("fill-transparent", hovered === index && "fill-zinc-800/60")}
                      onMouseEnter={() => setHovered(index)}
                    />
                    {series.map((entry) => {
                      const value = values[entry.key] ?? 0;
                      if (value <= 0) {
                        return null;
                      }
                      const height = (value / max) * HEIGHT;
                      top -= height;
                      return (
                        <rect
                          id={`ai-usage-chart-bar-${bucket.day}-${slug(entry.key)}`}
                          key={entry.key}
                          x={index * SLOT + GAP / 2}
                          y={top}
                          width={SLOT - GAP}
                          height={height}
                          fill={entry.color}
                          className="pointer-events-none"
                        />
                      );
                    })}
                  </g>
                );
              })}
            </svg>
            <div id="ai-usage-chart-days" className="flex justify-between text-[11px] text-zinc-500">
              <span id="ai-usage-chart-day-first">{daily.length > 0 ? formatDay(daily[0].day) : ""}</span>
              {daily.length > 2 ? (
                <span id="ai-usage-chart-day-middle">{formatDay(daily[Math.floor(daily.length / 2)].day)}</span>
              ) : null}
              <span id="ai-usage-chart-day-last">{daily.length > 1 ? formatDay(daily[daily.length - 1].day) : ""}</span>
            </div>
          </div>
        </div>
      )}

      {series.length > 0 && max > 0 ? (
        <ul id="ai-usage-chart-legend" className="flex flex-wrap gap-x-3 gap-y-1 text-xs text-zinc-400">
          {series.map((entry) => {
            const id = `ai-usage-chart-legend-${slug(entry.key)}`;
            const value = focusValues[entry.key] ?? 0;
            return (
              <li id={id} key={entry.key} className="flex items-center gap-1.5">
                <span
                  id={`${id}-swatch`}
                  className="size-2 rounded-sm"
                  style={{ backgroundColor: entry.color }}
                  aria-hidden="true"
                />
                <span id={`${id}-label`}>{entry.label}</span>
                {value > 0 ? (
                  <span id={`${id}-value`} className="text-zinc-500 tabular-nums">
                    {format(value)}
                  </span>
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : null}
    </section>
  );
}

type ToggleProps = {
  id: string;
  options: { id: string; label: string }[];
  value: string;
  onChange: (value: string) => void;
};

export function Toggle({ id, options, value, onChange }: ToggleProps) {
  return (
    <div id={id} role="radiogroup" className="inline-flex rounded-md border border-zinc-700 bg-zinc-950 p-0.5">
      {options.map((option) => (
        <button
          id={`${id}-${option.id}`}
          key={option.id}
          type="button"
          role="radio"
          aria-checked={value === option.id}
          onClick={() => onChange(option.id)}
          className={cn(
            "rounded px-2 py-0.5 text-xs transition-colors",
            value === option.id ? "bg-zinc-700 text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
