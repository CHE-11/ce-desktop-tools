import { Copy, FolderOpen, KeyRound, RefreshCw, RotateCcw, Search, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { ShellExItem, ShellExType } from "../../../../../types/shellex";
import { openUrl, revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { restartExplorer } from "../../../lib/explorer-client";
import { messageOf } from "../../../lib/message";
import { shellOpenRegedit } from "../../../lib/shell-menu-client";
import { shellexList, shellexSetEnabled } from "../../../lib/shellex-client";
import { storageIsAdmin, storageRelaunchAdmin } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { Switch } from "../../Switch";

type SortKey = "name" | "type" | "company" | "fileTypes" | "filename" | "status";
type TypeFilter = "all" | "contextMenu" | "propertySheet" | "iconOverlay" | "thumbnailPreview" | "dragDrop" | "namespace" | "other";

const TYPE_LABELS: Record<ShellExType, string> = {
  contextMenu: "Context Menu",
  propertySheet: "Property Sheet",
  iconOverlay: "Icon Overlay",
  dragDrop: "Drag & Drop",
  thumbnail: "Thumbnail",
  preview: "Preview Handler",
  iconHandler: "Icon Handler",
  infoTip: "InfoTip",
  copyHook: "Copy Hook",
  columnHandler: "Column Handler",
  dropHandler: "Drop Handler",
  dataHandler: "Data Handler",
  namespace: "Namespace",
  browserHelper: "Browser Helper",
  shellExecuteHook: "Shell Execute Hook",
  approved: "Approved Extension",
  other: "Other",
};

const TYPE_FILTERS: { id: TypeFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "contextMenu", label: "Context Menu" },
  { id: "propertySheet", label: "Property Sheet" },
  { id: "iconOverlay", label: "Icon Overlay" },
  { id: "thumbnailPreview", label: "Thumbnail & Preview" },
  { id: "dragDrop", label: "Drag & Drop" },
  { id: "namespace", label: "Namespace" },
  { id: "other", label: "Other" },
];

const INPUT = "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100";
const CELL = "truncate py-1.5 pr-3";

function matchesTypeFilter(item: ShellExItem, filter: TypeFilter): boolean {
  if (filter === "all") {
    return true;
  }
  const has = (t: ShellExType) => item.extensionTypes.includes(t);
  switch (filter) {
    case "contextMenu":
      return has("contextMenu");
    case "propertySheet":
      return has("propertySheet");
    case "iconOverlay":
      return has("iconOverlay");
    case "thumbnailPreview":
      return has("thumbnail") || has("preview");
    case "dragDrop":
      return has("dragDrop") || has("dropHandler");
    case "namespace":
      return has("namespace");
    case "other":
      return !(
        has("contextMenu") ||
        has("propertySheet") ||
        has("iconOverlay") ||
        has("thumbnail") ||
        has("preview") ||
        has("dragDrop") ||
        has("dropHandler") ||
        has("namespace")
      );
  }
}

function rowDomId(id: string) {
  let hash = 2166136261;
  for (let i = 0; i < id.length; i += 1) {
    hash ^= id.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return `shellex-row-${(hash >>> 0).toString(36)}`;
}

function fileBasename(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function sortValue(item: ShellExItem, key: SortKey): string {
  switch (key) {
    case "name":
      return item.name || item.clsid;
    case "type":
      return TYPE_LABELS[item.extensionType];
    case "company":
      return item.company || item.productName;
    case "fileTypes":
      return item.fileTypes.join(", ");
    case "filename":
      return fileBasename(item.filename);
    case "status":
      return item.enabled ? "0" : "1";
  }
}

function compareItems(key: SortKey, left: ShellExItem, right: ShellExItem) {
  const lv = sortValue(left, key);
  const rv = sortValue(right, key);
  if (!lv !== !rv) {
    return lv ? -1 : 1;
  }
  return (
    lv.localeCompare(rv, undefined, { sensitivity: "base", numeric: true }) ||
    left.name.localeCompare(right.name, undefined, { sensitivity: "base" })
  );
}

function Badge({ id, className, title, children }: { id: string; className: string; title?: string; children: string }) {
  return (
    <span id={id} title={title} className={cn("shrink-0 rounded px-1.5 text-[11px] leading-4", className)}>
      {children}
    </span>
  );
}

export function ShellExView() {
  const [items, setItems] = useState<ShellExItem[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [restartingExplorer, setRestartingExplorer] = useState(false);
  const [needsExplorerRestart, setNeedsExplorerRestart] = useState(false);
  const [isAdmin, setIsAdmin] = useState(true);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [filter, setFilter] = useState("");
  const [typeFilter, setTypeFilter] = useState<TypeFilter>("all");
  const [showMicrosoft, setShowMicrosoft] = useState(false);
  const [showDisabled, setShowDisabled] = useState(true);
  const [sort, setSort] = useState<SortKey>("name");
  const [descending, setDescending] = useState(false);
  const [pending, setPending] = useState<Set<string>>(() => new Set());
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      setItems(await shellexList());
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
      if (!needle) {
        return true;
      }
      return (
        item.name.toLowerCase().includes(needle) ||
        item.description.toLowerCase().includes(needle) ||
        item.clsid.toLowerCase().includes(needle) ||
        item.company.toLowerCase().includes(needle) ||
        item.productName.toLowerCase().includes(needle) ||
        item.filename.toLowerCase().includes(needle) ||
        item.fileTypes.some((ft) => ft.toLowerCase().includes(needle))
      );
    });
  }, [items, filter, showMicrosoft, showDisabled]);

  const filterCounts = useMemo(() => {
    const counts = new Map<TypeFilter, number>();
    for (const f of TYPE_FILTERS) {
      counts.set(f.id, baseItems.filter((item) => matchesTypeFilter(item, f.id)).length);
    }
    return counts;
  }, [baseItems]);

  const visible = useMemo(() => {
    const matching = baseItems.filter((item) => matchesTypeFilter(item, typeFilter));
    const sorted = [...matching].sort((left, right) => compareItems(sort, left, right));
    return descending ? sorted.reverse() : sorted;
  }, [baseItems, typeFilter, sort, descending]);

  const selected = useMemo(
    () => items.find((item) => item.id === selectedId) ?? visible[0] ?? null,
    [items, selectedId, visible],
  );

  const hiddenMicrosoftCount = useMemo(() => items.filter((item) => item.isMicrosoft).length, [items]);
  const hasMachineBlocked = useMemo(() => items.some((item) => item.needsAdminToEnable), [items]);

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
        id={`shellex-sort-${key}`}
        type="button"
        onClick={() => chooseSort(key)}
        className={cn("hover:text-zinc-200", sort === key && "text-zinc-200")}
      >
        {label}
        {sort === key ? (descending ? " ▴" : " ▾") : ""}
      </button>
    );
  }

  async function toggleEnabled(item: ShellExItem, enabled: boolean) {
    setPending((current) => new Set(current).add(item.id));
    try {
      const nextScope = await shellexSetEnabled(item.clsid, item.bitness, enabled);
      setItems((current) =>
        current.map((each) =>
          each.id === item.id
            ? {
                ...each,
                enabled,
                blockedScope: nextScope,
                needsAdminToEnable: nextScope === "machine" || nextScope === "both",
              }
            : each,
        ),
      );
      setNeedsExplorerRestart(true);
      report(
        enabled
          ? `Unblocked "${item.name}". Restart Explorer to reload it.`
          : `Blocked "${item.name}" (${nextScope === "machine" ? "HKLM" : "HKCU"}). Restart Explorer to apply.`,
      );
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setPending((current) => {
        const next = new Set(current);
        next.delete(item.id);
        return next;
      });
    }
  }

  async function handleRestartExplorer() {
    setRestartingExplorer(true);
    try {
      await restartExplorer();
      setNeedsExplorerRestart(false);
      report("Windows Explorer restarted. Shell extensions reloaded.");
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setRestartingExplorer(false);
    }
  }

  async function copyClsid(clsid: string) {
    try {
      await navigator.clipboard.writeText(clsid);
      report(`Copied ${clsid} to clipboard.`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function openRegedit(item: ShellExItem) {
    try {
      await shellOpenRegedit(item.registryKey);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function revealDll(item: ShellExItem) {
    if (!item.filename) {
      return;
    }
    try {
      await revealPath(item.filename);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function searchWeb(item: ShellExItem) {
    const q = `Windows shell extension "${item.name}" ${item.clsid} ${fileBasename(item.filename)}`;
    try {
      await openUrl(`https://duckduckgo.com/?q=${encodeURIComponent(q)}`);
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
    <section id="shellex-view-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="shellex-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="shellex-header-row" className="flex items-start justify-between gap-3">
          <div id="shellex-heading" className="min-w-0">
            <h1 id="shellex-title" className="text-base font-semibold text-zinc-100">
              ShellExViewer
            </h1>
            <p id="shellex-summary" className="mt-1 text-sm text-zinc-400">
              Inspect registered COM Shell Extensions (context menus, icon overlays, property sheets, previews) and block
              buggy third-party DLLs cleanly.
            </p>
          </div>
          <div id="shellex-header-actions" className="flex shrink-0 items-center gap-2">
            <Button
              id="shellex-restart-explorer"
              variant={needsExplorerRestart ? "primary" : "outline"}
              size="sm"
              disabled={restartingExplorer}
              onClick={() => void handleRestartExplorer()}
              title="Restart Windows Explorer so blocked/unblocked shell extensions take effect"
            >
              <RotateCcw
                id="shellex-restart-explorer-icon"
                className={cn("size-3.5", restartingExplorer && "animate-spin")}
                aria-hidden="true"
              />
              Restart Explorer
            </Button>
            <Button id="shellex-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void refresh()}>
              <RefreshCw id="shellex-refresh-icon" className={cn("size-3.5", busy && "animate-spin")} aria-hidden="true" />
              Refresh
            </Button>
          </div>
        </div>
      </header>

      {message ? (
        <p
          id="shellex-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}

      {needsExplorerRestart ? (
        <div
          id="shellex-restart-banner"
          className="flex items-center justify-between gap-3 border-b border-sky-900/60 bg-sky-950/30 px-4 py-2 text-sm text-sky-200"
        >
          <span id="shellex-restart-banner-text">
            Explorer caches shell extension DLLs in memory. Restart Explorer to apply your changes.
          </span>
          <Button id="shellex-restart-banner-btn" variant="primary" size="sm" disabled={restartingExplorer} onClick={() => void handleRestartExplorer()}>
            Restart Explorer now
          </Button>
        </div>
      ) : null}

      {!isAdmin && hasMachineBlocked ? (
        <div
          id="shellex-admin"
          className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <ShieldAlert id="shellex-admin-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="shellex-admin-text" className="flex-1">
            Blocking runs per-user without admin, but extensions blocked machine-wide in HKLM need administrator rights to
            re-enable.
          </span>
          <Button id="shellex-admin-restart" variant="outline" size="sm" onClick={() => void elevate()}>
            Restart as administrator
          </Button>
        </div>
      ) : null}

      <div id="shellex-body" className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden px-4 py-3">
        <div id="shellex-controls" className="flex flex-wrap items-center gap-2">
          <label id="shellex-filter-label" htmlFor="shellex-filter" className="sr-only">
            Filter shell extensions
          </label>
          <input
            id="shellex-filter"
            value={filter}
            placeholder="Filter by name, CLSID, company, file type, or DLL"
            onChange={(event) => setFilter(event.target.value)}
            className={cn(INPUT, "w-80")}
          />
          <span id="shellex-count" className="text-xs text-zinc-500">
            {loaded
              ? `${visible.length} of ${items.length}${!showMicrosoft && hiddenMicrosoftCount > 0 ? ` (${hiddenMicrosoftCount} Microsoft hidden)` : ""}`
              : "Loading..."}
          </span>
          <label id="shellex-microsoft-label" className="ml-auto flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="shellex-microsoft"
              type="checkbox"
              checked={showMicrosoft}
              onChange={(event) => setShowMicrosoft(event.target.checked)}
            />
            Show Microsoft
          </label>
          <label id="shellex-disabled-label" className="flex items-center gap-1.5 text-sm text-zinc-300">
            <input
              id="shellex-disabled"
              type="checkbox"
              checked={showDisabled}
              onChange={(event) => setShowDisabled(event.target.checked)}
            />
            Show disabled
          </label>
        </div>

        <nav id="shellex-types" aria-label="Extension types" className="flex flex-wrap gap-1">
          {TYPE_FILTERS.map((entry) => {
            const active = typeFilter === entry.id;
            return (
              <button
                id={`shellex-type-${entry.id}`}
                key={entry.id}
                type="button"
                onClick={() => setTypeFilter(entry.id)}
                className={cn(
                  "flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs transition-colors",
                  active
                    ? "border-sky-600 bg-sky-500/15 font-medium text-sky-200"
                    : "border-zinc-800 bg-zinc-900/60 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200",
                )}
              >
                <span id={`shellex-type-${entry.id}-label`}>{entry.label}</span>
                <span id={`shellex-type-${entry.id}-count`} className="tabular-nums opacity-70">
                  {filterCounts.get(entry.id) ?? 0}
                </span>
              </button>
            );
          })}
        </nav>

        <div id="shellex-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="shellex-table" className="w-full table-fixed text-left text-sm">
            <thead id="shellex-table-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
              <tr id="shellex-table-head-row">
                <th id="shellex-head-toggle" className="w-20 py-1.5 pr-3 pl-3 font-medium">
                  <span id="shellex-head-toggle-label" className="sr-only">
                    Enabled
                  </span>
                </th>
                <th
                  id="shellex-head-name"
                  className="w-72 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "name" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("name", "Extension")}
                </th>
                <th
                  id="shellex-head-type"
                  className="w-36 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "type" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("type", "Type")}
                </th>
                <th
                  id="shellex-head-company"
                  className="w-44 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "company" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("company", "Company")}
                </th>
                <th
                  id="shellex-head-filetypes"
                  className="w-44 py-1.5 pr-3 font-medium"
                  aria-sort={sort === "fileTypes" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("fileTypes", "File Types")}
                </th>
                <th
                  id="shellex-head-filename"
                  className="py-1.5 pr-3 font-medium"
                  aria-sort={sort === "filename" ? (descending ? "descending" : "ascending") : "none"}
                >
                  {sortButton("filename", "DLL / Binary")}
                </th>
              </tr>
            </thead>
            <tbody id="shellex-table-body" className="divide-y divide-zinc-800/70">
              {visible.length === 0 ? (
                <tr id="shellex-empty-row">
                  <td id="shellex-empty-cell" colSpan={6} className="py-10 text-center text-sm text-zinc-500">
                    {loaded ? "No shell extensions match the current filters." : "Scanning COM shell extensions..."}
                  </td>
                </tr>
              ) : (
                visible.map((item) => {
                  const rowId = rowDomId(item.id);
                  const isBusy = pending.has(item.id);
                  const isSelected = selected?.id === item.id;
                  const dllName = fileBasename(item.filename);
                  return (
                    <tr
                      id={rowId}
                      key={item.id}
                      onClick={() => setSelectedId(item.id)}
                      className={cn(
                        "cursor-pointer hover:bg-zinc-900/60",
                        isSelected && "bg-zinc-900",
                        !item.enabled && "opacity-65",
                      )}
                    >
                      <td
                        id={`${rowId}-toggle-cell`}
                        className="py-1.5 pr-3 pl-3"
                        onClick={(event) => event.stopPropagation()}
                      >
                        <Switch
                          id={`${rowId}-toggle`}
                          label={`Toggle ${item.name}`}
                          checked={item.enabled}
                          disabled={isBusy}
                          onChange={(enabled) => void toggleEnabled(item, enabled)}
                        />
                      </td>
                      <td id={`${rowId}-name-cell`} className="py-1.5 pr-3">
                        <div id={`${rowId}-name-wrap`} className="flex flex-col gap-0.5">
                          <div id={`${rowId}-name-top`} className="flex items-center gap-1.5">
                            <span id={`${rowId}-name`} className="truncate font-medium text-zinc-100" title={item.name}>
                              {item.name}
                            </span>
                            {!item.isMicrosoft ? (
                              <Badge id={`${rowId}-third-party`} className="bg-violet-500/15 text-violet-300">
                                3rd-party
                              </Badge>
                            ) : null}
                            {item.blockedScope !== "none" ? (
                              <Badge id={`${rowId}-blocked`} className="bg-red-500/15 text-red-300">
                                {item.blockedScope === "machine"
                                  ? "Blocked (Machine)"
                                  : item.blockedScope === "both"
                                    ? "Blocked (Both)"
                                    : "Blocked (User)"}
                              </Badge>
                            ) : null}
                          </div>
                          <div id={`${rowId}-badges`} className="flex flex-wrap items-center gap-1.5 text-xs text-zinc-500">
                            {item.description ? (
                              <span id={`${rowId}-desc`} className="truncate" title={item.description}>
                                {item.description}
                              </span>
                            ) : (
                              <span id={`${rowId}-clsid-mini`} className="truncate font-mono">
                                {item.clsid}
                              </span>
                            )}
                            {item.bitness === "32-bit" ? (
                              <Badge id={`${rowId}-bitness`} className="bg-zinc-800 text-zinc-400">
                                32-bit
                              </Badge>
                            ) : null}
                            {item.overlaySlot != null ? (
                              <Badge
                                id={`${rowId}-overlay`}
                                className={
                                  item.overlaySlot > 15
                                    ? "bg-amber-500/15 text-amber-300"
                                    : "bg-emerald-500/15 text-emerald-300"
                                }
                                title={
                                  item.overlaySlot > 15
                                    ? "Windows only loads the first 15 icon overlay slots alphabetically."
                                    : `Loaded in icon overlay slot #${item.overlaySlot}`
                                }
                              >
                                {item.overlaySlot > 15
                                  ? `Overlay #${item.overlaySlot} (Inactive >15)`
                                  : `Overlay #${item.overlaySlot}`}
                              </Badge>
                            ) : null}
                            {item.fileMissing ? (
                              <Badge id={`${rowId}-missing`} className="bg-red-500/15 text-red-300">
                                Missing
                              </Badge>
                            ) : null}
                          </div>
                        </div>
                      </td>
                      <td id={`${rowId}-type-cell`} className={cn(CELL, "text-zinc-300")}>
                        {TYPE_LABELS[item.extensionType]}
                      </td>
                      <td id={`${rowId}-company-cell`} className={cn(CELL, "text-zinc-300")} title={item.company || item.productName}>
                        {item.company || item.productName || "—"}
                      </td>
                      <td id={`${rowId}-filetypes-cell`} className={cn(CELL, "text-xs text-zinc-400")} title={item.fileTypes.join(", ")}>
                        {item.fileTypes.length > 0 ? item.fileTypes.join(", ") : "—"}
                      </td>
                      <td id={`${rowId}-filename-cell`} className={cn(CELL, "font-mono text-xs text-zinc-400")} title={item.filename}>
                        {dllName || "—"}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        {selected ? (
          <div
            id="shellex-inspector"
            className="flex flex-col gap-2 rounded-md border border-zinc-800 bg-zinc-900/70 px-3.5 py-2.5 text-xs"
          >
            <div id="shellex-inspector-top" className="flex flex-wrap items-center justify-between gap-2">
              <div id="shellex-inspector-title-wrap" className="flex min-w-0 items-center gap-2">
                <span id="shellex-inspector-name" className="truncate text-sm font-medium text-zinc-100">
                  {selected.name}
                </span>
                <span id="shellex-inspector-clsid" className="font-mono text-zinc-400">
                  {selected.clsid}
                </span>
                {selected.version ? (
                  <span id="shellex-inspector-version" className="rounded bg-zinc-800 px-1.5 py-0.5 text-zinc-300">
                    v{selected.version}
                  </span>
                ) : null}
                {selected.threadingModel ? (
                  <span id="shellex-inspector-threading" className="rounded bg-zinc-800 px-1.5 py-0.5 text-zinc-400">
                    {selected.threadingModel}
                  </span>
                ) : null}
              </div>
              <div id="shellex-inspector-actions" className="flex shrink-0 items-center gap-1.5">
                <Button id="shellex-copy-clsid" variant="outline" size="sm" onClick={() => void copyClsid(selected.clsid)}>
                  <Copy id="shellex-copy-clsid-icon" className="size-3.5" aria-hidden="true" />
                  Copy CLSID
                </Button>
                <Button id="shellex-open-regedit" variant="outline" size="sm" onClick={() => void openRegedit(selected)}>
                  <KeyRound id="shellex-open-regedit-icon" className="size-3.5" aria-hidden="true" />
                  Open in Regedit
                </Button>
                {selected.filename ? (
                  <Button id="shellex-reveal-dll" variant="outline" size="sm" onClick={() => void revealDll(selected)}>
                    <FolderOpen id="shellex-reveal-dll-icon" className="size-3.5" aria-hidden="true" />
                    Reveal DLL
                  </Button>
                ) : null}
                <Button id="shellex-search-web" variant="outline" size="sm" onClick={() => void searchWeb(selected)}>
                  <Search id="shellex-search-web-icon" className="size-3.5" aria-hidden="true" />
                  Search Web
                </Button>
              </div>
            </div>
            <div id="shellex-inspector-meta" className="grid grid-cols-1 gap-x-4 gap-y-1 text-zinc-400 md:grid-cols-2">
              <div id="shellex-inspector-dll-row" className="truncate" title={selected.filename}>
                <span id="shellex-inspector-dll-label" className="text-zinc-500">
                  File:{" "}
                </span>
                <span id="shellex-inspector-dll-val" className="font-mono text-zinc-300">
                  {selected.filename || "—"}
                </span>
              </div>
              <div id="shellex-inspector-reg-row" className="truncate" title={selected.registryKey}>
                <span id="shellex-inspector-reg-label" className="text-zinc-500">
                  Registry:{" "}
                </span>
                <span id="shellex-inspector-reg-val" className="font-mono text-zinc-300">
                  {selected.registryKey}
                </span>
              </div>
            </div>
          </div>
        ) : null}
      </div>
    </section>
  );
}
