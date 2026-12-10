import { ArrowDown, ArrowUp, Search } from "lucide-react";
import { useMemo, useState } from "react";
import type { SessionUsage } from "../../../../../types/ai-usage";
import { cn } from "../../../lib/cn";
import { formatAgo, formatCost, formatDateTime, formatSpan, formatTokens, slug, toolColor, toolLabel } from "./ai-usage-format";

type SortKey = "lastActive" | "tokens" | "cost" | "duration";

const COLUMNS: { key: SortKey; label: string }[] = [
  { key: "tokens", label: "Tokens" },
  { key: "cost", label: "Cost" },
  { key: "duration", label: "Duration" },
  { key: "lastActive", label: "Last active" },
];

const INPUT =
  "h-7 w-64 rounded-md border border-zinc-700 bg-zinc-950 pr-2 pl-7 text-xs text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400";

function sortValue(session: SessionUsage, key: SortKey) {
  switch (key) {
    case "tokens":
      return session.tokens.total;
    case "cost":
      return session.cost;
    case "duration":
      return session.lastActive - session.startedAt;
    default:
      return session.lastActive;
  }
}

type SessionsTableProps = {
  sessions: SessionUsage[];
  now: number;
};

export function SessionsTable({ sessions, now }: SessionsTableProps) {
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState<SortKey>("lastActive");
  const [descending, setDescending] = useState(true);

  const visible = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const matched = needle
      ? sessions.filter((session) =>
          [session.project, session.path, session.model, session.id, toolLabel(session.tool)].some((value) =>
            value.toLowerCase().includes(needle),
          ),
        )
      : sessions;
    const direction = descending ? -1 : 1;
    return [...matched].sort((a, b) => (sortValue(a, sort) - sortValue(b, sort)) * direction);
  }, [sessions, filter, sort, descending]);

  const chooseSort = (key: SortKey) => {
    if (key === sort) {
      setDescending((current) => !current);
    } else {
      setSort(key);
      setDescending(true);
    }
  };

  return (
    <div id="ai-usage-sessions" className="flex flex-col gap-2">
      <div id="ai-usage-sessions-controls" className="flex items-center gap-2">
        <label id="ai-usage-sessions-filter-label" htmlFor="ai-usage-sessions-filter" className="relative">
          <span id="ai-usage-sessions-filter-text" className="sr-only">
            Filter sessions
          </span>
          <Search
            id="ai-usage-sessions-filter-icon"
            className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="ai-usage-sessions-filter"
            value={filter}
            placeholder="Filter by project, tool, model, or id"
            onChange={(event) => setFilter(event.target.value)}
            className={INPUT}
          />
        </label>
        <span id="ai-usage-sessions-count" className="text-xs text-zinc-500">
          {visible.length} of {sessions.length} sessions
        </span>
      </div>
      {visible.length === 0 ? (
        <p id="ai-usage-sessions-empty" className="py-6 text-center text-sm text-zinc-500">
          {sessions.length === 0 ? "No sessions in this range." : "No session matches the filter."}
        </p>
      ) : (
        <table id="ai-usage-sessions-table" className="w-full table-fixed text-left text-xs">
          <thead id="ai-usage-sessions-head" className="text-zinc-500">
            <tr id="ai-usage-sessions-head-row">
              <th id="ai-usage-sessions-col-session" className="w-[34%] py-1.5 pr-2 font-normal">
                Session
              </th>
              <th id="ai-usage-sessions-col-model" className="w-[18%] py-1.5 pr-2 font-normal">
                Model
              </th>
              {COLUMNS.map((column) => (
                <th id={`ai-usage-sessions-col-${column.key}`} key={column.key} className="py-1.5 pr-2 text-right font-normal">
                  <button
                    id={`ai-usage-sessions-sort-${column.key}`}
                    type="button"
                    onClick={() => chooseSort(column.key)}
                    className={cn(
                      "inline-flex items-center gap-1 hover:text-zinc-200",
                      sort === column.key && "text-zinc-200",
                    )}
                  >
                    {column.label}
                    {sort === column.key ? (
                      descending ? (
                        <ArrowDown id={`ai-usage-sessions-sort-${column.key}-down`} className="size-3" aria-hidden="true" />
                      ) : (
                        <ArrowUp id={`ai-usage-sessions-sort-${column.key}-up`} className="size-3" aria-hidden="true" />
                      )
                    ) : null}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody id="ai-usage-sessions-body" className="divide-y divide-zinc-800/70">
            {visible.map((session) => {
              const id = `ai-usage-session-${session.tool}-${slug(session.id)}`;
              return (
                <tr id={id} key={`${session.tool}:${session.id}`} className="text-zinc-300 hover:bg-zinc-900/60">
                  <td id={`${id}-name`} className="py-1.5 pr-2">
                    <div id={`${id}-name-row`} className="flex min-w-0 items-center gap-2">
                      <span
                        id={`${id}-tool-dot`}
                        className="size-2 shrink-0 rounded-full"
                        style={{ backgroundColor: toolColor(session.tool) }}
                        title={toolLabel(session.tool)}
                        aria-hidden="true"
                      />
                      {session.running ? (
                        <span
                          id={`${id}-running`}
                          className="size-1.5 shrink-0 animate-pulse rounded-full bg-emerald-400"
                          title="Active in the last 10 minutes"
                        />
                      ) : null}
                      <span id={`${id}-project`} className="truncate text-zinc-100" title={session.path || undefined}>
                        {session.project || toolLabel(session.tool)}
                      </span>
                      <span id={`${id}-id`} className="shrink-0 font-mono text-[10px] text-zinc-500" title={session.id}>
                        {session.id.slice(0, 8)}
                      </span>
                    </div>
                  </td>
                  <td id={`${id}-model`} className="truncate py-1.5 pr-2 text-zinc-400" title={session.model}>
                    {session.model}
                  </td>
                  <td id={`${id}-tokens`} className="py-1.5 pr-2 text-right tabular-nums">
                    {formatTokens(session.tokens.total)}
                  </td>
                  <td id={`${id}-cost`} className="py-1.5 pr-2 text-right tabular-nums">
                    {session.priced || session.cost > 0 ? formatCost(session.cost) : "—"}
                  </td>
                  <td id={`${id}-duration`} className="py-1.5 pr-2 text-right tabular-nums">
                    {formatSpan(session.lastActive - session.startedAt)}
                  </td>
                  <td
                    id={`${id}-last`}
                    className="py-1.5 pr-2 text-right text-zinc-400 tabular-nums"
                    title={formatDateTime(session.lastActive)}
                  >
                    {formatAgo(session.lastActive, now)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
