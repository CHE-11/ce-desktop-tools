import type { UsageTotals as Totals } from "../../../../../types/ai-usage";
import { cacheHitRate, formatCost, formatPercent, formatTokens } from "./ai-usage-format";

type UsageTotalsProps = {
  totals: Totals;
  rangeLabel: string;
};

export function UsageTotals({ totals, rangeLabel }: UsageTotalsProps) {
  const hitRate = cacheHitRate(totals.tokens.input, totals.tokens.cacheRead);
  const tiles = [
    {
      id: "tokens",
      label: `Tokens · ${rangeLabel}`,
      value: formatTokens(totals.tokens.total),
      note: `${formatTokens(totals.tokens.input)} in · ${formatTokens(totals.tokens.output)} out`,
    },
    {
      id: "cost",
      label: "Estimated cost",
      value: formatCost(totals.cost),
      note:
        totals.unpricedTokens > 0
          ? `${formatTokens(totals.unpricedTokens)} tokens have no known price`
          : "At public API prices",
    },
    {
      id: "cache",
      label: "Cache hit rate",
      value: hitRate == null ? "—" : formatPercent(hitRate),
      note: `${formatTokens(totals.tokens.cacheRead)} read · ${formatTokens(totals.tokens.cacheWrite)} written`,
    },
    {
      id: "sessions",
      label: "Sessions",
      value: totals.sessions.toLocaleString(),
      note: `${totals.requests.toLocaleString()} requests · ${totals.activeTools} tool${totals.activeTools === 1 ? "" : "s"}`,
    },
    {
      id: "burn",
      label: "Burn rate",
      value: `${formatTokens(totals.burnRate)}/min`,
      note: `${formatTokens(totals.lastHourTokens)} tokens in the last hour`,
    },
  ];

  return (
    <div id="ai-usage-totals" className="grid grid-cols-2 gap-2 md:grid-cols-3 xl:grid-cols-5">
      {tiles.map((tile) => (
        <div
          id={`ai-usage-total-${tile.id}`}
          key={tile.id}
          className="flex min-w-0 flex-col gap-0.5 rounded-lg border border-zinc-800 bg-zinc-900/60 px-3 py-2"
        >
          <span id={`ai-usage-total-${tile.id}-label`} className="truncate text-xs text-zinc-500">
            {tile.label}
          </span>
          <span id={`ai-usage-total-${tile.id}-value`} className="text-xl font-semibold text-zinc-100 tabular-nums">
            {tile.value}
          </span>
          <span id={`ai-usage-total-${tile.id}-note`} className="truncate text-xs text-zinc-400" title={tile.note}>
            {tile.note}
          </span>
        </div>
      ))}
    </div>
  );
}
