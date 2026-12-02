import { RefreshCw, Search, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { StartupItem, StartupSource } from "../../../../../types/startup-apps";
import { openUrl, revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { processIcons } from "../../../lib/processes-client";
import { startupAppsList, startupAppsRemove, startupAppsSetEnabled } from "../../../lib/startup-apps-client";
import { storageIsAdmin, storageRelaunchAdmin } from "../../../lib/storage-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { Switch } from "../../Switch";

type SortKey = "name" | "publisher" | "source" | "scope" | "status" | "command";
type SourceFilter = StartupSource | "all";

const SOURCE_LABELS: Record<StartupSource, string> = {
  run: "Registry Run",
  runOnce: "Run once",
  startupFolder: "Startup folder",
  scheduledTask: "Scheduled task",
  service: "Service",
  winlogon: "Winlogon",
  activeSetup: "Active Setup",
};

const SOURCE_ORDER: StartupSource[] = [
  "run",
  "startupFolder",
  "scheduledTask",
  "service",
  "runOnce",
  "activeSetup",
  "winlogon",
];

const COLUMNS: { key: SortKey; label: string; className: string }[] = [
  { key: "source", label: "Source", className: "w-44" },
  { key: "scope", label: "Scope", className: "w-20" },
  { key: "status", label: "Status", className: "w-28" },
  { key: "command", label: "Command", className: "" },
];

const INPUT = "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100";
const CELL = "truncate py-1.5 pr-3";

function sortValue(item: StartupItem, key: SortKey): string {
  switch (key) {
    case "name":
      return item.name;
    case "publisher":
      return item.publisher;
    case "source":
      return SOURCE_LABELS[item.source];
    case "scope":
      return item.scope;
    case "status":
      return item.enabled ? "0" : "1";
    case "command":
      return item.command;
  }
}

function compareItems(key: SortKey, left: StartupItem, right: StartupItem) {
  const leftValue = sortValue(left, key);
  const rightValue = sortValue(right, key);
  if (!leftValue !== !rightValue) {
    return leftValue ? -1 : 1;
  }
  return (
    leftValue.localeCompare(rightValue, undefined, { sensitivity: "base", numeric: true }) ||
    left.name.localeCompare(right.name, undefined, { sensitivity: "base" })
  );
}

function searchQuery(item: StartupItem) {
  const file = item.path.split(/[\\/]/).pop() ?? "";
  if (file && file.toLowerCase() !== item.name.toLowerCase()) {
    return `What is ${file} "${item.name}" in Windows startup?`;
  }
  return `What is "${item.name}" in Windows startup?`;
}

function removable(item: StartupItem) {
  return item.fileMissing && item.canToggle;
}

function rowDomId(id: string) {
  let hash = 2166136261;
  for (let index = 0; index < id.length; index += 1) {
    hash ^= id.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return `startup-apps-row-${(hash >>> 0).toString(36)}`;
}

function Badge({ id, className, title, children }: { id: string; className: string; title?: string; children: string }) {
  return (
    <span id={id} title={title} className={cn("shrink-0 rounded px-1.5 text-[11px] leading-4", className)}>
      {children}
    </span>
  );
}

function ItemGlyph({ id, src }: { id: string; src: string | undefined }) {
  if (!src) {
    return <span id={id} className="size-4 shrink-0 rounded-sm bg-zinc-800" aria-hidden="true" />;
  }
  return <img id={id} src={src} alt="" className="size-4 shrink-0" />;
}

export function StartupApps() {
  const [items, setItems] = useState<StartupItem[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [isAdmin, setIsAdmin] = useState(true);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [filter, setFilter] = useState("");
  const [source, setSource] = useState<SourceFilter>("all");
  const [showMicrosoft, setShowMicrosoft] = useState(false);
  const [showDisabled, setShowDisabled] = useState(true);
  const [sort, setSort] = useState<SortKey>("name");
  const [descending, setDescending] = useState(false);
  const [pending, setPending] = useState<Set<string>>(() => new Set());
  const [icons, setIcons] = useState<Map<string, string>>(() => new Map());
  const askedIcons = useRef(new Set<string>());
  const { armed, confirm } = useConfirm();

  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      setItems(await startupAppsList());
      setLoaded(true);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setBusy(false);
    }
  }, [report]);

  useEffect(() => {
    void refresh();
    void storageIsAdmin()
      .then(setIsAdmin)
      .catch(() => setIsAdmin(false));
  }, [refresh]);

  useEffect(() => {
    const missing = [
      ...new Set(
        items.map((item) => item.path).filter((path) => path && !askedIcons.current.has(path.toLowerCase())),
      ),
    ];
    if (missing.length === 0) {
      return;
    }
    for (const path of missing) {
      askedIcons.current.add(path.toLowerCase());
    }
    void processIcons(missing)
      .then((found) => {
        if (found.length === 0) {
          return;
        }
        setIcons((current) => {
          const next = new Map(current);
          for (const entry of found) {
            if (entry.icon) {
              next.set(entry.path.toLowerCase(), entry.icon);
            }
          }
          return next;
        });
      })
      .catch(() => {
        for (const path of missing) {
          askedIcons.current.delete(path.toLowerCase());
        }
      });
  }, [items]);

  const baseItems = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return items.filter((item) => {
      if (!showMicrosoft && item.isMicrosoft) {
        return false;
      }
      if (!showDisabled && !item.enabled) {
        return false;
      }
      if (!needle) {
        return true;
      }
      return (
        item.name.toLowerCase().includes(needle) ||
        item.command.toLowerCase().includes(needle) ||
        item.publisher.toLowerCase().includes(needle) ||
        item.location.toLowerCase().includes(needle)
      );
    });
  }, [items, filter, showMicrosoft, showDisabled]);

  const sourceCounts = useMemo(() => {
    const counts = new Map<StartupSource, number>();
    for (const item of baseItems) {
      counts.set(item.source, (counts.get(item.source) ?? 0) + 1);
    }
    return counts;
  }, [baseItems]);

  const visible = useMemo(() => {
    const matching = source === "all" ? baseItems : baseItems.filter((item) => item.source === source);
    const sorted = [...matching].sort((left, right) => compareItems(sort, left, right));
    return descending ? sorted.reverse() : sorted;
  }, [baseItems, source, sort, descending]);

  const missingVisible = useMemo(() => visible.filter(removable), [visible]);
  const hiddenCount = useMemo(() => items.filter((item) => item.enabled && !item.inTaskManager).length, [items]);
  const needsElevation = !isAdmin && visible.some((item) => item.needsAdmin && item.canToggle);

  function sortButton(key: SortKey, label: string) {
    return (
      <button
        id={`startup-apps-sort-${key}`}
        type="button"
        onClick={() => chooseSort(key)}
        className={cn("hover:text-zinc-200", sort === key && "text-zinc-200")}
      >
        {label}
        {sort === key ? (descending ? " ▴" : " ▾") : ""}
      </button>
    );
  }

  function chooseSort(key: SortKey) {
    if (sort === key) {
      setDescending((current) => !current);
    } else {
      setSort(key);
      setDescending(false);
    }
  }

  async function toggle(item: StartupItem, enabled: boolean) {
    setPending((current) => new Set(current).add(item.id));
    setItems((current) => current.map((each) => (each.id === item.id ? { ...each, enabled } : each)));
    try {
      const note = await startupAppsSetEnabled(item.id, enabled);
      const outcome = `${item.name} will ${enabled ? "start" : "no longer start"} automatically.`;
      report(note ? `${outcome} ${note}` : outcome);
      if (note) {
        setItems((current) =>
          current.map((each) =>
            each.id === item.id ? { ...each, trigger: enabled ? "At startup, after restart" : "Manual, after restart, was automatic" } : each,
          ),
        );
      }
    } catch (caught) {
      setItems((current) => current.map((each) => (each.id === item.id ? { ...each, enabled: !enabled } : each)));
      report(messageOf(caught), true);
    } finally {
      setPending((current) => {
        const next = new Set(current);
        next.delete(item.id);
        return next;
      });
    }
  }

  function requestToggle(item: StartupItem, enabled: boolean) {
    if (item.source === "service" && !enabled) {
      confirm(item.id, () => void toggle(item, false));
      return;
    }
    void toggle(item, enabled);
  }

  async function removeItems(targets: StartupItem[]) {
    const ids = targets.map((item) => item.id);
    setPending((current) => new Set([...current, ...ids]));
    const removed = new Set<string>();
    const failures: string[] = [];
    for (const item of targets) {
      try {
        await startupAppsRemove(item.id);
        removed.add(item.id);
      } catch (caught) {
        failures.push(`${item.name}: ${messageOf(caught)}`);
      }
    }
    setItems((current) => current.filter((item) => !removed.has(item.id)));
    setPending((current) => {
      const next = new Set(current);
      for (const id of ids) {
        next.delete(id);
      }
      return next;
    });
    if (failures.length === 0) {
      report(removed.size === 1 ? `Removed ${targets[0].name}.` : `Removed ${removed.size} entries.`);
    } else {
      const prefix = removed.size > 0 ? `Removed ${removed.size}. ` : "";
      const more = failures.length > 1 ? ` (and ${failures.length - 1} more)` : "";
      report(`${prefix}Couldn't remove ${failures[0]}${more}`, true);
    }
  }

  async function searchWeb(item: StartupItem) {
    try {
      await openUrl(`https://duckduckgo.com/?q=${encodeURIComponent(searchQuery(item))}`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function elevate() {
    try {
      await storageRelaunchAdmin();
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  return (
    <section id="startup-apps-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="startup-apps-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="startup-apps-heading">
          <h1 id="startup-apps-title" className="text-base font-semibold text-zinc-100">
            Startup Apps
          </h1>
          <p id="startup-apps-summary" className="mt-1 text-sm text-zinc-400">
            Everything Windows starts when you sign in or when the computer boots. This includes scheduled tasks,
            services, and run-once commands that Task Manager does not show.
            {loaded && hiddenCount > 0 ? ` ${hiddenCount} enabled entries are not in Task Manager.` : ""}
          </p>
        </div>
      </header>
      {message ? (
        <p
          id="startup-apps-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}
      {needsElevation ? (
        <div
          id="startup-apps-admin"
          className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <ShieldAlert id="startup-apps-admin-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="startup-apps-admin-text" className="flex-1">
            Services, machine-wide entries, and other users' tasks can only be changed as administrator.
          </span>
          <Button id="startup-apps-admin-restart" variant="outline" size="sm" onClick={() => void elevate()}>
            Restart as administrator
          </Button>
        </div>
      ) : null}
      <div id="startup-apps-body" className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden px-4 py-3">
        <div id="startup-apps-controls" className="flex flex-wrap items-center gap-2">
          <label id="startup-apps-filter-label" htmlFor="startup-apps-filter" className="sr-only">
            Filter startup entries
          </label>
          <input
            id="startup-apps-filter"
            value={filter}
            placeholder="Filter by name, publisher, or command"
            onChange={(event) => setFilter(event.target.value)}
            className={cn(INPUT, "w-72")}
          />
          <span id="startup-apps-count" className="text-xs text-zinc-500">
            {loaded ? `${visible.length} of ${items.length}` : "Loading"}
          </span>
          {missingVisible.length > 0 ? (
            <Button
              id="startup-apps-remove-missing"
              variant={armed === "remove-missing" ? "destructive" : "outline"}
              size="sm"
              title="Delete every listed entry whose program file no longer exists."
              onClick={() => confirm("remove-missing", () => void removeItems(missingVisible))}
            >
              {armed === "remove-missing"
                ? `Confirm removing ${missingVisible.length}`
                : `Remove missing (${missingVisible.length})`}
            </Button>
          ) : null}
          <label id="startup-apps-microsoft-label" className="ml-auto flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="startup-apps-microsoft"
              type="checkbox"
              checked={showMicrosoft}
              onChange={(event) => setShowMicrosoft(event.target.checked)}
            />
            Show Microsoft
          </label>
          <label id="startup-apps-disabled-label" className="flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="startup-apps-disabled"
              type="checkbox"
              checked={showDisabled}
              onChange={(event) => setShowDisabled(event.target.checked)}
            />
            Show disabled
          </label>
          <Button id="startup-apps-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void refresh()}>
            <RefreshCw id="startup-apps-refresh-icon" className={cn("size-3.5", busy && "animate-spin")} aria-hidden="true" />
            Refresh
          </Button>
        </div>
        <nav id="startup-apps-sources" aria-label="Startup sources" className="flex flex-wrap gap-1">
          <SourceChip
            id="startup-apps-source-all"
            label="All"
            count={baseItems.length}
            active={source === "all"}
            onClick={() => setSource("all")}
          />
          {SOURCE_ORDER.map((entry) => (
            <SourceChip
              id={`startup-apps-source-${entry}`}
              key={entry}
              label={SOURCE_LABELS[entry]}
              count={sourceCounts.get(entry) ?? 0}
              active={source === entry}
              onClick={() => setSource(entry)}
            />
          ))}
        </nav>
        <div id="startup-apps-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="startup-apps-table" className="w-full table-fixed text-left text-sm">
            <thead id="startup-apps-table-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
              <tr id="startup-apps-table-head-row">
                <th id="startup-apps-head-toggle" className="w-24 py-1.5 pr-3 pl-3 font-medium">
                  <span id="startup-apps-head-toggle-label" className="sr-only">
                    Starts automatically
                  </span>
                </th>
                <th
                  id="startup-apps-head-name"
                  className="w-96 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "name" || sort === "publisher" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("name", "Name")}
                  <span id="startup-apps-head-name-divider" className="px-1 text-zinc-600" aria-hidden="true">
                    /
                  </span>
                  {sortButton("publisher", "Publisher")}
                </th>
                <th id="startup-apps-head-flags" className="w-40 py-1.5 pr-3 font-medium">
                  Flags
                </th>
                {COLUMNS.map((column) => (
                  <th
                    id={`startup-apps-head-${column.key}`}
                    key={column.key}
                    className={cn("py-1.5 pr-3 font-medium", column.className)}
                    aria-sort={sort === column.key ? (descending ? "descending" : "ascending") : "none"}
                  >
                    {sortButton(column.key, column.label)}
                  </th>
                ))}
                <th id="startup-apps-head-actions" className="w-60 py-1.5 pr-3 font-medium">
                  <span id="startup-apps-head-actions-label" className="sr-only">
                    Actions
                  </span>
                </th>
              </tr>
            </thead>
            <tbody id="startup-apps-table-body">
              {visible.map((item) => {
                const base = rowDomId(item.id);
                const isArmed = armed === item.id;
                return (
                  <tr
                    id={base}
                    key={item.id}
                    className={cn("border-t border-zinc-800 hover:bg-zinc-900", !item.enabled && "text-zinc-500")}
                  >
                    <td id={`${base}-toggle`} className="py-1 pr-3 pl-3">
                      {isArmed ? (
                        <Button
                          id={`${base}-confirm`}
                          variant="destructive"
                          size="xs"
                          onClick={() => confirm(item.id, () => void toggle(item, false))}
                        >
                          Confirm
                        </Button>
                      ) : (
                        <span
                          id={`${base}-toggle-hint`}
                          title={
                            item.canToggle
                              ? undefined
                              : "Winlogon entries can't be switched off here. Changing Shell or Userinit can stop Windows from signing in."
                          }
                        >
                          <Switch
                            id={`${base}-switch`}
                            checked={item.enabled}
                            label={`Start ${item.name} automatically`}
                            disabled={!item.canToggle || pending.has(item.id)}
                            onChange={(enabled) => requestToggle(item, enabled)}
                          />
                        </span>
                      )}
                    </td>
                    <td id={`${base}-name`} className={cn(CELL, "text-zinc-100", !item.enabled && "text-zinc-400")}>
                      <span id={`${base}-name-row`} className="flex min-w-0 items-center gap-2">
                        <ItemGlyph id={`${base}-icon`} src={item.path ? icons.get(item.path.toLowerCase()) : undefined} />
                        <span id={`${base}-name-text`} className="flex min-w-0 flex-col">
                          <span id={`${base}-label`} className="truncate" title={item.name}>
                            {item.name}
                          </span>
                          <span
                            id={`${base}-publisher`}
                            className="truncate text-xs text-zinc-500"
                            title={item.publisher || undefined}
                          >
                            {item.publisher || "Unknown publisher"}
                          </span>
                        </span>
                      </span>
                    </td>
                    <td id={`${base}-flags`} className="py-1.5 pr-3 align-middle">
                      <span id={`${base}-badges`} className="flex flex-col items-start gap-1">
                        {!item.inTaskManager ? (
                          <Badge
                            id={`${base}-hidden`}
                            className="bg-sky-950 text-sky-300"
                            title="Task Manager's Startup tab does not list this entry."
                          >
                            Not in Task Manager
                          </Badge>
                        ) : null}
                        {item.fileMissing ? (
                          <Badge
                            id={`${base}-missing`}
                            className="bg-red-950 text-red-300"
                            title={`${item.path} does not exist.`}
                          >
                            File missing
                          </Badge>
                        ) : null}
                        {item.needsAdmin && !isAdmin && item.canToggle ? (
                          <Badge id={`${base}-admin`} className="bg-amber-950 text-amber-300">
                            Needs admin
                          </Badge>
                        ) : null}
                      </span>
                    </td>
                    <td id={`${base}-source`} className={cn(CELL, "text-zinc-300")}>
                      <span id={`${base}-source-label`} className="block truncate" title={item.location}>
                        {SOURCE_LABELS[item.source]}
                      </span>
                      <span id={`${base}-trigger`} className="block truncate text-xs text-zinc-500" title={item.trigger}>
                        {item.trigger}
                      </span>
                    </td>
                    <td id={`${base}-scope`} className={cn(CELL, "text-zinc-400")}>
                      {item.scope === "user" ? "You" : "All users"}
                    </td>
                    <td
                      id={`${base}-status`}
                      className={cn(CELL, item.enabled ? "text-emerald-400" : "text-zinc-500")}
                    >
                      {item.enabled ? "Enabled" : "Disabled"}
                    </td>
                    <td id={`${base}-command`} className={cn(CELL, "font-mono text-xs text-zinc-500")}>
                      <span id={`${base}-command-text`} className="block truncate" title={item.command}>
                        {item.command || "(no program, runs a COM handler)"}
                      </span>
                      <span
                        id={`${base}-location`}
                        className="block truncate font-sans text-[11px] text-zinc-600"
                        title={item.location}
                      >
                        {item.location}
                      </span>
                    </td>
                    <td id={`${base}-actions`} className="py-1 pr-3">
                      <div id={`${base}-actions-row`} className="flex justify-end gap-1">
                        <Button
                          id={`${base}-reveal`}
                          variant="ghost"
                          size="xs"
                          disabled={!item.path || item.fileMissing}
                          onClick={() => void revealPath(item.path).catch((caught) => report(messageOf(caught), true))}
                        >
                          Show file
                        </Button>
                        <Button
                          id={`${base}-search`}
                          variant="ghost"
                          size="xs"
                          title={`Search DuckDuckGo: ${searchQuery(item)}`}
                          onClick={() => void searchWeb(item)}
                        >
                          <Search id={`${base}-search-icon`} className="size-3.5" aria-hidden="true" />
                          Search
                        </Button>
                        {removable(item) ? (
                          <Button
                            id={`${base}-remove`}
                            variant={armed === `remove:${item.id}` ? "destructive" : "outline"}
                            size="xs"
                            disabled={pending.has(item.id)}
                            title="The program is gone. Delete this startup entry."
                            onClick={() => confirm(`remove:${item.id}`, () => void removeItems([item]))}
                          >
                            {armed === `remove:${item.id}` ? "Confirm" : "Remove"}
                          </Button>
                        ) : null}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {loaded && visible.length === 0 ? (
            <p id="startup-apps-empty" className="px-3 py-6 text-center text-sm text-zinc-500">
              {items.length === 0
                ? "No startup entries were found."
                : "Nothing matches. Clear the filter, pick another source, or turn on Show Microsoft."}
            </p>
          ) : null}
        </div>
      </div>
    </section>
  );
}

type SourceChipProps = {
  id: string;
  label: string;
  count: number;
  active: boolean;
  onClick: () => void;
};

function SourceChip({ id, label, count, active, onClick }: SourceChipProps) {
  return (
    <button
      id={id}
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={cn(
        "flex items-center gap-1.5 rounded-md px-2.5 py-1 text-sm",
        active ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:bg-zinc-800",
      )}
    >
      {label}
      <span id={`${id}-count`} className="rounded bg-zinc-900 px-1.5 text-xs text-zinc-500">
        {count}
      </span>
    </button>
  );
}
