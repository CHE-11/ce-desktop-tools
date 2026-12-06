import { FolderOpen, KeyRound, RefreshCw, RotateCcw, Search, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { ShellMenuCategory, ShellMenuItem } from "../../../../../types/shell-menu";
import { openUrl, revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { restartExplorer } from "../../../lib/explorer-client";
import { messageOf } from "../../../lib/message";
import { shellMenuList, shellMenuSetEnabled, shellMenuSetExtended, shellOpenRegedit } from "../../../lib/shell-menu-client";
import { storageIsAdmin, storageRelaunchAdmin } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { Switch } from "../../Switch";

type SortKey = "label" | "fileType" | "publisher" | "scope" | "status" | "command";
type CategoryFilter = ShellMenuCategory | "all";

const CATEGORY_LABELS: Record<ShellMenuCategory, string> = {
  common: "Common",
  fileType: "File Types",
  systemAssoc: "System Assoc",
  application: "Applications",
};

const CATEGORY_ORDER: ShellMenuCategory[] = ["common", "fileType", "systemAssoc", "application"];

const INPUT = "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100";
const CELL = "truncate py-1.5 pr-3";

function rowDomId(id: string) {
  let hash = 2166136261;
  for (let i = 0; i < id.length; i += 1) {
    hash ^= id.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return `shell-menu-row-${(hash >>> 0).toString(36)}`;
}

function sortValue(item: ShellMenuItem, key: SortKey): string {
  switch (key) {
    case "label":
      return item.menuText || item.menuName;
    case "fileType":
      return item.fileTypeDescription || item.fileType;
    case "publisher":
      return item.publisher;
    case "scope":
      return item.scope;
    case "status":
      return item.enabled ? "0" : "1";
    case "command":
      return item.command;
  }
}

function compareItems(key: SortKey, left: ShellMenuItem, right: ShellMenuItem) {
  const lv = sortValue(left, key);
  const rv = sortValue(right, key);
  if (!lv !== !rv) {
    return lv ? -1 : 1;
  }
  return (
    lv.localeCompare(rv, undefined, { sensitivity: "base", numeric: true }) ||
    (left.menuText || left.menuName).localeCompare(right.menuText || right.menuName, undefined, { sensitivity: "base" })
  );
}

function Badge({ id, className, title, children }: { id: string; className: string; title?: string; children: string }) {
  return (
    <span id={id} title={title} className={cn("shrink-0 rounded px-1.5 text-[11px] leading-4", className)}>
      {children}
    </span>
  );
}

export function ShellMenuView() {
  const [items, setItems] = useState<ShellMenuItem[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [restartingExplorer, setRestartingExplorer] = useState(false);
  const [isAdmin, setIsAdmin] = useState(true);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState<CategoryFilter>("all");
  const [showMicrosoft, setShowMicrosoft] = useState(false);
  const [showDisabled, setShowDisabled] = useState(true);
  const [shiftOnlyFilter, setShiftOnlyFilter] = useState(false);
  const [sort, setSort] = useState<SortKey>("label");
  const [descending, setDescending] = useState(false);
  const [pending, setPending] = useState<Set<string>>(() => new Set());

  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      setItems(await shellMenuList());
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

  const baseItems = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return items.filter((item) => {
      if (!showMicrosoft && item.isMicrosoft) {
        return false;
      }
      if (!showDisabled && !item.enabled) {
        return false;
      }
      if (shiftOnlyFilter && !item.extended) {
        return false;
      }
      if (!needle) {
        return true;
      }
      return (
        item.menuText.toLowerCase().includes(needle) ||
        item.menuName.toLowerCase().includes(needle) ||
        item.fileType.toLowerCase().includes(needle) ||
        item.fileTypeDescription.toLowerCase().includes(needle) ||
        item.extensions.some((ext) => ext.toLowerCase().includes(needle)) ||
        item.publisher.toLowerCase().includes(needle) ||
        item.command.toLowerCase().includes(needle) ||
        item.registryKey.toLowerCase().includes(needle)
      );
    });
  }, [items, filter, showMicrosoft, showDisabled, shiftOnlyFilter]);

  const categoryCounts = useMemo(() => {
    const counts = new Map<ShellMenuCategory, number>();
    for (const item of baseItems) {
      counts.set(item.category, (counts.get(item.category) ?? 0) + 1);
    }
    return counts;
  }, [baseItems]);

  const visible = useMemo(() => {
    const matching = category === "all" ? baseItems : baseItems.filter((item) => item.category === category);
    const sorted = [...matching].sort((left, right) => compareItems(sort, left, right));
    return descending ? sorted.reverse() : sorted;
  }, [baseItems, category, sort, descending]);

  const hiddenMicrosoftCount = useMemo(() => items.filter((item) => item.isMicrosoft).length, [items]);
  const needsElevation = !isAdmin && visible.some((item) => item.needsAdmin);

  function chooseSort(key: SortKey) {
    if (sort === key) {
      setDescending((current) => !current);
    } else {
      setSort(key);
      setDescending(false);
    }
  }

  function sortButton(key: SortKey, label: string) {
    return (
      <button
        id={`shell-menu-sort-${key}`}
        type="button"
        onClick={() => chooseSort(key)}
        className={cn("hover:text-zinc-200", sort === key && "text-zinc-200")}
      >
        {label}
        {sort === key ? (descending ? " ▴" : " ▾") : ""}
      </button>
    );
  }

  async function toggleEnabled(item: ShellMenuItem, enabled: boolean) {
    setPending((current) => new Set(current).add(item.id));
    setItems((current) => current.map((each) => (each.id === item.id ? { ...each, enabled } : each)));
    try {
      await shellMenuSetEnabled(item.id, enabled);
      report(`"${item.menuText || item.menuName}" for ${item.fileType} is now ${enabled ? "enabled" : "disabled"}.`);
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

  async function toggleExtended(item: ShellMenuItem) {
    const nextExtended = !item.extended;
    setPending((current) => new Set(current).add(item.id));
    setItems((current) => current.map((each) => (each.id === item.id ? { ...each, extended: nextExtended } : each)));
    try {
      await shellMenuSetExtended(item.id, nextExtended);
      report(
        nextExtended
          ? `"${item.menuText || item.menuName}" now appears only when holding Shift + Right-Click.`
          : `"${item.menuText || item.menuName}" now appears in the normal right-click menu.`,
      );
    } catch (caught) {
      setItems((current) =>
        current.map((each) => (each.id === item.id ? { ...each, extended: !nextExtended } : each)),
      );
      report(messageOf(caught), true);
    } finally {
      setPending((current) => {
        const next = new Set(current);
        next.delete(item.id);
        return next;
      });
    }
  }

  async function openRegedit(item: ShellMenuItem) {
    try {
      await shellOpenRegedit(item.registryKey);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function revealExe(item: ShellMenuItem) {
    if (!item.executable) {
      return;
    }
    try {
      await revealPath(item.executable);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function searchWeb(item: ShellMenuItem) {
    const q = `Windows Explorer context menu "${item.menuText || item.menuName}" ${item.fileType}`;
    try {
      await openUrl(`https://duckduckgo.com/?q=${encodeURIComponent(q)}`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function handleRestartExplorer() {
    setRestartingExplorer(true);
    try {
      await restartExplorer();
      report("Windows Explorer restarted.");
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setRestartingExplorer(false);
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
    <section id="shell-menu-view-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="shell-menu-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="shell-menu-header-row" className="flex items-start justify-between gap-3">
          <div id="shell-menu-heading" className="min-w-0">
            <h1 id="shell-menu-title" className="text-base font-semibold text-zinc-100">
              Shell Menu Viewer
            </h1>
            <p id="shell-menu-summary" className="mt-1 text-sm text-zinc-400">
              View, disable, or move static Windows Explorer right-click menu items to Shift+Right-Click without deleting
              registry keys.
            </p>
          </div>
          <div id="shell-menu-header-actions" className="flex shrink-0 items-center gap-2">
            <Button
              id="shell-menu-restart-explorer"
              variant="outline"
              size="sm"
              disabled={restartingExplorer}
              onClick={() => void handleRestartExplorer()}
              title="Restart Windows Explorer so context menu changes take effect immediately"
            >
              <RotateCcw
                id="shell-menu-restart-explorer-icon"
                className={cn("size-3.5", restartingExplorer && "animate-spin")}
                aria-hidden="true"
              />
              Restart Explorer
            </Button>
            <Button id="shell-menu-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void refresh()}>
              <RefreshCw id="shell-menu-refresh-icon" className={cn("size-3.5", busy && "animate-spin")} aria-hidden="true" />
              Refresh
            </Button>
          </div>
        </div>
      </header>

      {message ? (
        <p
          id="shell-menu-message"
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
          id="shell-menu-admin"
          className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <ShieldAlert id="shell-menu-admin-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="shell-menu-admin-text" className="flex-1">
            Machine-wide (HKLM) context menu items require administrator rights to change.
          </span>
          <Button id="shell-menu-admin-restart" variant="outline" size="sm" onClick={() => void elevate()}>
            Restart as administrator
          </Button>
        </div>
      ) : null}

      <div id="shell-menu-body" className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden px-4 py-3">
        <div id="shell-menu-controls" className="flex flex-wrap items-center gap-2">
          <label id="shell-menu-filter-label" htmlFor="shell-menu-filter" className="sr-only">
            Filter context menu entries
          </label>
          <input
            id="shell-menu-filter"
            value={filter}
            placeholder="Filter by label, file type, .ext, publisher, or command"
            onChange={(event) => setFilter(event.target.value)}
            className={cn(INPUT, "w-80")}
          />
          <span id="shell-menu-count" className="text-xs text-zinc-500">
            {loaded
              ? `${visible.length} of ${items.length}${!showMicrosoft && hiddenMicrosoftCount > 0 ? ` (${hiddenMicrosoftCount} Microsoft hidden)` : ""}`
              : "Loading..."}
          </span>
          <label id="shell-menu-microsoft-label" className="ml-auto flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="shell-menu-microsoft"
              type="checkbox"
              checked={showMicrosoft}
              onChange={(event) => setShowMicrosoft(event.target.checked)}
            />
            Show Microsoft
          </label>
          <label id="shell-menu-disabled-label" className="flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="shell-menu-disabled"
              type="checkbox"
              checked={showDisabled}
              onChange={(event) => setShowDisabled(event.target.checked)}
            />
            Show disabled
          </label>
          <label id="shell-menu-shift-label" className="flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="shell-menu-shift"
              type="checkbox"
              checked={shiftOnlyFilter}
              onChange={(event) => setShiftOnlyFilter(event.target.checked)}
            />
            Shift-only
          </label>
        </div>

        <nav id="shell-menu-categories" aria-label="Menu categories" className="flex flex-wrap gap-1">
          <CategoryChip
            id="shell-menu-cat-all"
            label="All"
            count={baseItems.length}
            active={category === "all"}
            onClick={() => setCategory("all")}
          />
          {CATEGORY_ORDER.map((entry) => (
            <CategoryChip
              id={`shell-menu-cat-${entry}`}
              key={entry}
              label={CATEGORY_LABELS[entry]}
              count={categoryCounts.get(entry) ?? 0}
              active={category === entry}
              onClick={() => setCategory(entry)}
            />
          ))}
        </nav>

        <div id="shell-menu-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="shell-menu-table" className="w-full table-fixed text-left text-sm">
            <thead id="shell-menu-table-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
              <tr id="shell-menu-table-head-row">
                <th id="shell-menu-head-toggle" className="w-20 py-1.5 pr-3 pl-3 font-medium">
                  <span id="shell-menu-head-toggle-label" className="sr-only">
                    Enabled
                  </span>
                </th>
                <th
                  id="shell-menu-head-label"
                  className="w-64 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "label" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("label", "Menu Item")}
                </th>
                <th
                  id="shell-menu-head-filetype"
                  className="w-52 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "fileType" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("fileType", "File Type / Target")}
                </th>
                <th
                  id="shell-menu-head-publisher"
                  className="w-40 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "publisher" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("publisher", "Publisher")}
                </th>
                <th
                  id="shell-menu-head-command"
                  className="py-1.5 pr-3 font-medium"
                  aria-sort={sort === "command" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("command", "Command")}
                </th>
                <th id="shell-menu-head-actions" className="w-48 py-1.5 pr-3 text-right font-medium">
                  Actions
                </th>
              </tr>
            </thead>
            <tbody id="shell-menu-table-body" className="divide-y divide-zinc-800/70">
              {visible.length === 0 ? (
                <tr id="shell-menu-empty-row">
                  <td id="shell-menu-empty-cell" colSpan={6} className="py-10 text-center text-sm text-zinc-500">
                    {loaded ? "No context menu items match the current filters." : "Scanning registry context menu keys..."}
                  </td>
                </tr>
              ) : (
                visible.map((item) => {
                  const rowId = rowDomId(item.id);
                  const isBusy = pending.has(item.id);
                  const label = item.menuText || item.menuName;
                  return (
                    <tr
                      id={rowId}
                      key={item.id}
                      className={cn("hover:bg-zinc-900/50", !item.enabled && "opacity-60")}
                    >
                      <td id={`${rowId}-toggle-cell`} className="py-1.5 pr-3 pl-3">
                        <Switch
                          id={`${rowId}-toggle`}
                          label={`Toggle ${label}`}
                          checked={item.enabled}
                          disabled={isBusy}
                          onChange={(enabled) => void toggleEnabled(item, enabled)}
                        />
                      </td>
                      <td id={`${rowId}-label-cell`} className="py-1.5 pr-3">
                        <div id={`${rowId}-label-wrap`} className="flex flex-col gap-0.5">
                          <div id={`${rowId}-label-top`} className="flex items-center gap-1.5">
                            <span id={`${rowId}-label`} className="truncate font-medium text-zinc-100" title={label}>
                              {label}
                            </span>
                            {item.extended ? (
                              <Badge id={`${rowId}-shift-badge`} className="bg-amber-500/15 text-amber-300" title="Only shown on Shift+Right-Click">
                                Shift+Click
                              </Badge>
                            ) : null}
                            {item.fileMissing ? (
                              <Badge id={`${rowId}-missing-badge`} className="bg-red-500/15 text-red-300" title="Target executable not found on disk">
                                Missing
                              </Badge>
                            ) : null}
                          </div>
                          <div id={`${rowId}-sub`} className="flex items-center gap-1.5 text-xs text-zinc-500">
                            <span id={`${rowId}-verb`} className="truncate font-mono">
                              {item.menuName}
                            </span>
                            <Badge
                              id={`${rowId}-scope`}
                              className={item.scope === "machine" ? "bg-zinc-800 text-zinc-400" : "bg-sky-500/15 text-sky-300"}
                            >
                              {item.scope === "machine" ? "HKLM" : "HKCU"}
                            </Badge>
                          </div>
                        </div>
                      </td>
                      <td id={`${rowId}-filetype-cell`} className="py-1.5 pr-3">
                        <div id={`${rowId}-filetype-wrap`} className="flex flex-col gap-0.5">
                          <span
                            id={`${rowId}-filetype-desc`}
                            className="truncate text-zinc-200"
                            title={item.fileTypeDescription || item.fileType}
                          >
                            {item.fileTypeDescription || item.fileType}
                          </span>
                          <span id={`${rowId}-filetype-ext`} className="truncate text-xs text-zinc-500">
                            {item.extensions.length > 0 ? item.extensions.slice(0, 6).join(", ") : item.fileType}
                          </span>
                        </div>
                      </td>
                      <td id={`${rowId}-publisher-cell`} className={cn(CELL, "text-zinc-300")} title={item.publisher || item.description}>
                        {item.publisher || "—"}
                      </td>
                      <td
                        id={`${rowId}-command-cell`}
                        className={cn(CELL, "font-mono text-xs text-zinc-400")}
                        title={item.command}
                      >
                        {item.command || "—"}
                      </td>
                      <td id={`${rowId}-actions-cell`} className="py-1.5 pr-3 text-right">
                        <div id={`${rowId}-actions`} className="flex items-center justify-end gap-1">
                          <Button
                            id={`${rowId}-shift-btn`}
                            variant={item.extended ? "secondary" : "ghost"}
                            size="sm"
                            disabled={isBusy}
                            title={item.extended ? "Make always visible in right-click menu" : "Hide unless Shift is held"}
                            onClick={() => void toggleExtended(item)}
                          >
                            Shift
                          </Button>
                          <Button
                            id={`${rowId}-regedit-btn`}
                            variant="ghost"
                            size="sm"
                            title={`Open ${item.registryKey} in Registry Editor`}
                            onClick={() => void openRegedit(item)}
                          >
                            <KeyRound id={`${rowId}-regedit-icon`} className="size-3.5" aria-hidden="true" />
                          </Button>
                          {item.executable ? (
                            <Button
                              id={`${rowId}-reveal-btn`}
                              variant="ghost"
                              size="sm"
                              title={`Reveal ${item.executable}`}
                              onClick={() => void revealExe(item)}
                            >
                              <FolderOpen id={`${rowId}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                            </Button>
                          ) : null}
                          <Button
                            id={`${rowId}-search-btn`}
                            variant="ghost"
                            size="sm"
                            title="Search web for this context menu entry"
                            onClick={() => void searchWeb(item)}
                          >
                            <Search id={`${rowId}-search-icon`} className="size-3.5" aria-hidden="true" />
                          </Button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>
    </section>
  );
}

function CategoryChip({
  id,
  label,
  count,
  active,
  onClick,
}: {
  id: string;
  label: string;
  count: number;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button
      id={id}
      type="button"
      onClick={onClick}
      className={cn(
        "flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs transition-colors",
        active
          ? "border-sky-600 bg-sky-500/15 font-medium text-sky-200"
          : "border-zinc-800 bg-zinc-900/60 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200",
      )}
    >
      <span id={`${id}-label`}>{label}</span>
      <span id={`${id}-count`} className="tabular-nums opacity-70">
        {count}
      </span>
    </button>
  );
}
