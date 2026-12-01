import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { InstalledApp } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageApps, storageUninstall } from "../../../lib/storage-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { CELL, plural, SELECT, type StorageTabProps } from "./storage-format";

type Sort = "size" | "name" | "date";

function sizeLabel(app: InstalledApp) {
  if (app.sizeSource === "unknown" || app.size <= 0) {
    return "Unknown";
  }
  return app.sizeSource === "estimated" ? `≈ ${formatBytes(app.size)}` : formatBytes(app.size);
}

export function InstalledApps({ revision, report }: StorageTabProps) {
  const [apps, setApps] = useState<InstalledApp[] | null>(null);
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState<Sort>("size");
  const [loading, setLoading] = useState(false);
  const { armed, confirm } = useConfirm();

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setApps(await storageApps());
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setLoading(false);
    }
  }, [report]);

  useEffect(() => {
    void load();
  }, [load, revision]);

  const shown = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const list = (apps ?? []).filter(
      (app) => !needle || app.name.toLowerCase().includes(needle) || app.publisher.toLowerCase().includes(needle),
    );
    return list.sort((left, right) => {
      if (sort === "name") {
        return left.name.localeCompare(right.name);
      }
      if (sort === "date") {
        return right.installDate.localeCompare(left.installDate);
      }
      return right.size - left.size;
    });
  }, [apps, filter, sort]);

  const total = shown.reduce((sum, app) => sum + Math.max(0, app.size), 0);

  async function uninstall(app: InstalledApp) {
    try {
      const name = await storageUninstall(app.id);
      report(`Started the uninstaller for ${name}. Refresh the list when it finishes.`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  if (apps === null) {
    return (
      <p id="storage-apps-loading" className="px-4 py-3 text-sm text-zinc-500">
        Reading installed apps.
      </p>
    );
  }

  return (
    <div id="storage-apps" className="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
      <p id="storage-apps-summary" className="text-sm text-zinc-400">
        Apps that Windows lists as installed. Sizes marked ≈ are what the installer reported. The others were measured
        from the install folder after a scan of that drive. Uninstall runs the app's own uninstaller.
      </p>
      <div id="storage-apps-controls" className="flex flex-wrap items-center gap-2">
        <label id="storage-apps-filter-label" htmlFor="storage-apps-filter" className="sr-only">
          Filter apps
        </label>
        <input
          id="storage-apps-filter"
          value={filter}
          placeholder="Filter by name or publisher"
          onChange={(event) => setFilter(event.target.value)}
          className="h-7 w-64 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-xs text-zinc-100"
        />
        <label id="storage-apps-sort-label" htmlFor="storage-apps-sort" className="text-xs text-zinc-400">
          Sort by
        </label>
        <select id="storage-apps-sort" value={sort} onChange={(event) => setSort(event.target.value as Sort)} className={SELECT}>
          <option id="storage-apps-sort-size" value="size">
            Size
          </option>
          <option id="storage-apps-sort-name" value="name">
            Name
          </option>
          <option id="storage-apps-sort-date" value="date">
            Install date
          </option>
        </select>
        <Button id="storage-apps-refresh" variant="ghost" size="sm" disabled={loading} onClick={() => void load()}>
          <RefreshCw id="storage-apps-refresh-icon" className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
          Refresh
        </Button>
        <span id="storage-apps-count" className="ml-auto text-xs text-zinc-500">
          {plural(shown.length, "app")} · {formatBytes(total)}
        </span>
      </div>
      {shown.length === 0 ? (
        <p id="storage-apps-empty" className="text-sm text-zinc-400">
          No apps match.
        </p>
      ) : (
        <div id="storage-apps-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="storage-apps-table" className="w-full table-fixed text-left text-sm">
            <thead id="storage-apps-table-head" className="sticky top-0 bg-zinc-900 text-xs text-zinc-500">
              <tr id="storage-apps-table-head-row">
                <th id="storage-apps-head-name" className="py-1.5 pl-3 pr-3 font-medium">
                  App
                </th>
                <th id="storage-apps-head-version" className="w-32 py-1.5 pr-3 font-medium">
                  Version
                </th>
                <th id="storage-apps-head-size" className="w-28 py-1.5 pr-3 font-medium">
                  Size
                </th>
                <th id="storage-apps-head-date" className="w-28 py-1.5 pr-3 font-medium">
                  Installed
                </th>
                <th id="storage-apps-head-actions" className="w-52 py-1.5 pr-3">
                  <span id="storage-apps-head-actions-label" className="sr-only">
                    Actions
                  </span>
                </th>
              </tr>
            </thead>
            <tbody id="storage-apps-table-body">
              {shown.map((app, index) => {
                const base = `storage-apps-row-${index}`;
                const key = `uninstall-${app.id}`;
                return (
                  <tr id={base} key={app.id} className="border-t border-zinc-800 hover:bg-zinc-900">
                    <td id={`${base}-name`} className={cn(CELL, "pl-3")} title={app.installLocation || app.name}>
                      <span id={`${base}-name-text`} className="block truncate text-zinc-100">
                        {app.name}
                      </span>
                      <span id={`${base}-publisher`} className="block truncate text-xs text-zinc-500">
                        {app.publisher || "Unknown publisher"}
                        {app.perMachine ? " · all users" : " · this user"}
                      </span>
                    </td>
                    <td id={`${base}-version`} className={cn(CELL, "text-xs text-zinc-400")}>
                      {app.version}
                    </td>
                    <td
                      id={`${base}-size`}
                      className={cn(CELL, "tabular-nums", app.sizeSource === "unknown" ? "text-zinc-500" : "text-zinc-200")}
                    >
                      {sizeLabel(app)}
                    </td>
                    <td id={`${base}-date`} className={cn(CELL, "text-xs text-zinc-400")}>
                      {app.installDate || "Unknown"}
                    </td>
                    <td id={`${base}-actions`} className="py-1 pr-3 text-right">
                      {app.installLocation ? (
                        <Button
                          id={`${base}-reveal`}
                          variant="ghost"
                          size="xs"
                          onClick={() => void revealPath(app.installLocation).catch((caught) => report(messageOf(caught), true))}
                        >
                          Show folder
                        </Button>
                      ) : null}
                      <Button
                        id={`${base}-uninstall`}
                        variant={armed === key ? "destructive" : "outline"}
                        size="xs"
                        className="ml-1"
                        onClick={() => confirm(key, () => void uninstall(app))}
                      >
                        {armed === key ? "Click again to uninstall" : "Uninstall"}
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
  );
}
