import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import type { LimitAccount } from "../../../../../types/ai-usage";
import { cn } from "../../../lib/cn";
import { Button } from "../../Button";
import { formatAgo } from "./ai-usage-format";
import { LimitCard } from "./LimitCard";

type LimitsPanelProps = {
  limits: LimitAccount[];
  fetchedAt: number | null;
  liveLimits: boolean;
  refreshing: boolean;
  onRefresh: () => void;
};

export function LimitsPanel({ limits, fetchedAt, liveLimits, refreshing, onRefresh }: LimitsPanelProps) {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        setNow(Date.now());
      }
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  // Accounts with numbers first, then the ones that only have a status.
  const ordered = [...limits].sort((a, b) => Number(b.windows.length > 0) - Number(a.windows.length > 0));

  return (
    <section id="ai-usage-limits" className="flex flex-col gap-2">
      <header id="ai-usage-limits-header" className="flex items-center gap-2">
        <h2 id="ai-usage-limits-title" className="text-sm font-semibold text-zinc-200">
          Plan limits
        </h2>
        <span id="ai-usage-limits-checked" className="text-xs text-zinc-500">
          {!liveLimits
            ? "Live checks are off"
            : refreshing
              ? "Checking…"
              : fetchedAt != null
                ? `Checked ${formatAgo(fetchedAt, now)}`
                : "Not checked yet"}
        </span>
        <Button
          id="ai-usage-limits-refresh"
          variant="ghost"
          size="xs"
          className="ml-auto"
          disabled={!liveLimits || refreshing}
          onClick={onRefresh}
        >
          <RefreshCw
            id="ai-usage-limits-refresh-icon"
            className={cn("size-3.5", refreshing && "animate-spin")}
            aria-hidden="true"
          />
          Check now
        </Button>
      </header>
      {ordered.length === 0 ? (
        <p id="ai-usage-limits-empty" className="text-sm text-zinc-500">
          Every tool is hidden. Show tools in this module&apos;s settings.
        </p>
      ) : (
        <div id="ai-usage-limits-grid" className="grid grid-cols-1 gap-2 md:grid-cols-2 xl:grid-cols-3">
          {ordered.map((account) => (
            <LimitCard key={account.tool} account={account} now={now} />
          ))}
        </div>
      )}
    </section>
  );
}
