import { useEffect, useMemo, useState } from "react";
import type { DevJunkItem } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageDevJunk } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { SelectionBar } from "./SelectionBar";
import { CELL, DAY_OPTIONS, formatAge, formatCount, pathId, plural, SELECT, type StorageTabProps, useSelection } from "./storage-format";

export function DevJunk({ drive, revision, permanent, setPermanent, busy, report, removePaths }: StorageTabProps) {
  const [items, setItems] = useState<DevJunkItem[] | null>(null);
  const [kind, setKind] = useState("");
  const [days, setDays] = useState(90);
  const { selected, toggle, replace, clear } = useSelection();

  useEffect(() => {
    let live = true;
    storageDevJunk(drive)
      .then((next) => {
        if (live) {
          setItems(next);
        }
      })
      .catch((caught) => report(messageOf(caught), true));
    return () => {
      live = false;
    };
  }, [drive, revision, report]);

  const kinds = useMemo(() => {
    const totals = new Map<string, { label: string; size: number; count: number }>();
    for (const item of items ?? []) {
      const entry = totals.get(item.kind) ?? { label: item.label, size: 0, count: 0 };
      entry.size += item.size;
      entry.count += 1;
      totals.set(item.kind, entry);
    }
    return [...totals.entries()].sort((left, right) => right[1].size - left[1].size);
  }, [items]);

  const shown = useMemo(() => (items ?? []).filter((item) => !kind || item.kind === kind), [items, kind]);
  const chosen = (items ?? []).filter((item) => selected.has(item.path));
  const chosenBytes = chosen.reduce((sum, item) => sum + item.size, 0);
  const total = shown.reduce((sum, item) => sum + item.size, 0);

  function selectStale() {
    const cutoff = Date.now() / 1000 - days * 86_400;
    replace(shown.filter((item) => item.modified > 0 && item.modified < cutoff).map((item) => item.path));
  }

  if (items === null) {
    return (
      <p id="storage-dev-loading" className="px-4 py-3 text-sm text-zinc-500">
        Looking for build output and package folders.
      </p>
    );
  }

  return (
    <div id="storage-dev" className="flex min-h-0 flex-1 flex-col">
      <div id="storage-dev-content" className="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
        <p id="storage-dev-summary" className="text-sm text-zinc-400">
          Folders that a project rebuilds or downloads again, such as node_modules, Rust target, .NET bin and obj, and
          Python virtual environments. The project folder shows when you last changed anything in it.
        </p>
        <div id="storage-dev-controls" className="flex flex-wrap items-center gap-2">
          <label id="storage-dev-kind-label" htmlFor="storage-dev-kind" className="text-xs text-zinc-400">
            Kind
          </label>
          <select id="storage-dev-kind" value={kind} onChange={(event) => setKind(event.target.value)} className={SELECT}>
            <option id="storage-dev-kind-all" value="">
              Everything ({formatBytes((items ?? []).reduce((sum, item) => sum + item.size, 0))})
            </option>
            {kinds.map(([id, entry]) => (
              <option id={`storage-dev-kind-${id}`} key={id} value={id}>
                {entry.label} ({entry.count}, {formatBytes(entry.size)})
              </option>
            ))}
          </select>
          <span id="storage-dev-stale" className="ml-2 flex items-center gap-1.5 text-xs text-zinc-400">
            <Button id="storage-dev-select-stale" variant="outline" size="sm" onClick={selectStale}>
              Select projects untouched for
            </Button>
            <label id="storage-dev-days-label" htmlFor="storage-dev-days" className="sr-only">
              Days
            </label>
            <select id="storage-dev-days" value={days} onChange={(event) => setDays(Number(event.target.value))} className={SELECT}>
              {DAY_OPTIONS.map((value) => (
                <option id={`storage-dev-days-${value}`} key={value} value={value}>
                  {value} days
                </option>
              ))}
            </select>
          </span>
          <Button id="storage-dev-select-all" variant="ghost" size="sm" onClick={() => replace(shown.map((item) => item.path))}>
            Select all
          </Button>
          <Button id="storage-dev-select-none" variant="ghost" size="sm" onClick={clear}>
            Clear
          </Button>
          <span id="storage-dev-count" className="ml-auto text-xs text-zinc-500">
            {plural(shown.length, "folder")} · {formatBytes(total)}
          </span>
        </div>
        {shown.length === 0 ? (
          <p id="storage-dev-empty" className="text-sm text-zinc-400">
            No build output or package folders over 100 KB on {drive}.
          </p>
        ) : (
          <div id="storage-dev-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
            <table id="storage-dev-table" className="w-full table-fixed text-left text-sm">
              <thead id="storage-dev-table-head" className="sticky top-0 bg-zinc-900 text-xs text-zinc-500">
                <tr id="storage-dev-table-head-row">
                  <th id="storage-dev-head-check" className="w-8 py-1.5 pl-3" />
                  <th id="storage-dev-head-project" className="py-1.5 pr-3 font-medium">
                    Project
                  </th>
                  <th id="storage-dev-head-kind" className="w-44 py-1.5 pr-3 font-medium">
                    Folder
                  </th>
                  <th id="storage-dev-head-size" className="w-24 py-1.5 pr-3 font-medium">
                    Size
                  </th>
                  <th id="storage-dev-head-files" className="w-24 py-1.5 pr-3 font-medium">
                    Files
                  </th>
                  <th id="storage-dev-head-changed" className="w-32 py-1.5 pr-3 font-medium">
                    Project changed
                  </th>
                  <th id="storage-dev-head-actions" className="w-20 py-1.5 pr-3">
                    <span id="storage-dev-head-actions-label" className="sr-only">
                      Actions
                    </span>
                  </th>
                </tr>
              </thead>
              <tbody id="storage-dev-table-body">
                {shown.map((item) => {
                  const base = `storage-dev-row-${pathId(item.path)}`;
                  const stale = item.modified > 0 && Date.now() / 1000 - item.modified > days * 86_400;
                  return (
                    <tr id={base} key={item.path} className="border-t border-zinc-800 hover:bg-zinc-900">
                      <td id={`${base}-check`} className="py-1.5 pl-3">
                        <input
                          id={`${base}-checkbox`}
                          type="checkbox"
                          aria-label={`Select ${item.path}`}
                          checked={selected.has(item.path)}
                          onChange={() => toggle(item.path)}
                        />
                      </td>
                      <td id={`${base}-project`} className={cn(CELL, "text-zinc-100")} title={item.path}>
                        <span id={`${base}-project-name`} className="block truncate">
                          {item.project}
                        </span>
                        <span id={`${base}-project-path`} className="block truncate text-xs text-zinc-500">
                          {item.projectPath}
                        </span>
                      </td>
                      <td id={`${base}-kind`} className={cn(CELL, "text-xs text-zinc-300")}>
                        <span id={`${base}-kind-label`} className="rounded bg-zinc-800 px-1.5 py-0.5">
                          {item.label}
                        </span>
                      </td>
                      <td id={`${base}-size`} className={cn(CELL, "text-zinc-200 tabular-nums")}>
                        {formatBytes(item.size)}
                      </td>
                      <td id={`${base}-files`} className={cn(CELL, "text-xs text-zinc-400 tabular-nums")}>
                        {formatCount(item.files)}
                      </td>
                      <td id={`${base}-changed`} className={cn(CELL, "text-xs", stale ? "text-amber-400" : "text-zinc-400")}>
                        {formatAge(item.modified)}
                      </td>
                      <td id={`${base}-actions`} className="py-1 pr-3 text-right">
                        <Button
                          id={`${base}-reveal`}
                          variant="ghost"
                          size="xs"
                          onClick={() => void revealPath(item.path).catch((caught) => report(messageOf(caught), true))}
                        >
                          Show
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
      <SelectionBar
        id="storage-dev-selection"
        count={chosen.length}
        bytes={chosenBytes}
        noun="folder"
        permanent={permanent}
        onPermanentChange={setPermanent}
        busy={busy}
        hint="Run the project's install or build command to bring a folder back."
        onRemove={() => void removePaths(chosen.map((item) => item.path)).then((removed) => removed && clear())}
      />
    </div>
  );
}
