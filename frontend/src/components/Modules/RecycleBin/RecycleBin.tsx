import {
  ArrowDown,
  ArrowUp,
  File,
  Folder,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldX,
  Trash2,
  TriangleAlert,
  X,
} from "lucide-react";
import { useCallback, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import type { RecycleItem, RecycleRestoreResult } from "../../../../../types/recycle-bin";
import type { ShredProgress, ShredResult } from "../../../../../types/shred";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { listRecycleBin, restoreRecycleItems, shredRecycleItems } from "../../../lib/recycle-bin-client";
import { cancelShred, onShredProgress } from "../../../lib/shred-client";
import { DEFAULT_PASSES, PASS_OPTIONS } from "../../../lib/shred-options";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { ShredResultPanel } from "../../ShredResultPanel";
import { formatCount, pathId, plural, SELECT, useSelection } from "../StorageOptimizer/storage-format";
import {
  AGE_OPTIONS,
  DEFAULT_FILTERS,
  DEFAULT_SORT,
  extensionOf,
  filterAndSort,
  FIRST_DIRECTION,
  folderOf,
  formatDeleted,
  KIND_OPTIONS,
  type AgeFilter,
  type KindFilter,
  type RecycleFilters,
  type RecycleSort,
  type SortKey,
} from "./recycle-bin-view";

const ROW_HEIGHT = 44;
const OVERSCAN = 8;
/** Coming back to the window reloads the list, but not more often than this. */
const FOCUS_RELOAD_MS = 2000;
const COLUMNS = "grid grid-cols-[2rem_minmax(0,3fr)_minmax(0,3fr)_5rem_9.5rem_6rem] items-center gap-x-3";

const SORT_COLUMNS: { key: SortKey; label: string; align?: "right" }[] = [
  { key: "name", label: "Name" },
  { key: "location", label: "Original location" },
  { key: "type", label: "Type" },
  { key: "deleted", label: "Deleted" },
  { key: "size", label: "Size", align: "right" },
];

type Action = "shred" | "restore";

export function RecycleBin() {
  const [items, setItems] = useState<RecycleItem[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [loadMs, setLoadMs] = useState<number | null>(null);
  const [driveErrors, setDriveErrors] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [filters, setFilters] = useState<RecycleFilters>(DEFAULT_FILTERS);
  const [sort, setSort] = useState<RecycleSort>(DEFAULT_SORT);
  const [passes, setPasses] = useState<number>(DEFAULT_PASSES);
  const [running, setRunning] = useState<Action | null>(null);
  const [progress, setProgress] = useState<ShredProgress | null>(null);
  const [shredResult, setShredResult] = useState<ShredResult | null>(null);
  const [restoreResult, setRestoreResult] = useState<RecycleRestoreResult | null>(null);
  const { selected, toggle, replace, clear } = useSelection();
  const { armed, confirm } = useConfirm();
  const requestRef = useRef(0);
  const runningRef = useRef<Action | null>(null);
  const lastLoadRef = useRef(0);
  const anchorRef = useRef<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  runningRef.current = running;

  const load = useCallback(async () => {
    const request = ++requestRef.current;
    lastLoadRef.current = Date.now();
    setLoading(true);
    const started = performance.now();
    try {
      const listing = await listRecycleBin();
      if (request === requestRef.current) {
        setItems(listing.items);
        setDriveErrors(listing.errors);
        setLoadMs(Math.round(performance.now() - started));
        setError(null);
      }
    } catch (caught) {
      if (request === requestRef.current) {
        setError(messageOf(caught));
      }
    } finally {
      if (request === requestRef.current) {
        setLoading(false);
        setLoaded(true);
      }
    }
  }, []);

  useEffect(() => {
    void load();
    const onFocus = () => {
      if (!runningRef.current && Date.now() - lastLoadRef.current > FOCUS_RELOAD_MS) {
        void load();
      }
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [load]);

  useEffect(() => {
    const subscription = onShredProgress((next) => {
      if (runningRef.current === "shred") {
        setProgress(next);
      }
    });
    return () => {
      void subscription.then((stop) => stop());
    };
  }, []);

  const query = useDeferredValue(filters.query);
  const shown = useMemo(() => filterAndSort(items, { ...filters, query }, sort), [items, filters, query, sort]);
  const drives = useMemo(() => [...new Set(items.map((item) => item.drive))].sort(), [items]);
  const totalSize = useMemo(() => items.reduce((total, item) => total + item.size, 0), [items]);
  const shownSize = useMemo(() => shown.reduce((total, item) => total + item.size, 0), [shown]);
  const filtered = shown.length !== items.length;

  useEffect(() => {
    if (selected.size === 0) {
      return;
    }
    const visible = new Set(shown.map((item) => item.id));
    if ([...selected].some((id) => !visible.has(id))) {
      replace([...selected].filter((id) => visible.has(id)));
    }
  }, [shown, selected, replace]);

  const chosen = useMemo(() => shown.filter((item) => selected.has(item.id)), [shown, selected]);
  const chosenSize = chosen.reduce((total, item) => total + item.size, 0);
  const allShownSelected = shown.length > 0 && chosen.length === shown.length;

  const select = (item: RecycleItem, index: number, extend: boolean) => {
    const anchorIndex = anchorRef.current ? shown.findIndex((entry) => entry.id === anchorRef.current) : -1;
    if (extend && anchorIndex >= 0) {
      const [from, to] = anchorIndex < index ? [anchorIndex, index] : [index, anchorIndex];
      replace([...selected, ...shown.slice(from, to + 1).map((entry) => entry.id)]);
    } else {
      toggle(item.id);
      anchorRef.current = item.id;
    }
  };

  const toggleAll = () => {
    if (allShownSelected) {
      clear();
    } else {
      replace(shown.map((item) => item.id));
    }
    anchorRef.current = null;
  };

  const sortBy = (key: SortKey) => {
    setSort((current) =>
      current.key === key ? { key, direction: current.direction === "asc" ? "desc" : "asc" } : { key, direction: FIRST_DIRECTION[key] },
    );
  };

  const setFilter = <K extends keyof RecycleFilters>(key: K, value: RecycleFilters[K]) => {
    setFilters((current) => ({ ...current, [key]: value }));
  };

  const dropItems = (ids: string[]) => {
    const gone = new Set(ids);
    setItems((current) => current.filter((item) => !gone.has(item.id)));
    replace([...selected].filter((id) => !gone.has(id)));
  };

  const begin = (action: Action) => {
    requestRef.current += 1;
    setLoading(false);
    setRunning(action);
    runningRef.current = action;
    setProgress(null);
    setShredResult(null);
    setRestoreResult(null);
    setError(null);
  };

  const finish = () => {
    runningRef.current = null;
    setRunning(null);
    setProgress(null);
    lastLoadRef.current = Date.now();
  };

  const shred = async () => {
    if (running || chosen.length === 0) {
      return;
    }
    begin("shred");
    try {
      const done = await shredRecycleItems({ ids: chosen.map((item) => item.id), passes });
      setShredResult(done);
      dropItems(done.removedPaths);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      finish();
    }
  };

  const restore = async () => {
    if (running || chosen.length === 0) {
      return;
    }
    begin("restore");
    try {
      const done = await restoreRecycleItems(chosen.map((item) => item.id));
      setRestoreResult(done);
      dropItems(done.restoredIds);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      finish();
    }
  };

  const isArmed = armed === "shred";
  const percent = progress && progress.bytesTotal > 0 ? Math.min(100, (progress.bytesDone / progress.bytesTotal) * 100) : 0;
  const shredLabel =
    running === "shred" ? "Shredding…" : isArmed ? "Click again to shred forever" : chosen.length > 0 ? `Shred ${plural(chosen.length, "item")}` : "Shred";
  const restoreLabel = running === "restore" ? "Restoring…" : chosen.length > 0 ? `Restore ${plural(chosen.length, "item")}` : "Restore";

  return (
    <section id="recycle-bin-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="recycle-bin-header" className="flex items-center justify-between gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="recycle-bin-heading" className="min-w-0">
          <h1 id="recycle-bin-title" className="text-base font-semibold text-zinc-100">
            Recycle Bin
          </h1>
          <p id="recycle-bin-hint" className="mt-1 text-xs text-zinc-500">
            Read straight from each drive, so it opens fast. Newest first. Restore puts items back where they were. Shred overwrites them so
            they can't be recovered.
          </p>
        </div>
        <div id="recycle-bin-header-actions" className="flex shrink-0 items-center gap-3">
          <span id="recycle-bin-total" className="text-right text-xs tabular-nums text-zinc-400">
            {loaded ? `${plural(items.length, "item")} · ${formatBytes(totalSize)}` : ""}
            {loadMs !== null ? (
              <span id="recycle-bin-load-time" className="block text-zinc-600">
                Read in {formatCount(loadMs)} ms
              </span>
            ) : null}
          </span>
          <Button id="recycle-bin-refresh" variant="outline" disabled={loading || running !== null} onClick={() => void load()} title="Read the Recycle Bin again">
            <RefreshCw id="recycle-bin-refresh-icon" className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
            <span id="recycle-bin-refresh-label">Refresh</span>
          </Button>
        </div>
      </header>

      <div id="recycle-bin-toolbar" className="flex flex-wrap items-center gap-2 border-b border-zinc-800 px-4 py-2">
        <div id="recycle-bin-search" className="relative min-w-56 flex-1">
          <Search id="recycle-bin-search-icon" className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-zinc-500" aria-hidden="true" />
          <input
            id="recycle-bin-search-input"
            ref={searchRef}
            type="search"
            autoFocus
            value={filters.query}
            placeholder="Search names and original locations"
            aria-label="Search the Recycle Bin"
            onChange={(event) => setFilter("query", event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && filters.query) {
                event.preventDefault();
                setFilter("query", "");
              }
            }}
            className="h-8 w-full rounded-md border border-zinc-700 bg-zinc-950 pr-7 pl-7 text-sm text-zinc-100 placeholder:text-zinc-600 focus:border-sky-500 focus:outline-none [&::-webkit-search-cancel-button]:hidden"
          />
          {filters.query ? (
            <button
              id="recycle-bin-search-clear"
              type="button"
              title="Clear search"
              aria-label="Clear search"
              onClick={() => {
                setFilter("query", "");
                searchRef.current?.focus();
              }}
              className="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-0.5 text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200"
            >
              <X id="recycle-bin-search-clear-icon" className="size-3.5" aria-hidden="true" />
            </button>
          ) : null}
        </div>
        <select
          id="recycle-bin-drive"
          aria-label="Drive"
          value={filters.drive}
          onChange={(event) => setFilter("drive", event.target.value)}
          className={cn(SELECT, "h-8 text-sm")}
        >
          <option id="recycle-bin-drive-all" value="">
            All drives
          </option>
          {drives.map((drive) => (
            <option id={`recycle-bin-drive-${drive.charAt(0).toLowerCase()}`} key={drive} value={drive}>
              {drive}
            </option>
          ))}
        </select>
        <select
          id="recycle-bin-kind"
          aria-label="Kind"
          value={filters.kind}
          onChange={(event) => setFilter("kind", event.target.value as KindFilter)}
          className={cn(SELECT, "h-8 text-sm")}
        >
          {KIND_OPTIONS.map((option) => (
            <option id={`recycle-bin-kind-${option.value}`} key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <select
          id="recycle-bin-age"
          aria-label="Deleted"
          value={filters.age}
          onChange={(event) => setFilter("age", event.target.value as AgeFilter)}
          className={cn(SELECT, "h-8 text-sm")}
        >
          {AGE_OPTIONS.map((option) => (
            <option id={`recycle-bin-age-${option.value}`} key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        {filtered ? (
          <span id="recycle-bin-shown" className="text-xs tabular-nums text-zinc-400">
            Showing {formatCount(shown.length)} of {formatCount(items.length)} · {formatBytes(shownSize)}
          </span>
        ) : null}
      </div>

      {error ? (
        <p id="recycle-bin-error" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      {driveErrors.length > 0 ? (
        <p id="recycle-bin-drive-errors" className="border-b border-amber-900/60 bg-amber-950/20 px-4 py-2 text-xs text-amber-300">
          Some drives could not be read: {driveErrors.join("; ")}
        </p>
      ) : null}
      {shredResult ? (
        <ShredResultPanel
          idPrefix="recycle-bin-result"
          result={shredResult}
          cancelledNote="Cancelled. What was not shredded is still in the Recycle Bin."
        />
      ) : null}
      {restoreResult ? <RestorePanel result={restoreResult} /> : null}

      <div id="recycle-bin-table" className="flex min-h-0 flex-1 flex-col">
        <div id="recycle-bin-columns" className={cn(COLUMNS, "border-b border-zinc-800 bg-zinc-900/60 px-4 py-1.5 text-xs text-zinc-400")}>
          <HeaderCheckbox all={allShownSelected} some={chosen.length > 0} disabled={shown.length === 0 || running !== null} onToggle={toggleAll} />
          {SORT_COLUMNS.map((column) => {
            const active = sort.key === column.key;
            const Arrow = sort.direction === "asc" ? ArrowUp : ArrowDown;
            return (
              <div
                id={`recycle-bin-column-${column.key}`}
                key={column.key}
                aria-sort={active ? (sort.direction === "asc" ? "ascending" : "descending") : "none"}
                className={cn("min-w-0", column.align === "right" && "text-right")}
              >
                <button
                  id={`recycle-bin-sort-${column.key}`}
                  type="button"
                  onClick={() => sortBy(column.key)}
                  className={cn(
                    "inline-flex max-w-full items-center gap-1 rounded px-1 py-0.5 hover:bg-zinc-800 hover:text-zinc-100",
                    active && "text-zinc-100",
                  )}
                >
                  <span id={`recycle-bin-sort-${column.key}-label`} className="truncate">
                    {column.label}
                  </span>
                  {active ? <Arrow id={`recycle-bin-sort-${column.key}-arrow`} className="size-3 shrink-0" aria-hidden="true" /> : null}
                </button>
              </div>
            );
          })}
        </div>

        {shown.length === 0 ? (
          <EmptyState
            loaded={loaded}
            filtered={items.length > 0}
            onClearFilters={() => {
              setFilters(DEFAULT_FILTERS);
              searchRef.current?.focus();
            }}
          />
        ) : (
          <VirtualRows
            items={shown}
            selected={selected}
            disabled={running !== null}
            sortKey={sort.key}
            onSelect={select}
            onSelectAll={() => replace(shown.map((item) => item.id))}
          />
        )}
      </div>

      {running === "shred" ? (
        <div id="recycle-bin-progress" className="flex flex-col gap-2 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
          <div id="recycle-bin-progress-row" className="flex items-center gap-3">
            <div id="recycle-bin-progress-track" className="h-2 flex-1 overflow-hidden rounded-full bg-zinc-800">
              <div id="recycle-bin-progress-fill" className="h-full bg-red-500 transition-[width]" style={{ width: `${percent}%` }} />
            </div>
            <span id="recycle-bin-progress-percent" className="w-12 text-right text-xs tabular-nums text-zinc-300">
              {Math.floor(percent)}%
            </span>
            <Button id="recycle-bin-cancel" variant="secondary" size="sm" onClick={() => void cancelShred()}>
              <span id="recycle-bin-cancel-label">Cancel</span>
            </Button>
          </div>
          <p id="recycle-bin-progress-detail" className="truncate text-xs text-zinc-500" title={progress?.path}>
            {progress
              ? `Pass ${Math.max(1, progress.pass)} of ${progress.passes} · ${formatCount(progress.filesDone)} of ${plural(progress.filesTotal, "file")}`
              : "Starting…"}
          </p>
        </div>
      ) : null}

      <div id="recycle-bin-warning" className="flex items-start gap-2 border-t border-amber-900/60 bg-amber-950/30 px-4 py-1.5 text-xs text-amber-200">
        <TriangleAlert id="recycle-bin-warning-icon" className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        <p id="recycle-bin-warning-text">
          Shredding cannot be undone. On SSDs and flash drives old copies may survive in unused cells, and backups, shadow copies, and cloud
          version history are not touched.
        </p>
      </div>

      <div id="recycle-bin-footer" className="flex flex-wrap items-center gap-3 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
        <span id="recycle-bin-summary" className="text-sm text-zinc-200">
          {chosen.length > 0 ? (
            <>
              {plural(chosen.length, "item")} selected ·{" "}
              <span id="recycle-bin-summary-bytes" className="font-medium tabular-nums">
                {formatBytes(chosenSize)}
              </span>
            </>
          ) : (
            <span id="recycle-bin-summary-empty" className="text-zinc-500">
              Select items to restore or shred. Shift-click selects a range.
            </span>
          )}
        </span>
        <div id="recycle-bin-actions" className="ml-auto flex flex-wrap items-center gap-2">
          <div id="recycle-bin-passes" className="flex overflow-hidden rounded-md border border-zinc-700" role="group" aria-label="Overwrite passes">
            {PASS_OPTIONS.map((option) => (
              <button
                id={`recycle-bin-passes-${option.value}`}
                key={option.value}
                type="button"
                title={option.hint}
                aria-pressed={passes === option.value}
                disabled={running !== null}
                onClick={() => setPasses(option.value)}
                className={cn("h-7 px-2.5 text-xs", passes === option.value ? "bg-red-600 text-white" : "bg-zinc-950 text-zinc-300 hover:bg-zinc-800")}
              >
                <span id={`recycle-bin-passes-${option.value}-label`}>{option.label}</span>
              </button>
            ))}
          </div>
          <Button id="recycle-bin-restore" variant="secondary" size="sm" disabled={running !== null || chosen.length === 0} onClick={() => void restore()}>
            <RotateCcw id="recycle-bin-restore-icon" className="size-3.5" aria-hidden="true" />
            <span id="recycle-bin-restore-label">{restoreLabel}</span>
          </Button>
          <Button
            id="recycle-bin-shred"
            variant="destructive"
            size="sm"
            disabled={running !== null || chosen.length === 0}
            onClick={() => confirm("shred", () => void shred())}
            className={cn(isArmed && "ring-2 ring-red-400")}
          >
            <ShieldX id="recycle-bin-shred-icon" className="size-3.5" aria-hidden="true" />
            <span id="recycle-bin-shred-label">{shredLabel}</span>
          </Button>
        </div>
      </div>
    </section>
  );
}

type VirtualRowsProps = {
  items: RecycleItem[];
  selected: Set<string>;
  disabled: boolean;
  sortKey: SortKey;
  onSelect: (item: RecycleItem, index: number, extend: boolean) => void;
  onSelectAll: () => void;
};

/** Only the rows in view are rendered, so a bin with many thousands of items still scrolls smoothly. */
function VirtualRows({ items, selected, disabled, sortKey, onSelect, onSelectAll }: VirtualRowsProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(0);

  useLayoutEffect(() => {
    const element = scrollRef.current;
    if (!element) {
      return;
    }
    setHeight(element.clientHeight);
    const observer = new ResizeObserver(() => setHeight(element.clientHeight));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
    setScrollTop(0);
  }, [sortKey]);

  const first = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const last = Math.min(items.length, Math.ceil((scrollTop + height) / ROW_HEIGHT) + OVERSCAN);
  const rows = items.slice(first, last);

  const click = (item: RecycleItem, index: number) => (event: MouseEvent) => {
    event.stopPropagation();
    if (!disabled) {
      onSelect(item, index, event.shiftKey);
    }
  };

  return (
    <div
      id="recycle-bin-scroll"
      ref={scrollRef}
      tabIndex={0}
      onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
      onKeyDown={(event) => {
        if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a" && !disabled) {
          event.preventDefault();
          onSelectAll();
        }
      }}
      className="min-h-0 flex-1 overflow-y-auto focus:outline-none"
    >
      <div id="recycle-bin-rows" className="relative" style={{ height: items.length * ROW_HEIGHT }}>
        {rows.map((item, offset) => {
          const index = first + offset;
          const key = pathId(item.id);
          const checked = selected.has(item.id);
          const Icon = item.folder ? Folder : File;
          const extension = extensionOf(item);
          return (
            <div
              id={`recycle-bin-item-${key}`}
              key={item.id}
              onClick={click(item, index)}
              aria-selected={checked}
              className={cn(
                COLUMNS,
                "absolute inset-x-0 cursor-default border-b border-zinc-800/80 px-4 select-none",
                checked ? "bg-sky-950/40 hover:bg-sky-950/60" : "hover:bg-zinc-900",
              )}
              style={{ top: index * ROW_HEIGHT, height: ROW_HEIGHT }}
            >
              <input
                id={`recycle-bin-item-${key}-check`}
                type="checkbox"
                checked={checked}
                disabled={disabled}
                aria-label={`Select ${item.name}`}
                onClick={click(item, index)}
                onChange={() => undefined}
                className="size-3.5 accent-sky-500"
              />
              <div id={`recycle-bin-item-${key}-name`} className="flex min-w-0 items-center gap-2" title={item.originalPath}>
                <Icon id={`recycle-bin-item-${key}-icon`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
                <span id={`recycle-bin-item-${key}-name-text`} className="truncate text-sm text-zinc-100">
                  {item.name}
                </span>
              </div>
              <span id={`recycle-bin-item-${key}-location`} className="truncate text-xs text-zinc-500" title={item.originalPath}>
                {folderOf(item.originalPath)}
              </span>
              <span id={`recycle-bin-item-${key}-type`} className="truncate text-xs text-zinc-500">
                {item.folder ? "Folder" : extension ? extension.toUpperCase() : "File"}
              </span>
              <span id={`recycle-bin-item-${key}-deleted`} className="truncate text-xs tabular-nums text-zinc-400" title={new Date(item.deletedAt * 1000).toLocaleString()}>
                {formatDeleted(item.deletedAt)}
              </span>
              <span id={`recycle-bin-item-${key}-size`} className="text-right text-xs tabular-nums text-zinc-400">
                {formatBytes(item.size)}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function HeaderCheckbox({ all, some, disabled, onToggle }: { all: boolean; some: boolean; disabled: boolean; onToggle: () => void }) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current) {
      ref.current.indeterminate = some && !all;
    }
  }, [all, some]);

  return (
    <input
      id="recycle-bin-select-all"
      ref={ref}
      type="checkbox"
      checked={all}
      disabled={disabled}
      aria-label="Select everything shown"
      title="Select everything shown"
      onChange={onToggle}
      className="size-3.5 accent-sky-500"
    />
  );
}

function EmptyState({ loaded, filtered, onClearFilters }: { loaded: boolean; filtered: boolean; onClearFilters: () => void }) {
  return (
    <div id="recycle-bin-empty" className="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-12 text-center">
      <Trash2 id="recycle-bin-empty-icon" className="size-10 text-zinc-700" aria-hidden="true" />
      <p id="recycle-bin-empty-text" className="text-sm text-zinc-400">
        {!loaded ? "Reading Recycle Bin…" : filtered ? "Nothing matches the search and filters." : "The Recycle Bin is empty."}
      </p>
      {loaded && filtered ? (
        <Button id="recycle-bin-empty-clear" variant="ghost" size="sm" onClick={onClearFilters}>
          <span id="recycle-bin-empty-clear-label">Clear search and filters</span>
        </Button>
      ) : null}
    </div>
  );
}

function RestorePanel({ result }: { result: RecycleRestoreResult }) {
  const failed = result.failedCount > 0;
  const parts: string[] = [];
  if (result.restored > 0) {
    parts.push(`Restored ${plural(result.restored, "item")} to where they were.`);
  }
  if (failed) {
    parts.push(`${plural(result.failedCount, "item")} could not be restored.`);
  }

  return (
    <div
      id="recycle-bin-restore-result"
      className={cn(
        "border-b px-4 py-2 text-sm",
        failed ? "border-amber-900/60 bg-amber-950/20 text-amber-200" : "border-emerald-900/60 bg-emerald-950/20 text-emerald-300",
      )}
    >
      <p id="recycle-bin-restore-result-summary">{parts.join(" ") || "Nothing needed restoring."}</p>
      {failed ? (
        <ul id="recycle-bin-restore-result-failures" className="mt-1 max-h-32 overflow-y-auto text-xs text-amber-300/90">
          {result.failed.map((failure, index) => (
            <li id={`recycle-bin-restore-result-failure-${index}`} key={`${failure.path}-${index}`} className="truncate" title={failure.path}>
              {failure.path}: {failure.reason}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
