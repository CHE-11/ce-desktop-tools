import type { LimitAccount, LimitState, LimitWindow } from "../../../../../types/ai-usage";
import { cn } from "../../../lib/cn";
import { formatAgo, formatPercent, formatSpan, slug, toolColor, usageTone, windowAmount } from "./ai-usage-format";

const STATE_BADGES: Record<LimitState, { label: string; className: string }> = {
  ok: { label: "OK", className: "bg-emerald-500/15 text-emerald-300 ring-emerald-500/30" },
  notSignedIn: { label: "Not signed in", className: "bg-zinc-500/15 text-zinc-300 ring-zinc-500/30" },
  expired: { label: "Sign-in expired", className: "bg-amber-500/15 text-amber-300 ring-amber-500/30" },
  stale: { label: "Stale", className: "bg-amber-500/15 text-amber-300 ring-amber-500/30" },
  error: { label: "Error", className: "bg-red-500/15 text-red-300 ring-red-500/30" },
  unavailable: { label: "No plan limits", className: "bg-zinc-500/15 text-zinc-400 ring-zinc-500/30" },
  off: { label: "Off", className: "bg-zinc-500/15 text-zinc-400 ring-zinc-500/30" },
  checking: { label: "Checking", className: "bg-sky-500/15 text-sky-300 ring-sky-500/30" },
};

type LimitCardProps = {
  account: LimitAccount;
  now: number;
};

export function LimitCard({ account, now }: LimitCardProps) {
  const id = `ai-usage-limit-${account.tool}`;
  const badge = STATE_BADGES[account.state];
  const quiet = account.windows.length === 0;
  return (
    <article
      id={id}
      className={cn(
        "flex min-w-0 flex-col gap-2 rounded-lg border border-zinc-800 bg-zinc-900/60 p-3",
        quiet && "bg-zinc-900/30",
      )}
    >
      <header id={`${id}-header`} className="flex items-center gap-2">
        <span
          id={`${id}-dot`}
          className="size-2.5 shrink-0 rounded-full"
          style={{ backgroundColor: toolColor(account.tool) }}
          aria-hidden="true"
        />
        <h3 id={`${id}-title`} className="truncate text-sm font-medium text-zinc-100">
          {account.label}
        </h3>
        {account.plan ? (
          <span id={`${id}-plan`} className="truncate text-xs text-zinc-400">
            {account.plan}
          </span>
        ) : null}
        <span
          id={`${id}-state`}
          className={cn("ml-auto shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium ring-1", badge.className)}
        >
          {badge.label}
        </span>
      </header>
      {account.windows.map((window) => (
        <LimitBar key={window.id} cardId={id} window={window} now={now} />
      ))}
      {account.message ? (
        <p id={`${id}-message`} className="text-xs text-zinc-400">
          {account.message}
        </p>
      ) : null}
      {account.asOf != null && account.windows.length > 0 ? (
        <p id={`${id}-as-of`} className="text-[11px] text-zinc-500">
          Measured {formatAgo(account.asOf, now)}
        </p>
      ) : null}
    </article>
  );
}

type LimitBarProps = {
  cardId: string;
  window: LimitWindow;
  now: number;
};

function LimitBar({ cardId, window, now }: LimitBarProps) {
  const id = `${cardId}-window-${slug(window.id)}`;
  const percent = window.usedPercent;
  const amount = windowAmount(window);
  const reset = window.resetsAt != null ? window.resetsAt - now : null;
  return (
    <div id={id} className="flex flex-col gap-1">
      <div id={`${id}-labels`} className="flex items-baseline gap-2 text-xs">
        <span id={`${id}-label`} className="truncate text-zinc-300">
          {window.label}
        </span>
        <span id={`${id}-value`} className="ml-auto shrink-0 font-medium text-zinc-100 tabular-nums">
          {percent != null ? `${formatPercent(percent)} used` : (window.detail ?? "—")}
        </span>
      </div>
      {percent != null ? (
        <div
          id={`${id}-track`}
          className="h-1.5 overflow-hidden rounded-full bg-zinc-800"
          role="progressbar"
          aria-label={`${window.label} used`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(percent)}
        >
          <div
            id={`${id}-fill`}
            className={cn("h-full rounded-full transition-[width]", usageTone(percent))}
            style={{ width: `${Math.min(100, Math.max(percent, percent > 0 ? 2 : 0))}%` }}
          />
        </div>
      ) : null}
      <div id={`${id}-notes`} className="flex items-baseline gap-2 text-[11px] text-zinc-500">
        {amount ? <span id={`${id}-amount`}>{amount}</span> : null}
        {percent != null && window.detail ? <span id={`${id}-detail`}>{window.detail}</span> : null}
        {reset != null ? (
          <span
            id={`${id}-reset`}
            className="ml-auto shrink-0 tabular-nums"
            title={new Date(window.resetsAt as number).toLocaleString()}
          >
            {reset > 0 ? `Resets in ${formatSpan(reset)}` : "Reset"}
          </span>
        ) : null}
      </div>
    </div>
  );
}
