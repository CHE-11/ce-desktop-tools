import { useEffect, useMemo, useRef, useState } from "react";
import type { FileCategory, FileEntry } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageLargestFiles, storageOldFiles } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { SelectionBar } from "./SelectionBar";
import {
  CATEGORY_COLORS,
  CATEGORY_OPTIONS,
  CELL,
  DAY_OPTIONS,
  formatAge,
  pathId,
  plural,
  SELECT,
  SIZE_OPTIONS,
  type StorageTabProps,
  useSelection,
} from "./storage-format";

type Mode = "largest" | "old";

const ROW_HEIGHT = 34;
const OVERSCAN = 10;
const LIMIT = 2000;

export function LargeFiles({ drive, revision, permanent, setPermanent, busy, report, removePaths }: StorageTabProps) {
  const [mode, setMode] = useState<Mode>("largest");
  const [category, setCategory] = useState<FileCategory | "">("");
  const [minSize, setMinSize] = useState(100 * 1024 * 1024);
  const [days, setDays] = useState(365);
  const [filter, setFilter] = useState("");
  const [files, setFiles] = useState<FileEntry[] | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewHeight, setViewHeight] = useState(600);
  const scroller = useRef<HTMLDivElement>(null);
  const { selected, toggle, replace, clear } = useSelection();

  useEffect(() => {
    let live = true;
    setFiles(null);
    const request =
      mode === "largest"
        ? storageLargestFiles(drive, { limit: LIMIT, minSize, category })
        : storageOldFiles(drive, days, { limit: LIMIT, minSize });
    request
      .then((next) => {
        if (live) {
          setFiles(next);
        }
      })
      .catch((caught) => report(messageOf(caught), true));
    return () => {
      live = false;
    };
  }, [drive, mode, category, minSize, days, revision, report]);

  useEffect(() => {
    const element = scroller.current;
    if (!element) {
      return;
    }
    const observer = new ResizeObserver(([entry]) => setViewHeight(entry.contentRect.height));
    observer.observe(element);
    return () => observer.disconnect();
  }, [files]);

  const shown = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const list = files ?? [];
    const byCategory = mode === "old" && category ? list.filter((file) => file.category === category) : list;
    return needle ? byCategory.filter((file) => file.path.toLowerCase().includes(needle)) : byCategory;
  }, [files, filter, mode, category]);

  const first = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const last = Math.min(shown.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN);
  const visible = shown.slice(first, last);

  const chosen = (files ?? []).filter((file) => selected.has(file.path));
  const chosenBytes = chosen.reduce((sum, file) => sum + file.size, 0);
  const total = shown.reduce((sum, file) => sum + file.size, 0);

  return (
    <div id="storage-large" className="flex min-h-0 flex-1 flex-col">
      <div id="storage-large-content" className="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
        <div id="storage-large-controls" className="flex flex-wrap items-center gap-2">
          <div id="storage-large-mode" role="radiogroup" aria-label="Which files" className="flex rounded-md border border-zinc-700 p-0.5">
            {(
              [
                ["largest", "Largest"],
                ["old", "Not opened lately"],
              ] as const
            ).map(([id, label]) => (
              <button
                id={`storage-large-mode-${id}`}
                key={id}
                type="button"
                role="radio"
                aria-checked={mode === id}
                onClick={() => {
                  setMode(id);
                  clear();
                }}
                className={cn(
                  "rounded px-2 py-0.5 text-xs",
                  mode === id ? "bg-zinc-700 text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
                )}
              >
                {label}
              </button>
            ))}
          </div>
          <label id="storage-large-category-label" htmlFor="storage-large-category" className="sr-only">
            Kind of file
          </label>
          <select
            id="storage-large-category"
            value={category}
            onChange={(event) => setCategory(event.target.value as FileCategory | "")}
            className={SELECT}
          >
            <option id="storage-large-category-all" value="">
              All kinds
            </option>
            {CATEGORY_OPTIONS.map((option) => (
              <option id={`storage-large-category-${option.id}`} key={option.id} value={option.id}>
                {option.label}
              </option>
            ))}
          </select>
          <label id="storage-large-size-label" htmlFor="storage-large-size" className="sr-only">
            Smallest size
          </label>
          <select
            id="storage-large-size"
            value={minSize}
            onChange={(event) => setMinSize(Number(event.target.value))}
            className={SELECT}
          >
            {SIZE_OPTIONS.map((option) => (
              <option id={`storage-large-size-${option.value}`} key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          {mode === "old" ? (
            <>
              <label id="storage-large-days-label" htmlFor="storage-large-days" className="text-xs text-zinc-400">
                Untouched for
              </label>
              <select id="storage-large-days" value={days} onChange={(event) => setDays(Number(event.target.value))} className={SELECT}>
                {DAY_OPTIONS.map((value) => (
                  <option id={`storage-large-days-${value}`} key={value} value={value}>
                    {value >= 365 ? plural(value / 365, "year") : `${value} days`}
                  </option>
                ))}
              </select>
            </>
          ) : null}
          <label id="storage-large-filter-label" htmlFor="storage-large-filter" className="sr-only">
            Filter by path
          </label>
          <input
            id="storage-large-filter"
            value={filter}
            placeholder="Filter by name or folder"
            onChange={(event) => setFilter(event.target.value)}
            className="h-7 w-56 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-xs text-zinc-100"
          />
          <Button id="storage-large-select-all" variant="ghost" size="sm" onClick={() => replace(shown.map((file) => file.path))}>
            Select all
          </Button>
          <Button id="storage-large-select-none" variant="ghost" size="sm" onClick={clear}>
            Clear
          </Button>
          <span id="storage-large-count" className="ml-auto text-xs text-zinc-500">
            {files === null ? "Loading" : `${plural(shown.length, "file")} · ${formatBytes(total)}`}
          </span>
        </div>
        {mode === "old" ? (
          <p id="storage-large-old-note" className="text-xs text-zinc-500">
            Uses the later of when each file was last changed or opened. Files inside Windows and Program Files are left
            out.
          </p>
        ) : null}
        <div
          id="storage-large-table-wrap"
          ref={scroller}
          onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
          className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800"
        >
          <div id="storage-large-head" className="sticky top-0 z-10 flex items-center bg-zinc-900 text-xs text-zinc-500" style={{ height: ROW_HEIGHT }}>
            <span id="storage-large-head-check" className="w-8 shrink-0 pl-3" />
            <span id="storage-large-head-name" className="min-w-0 flex-1 pr-3 font-medium">
              Name
            </span>
            <span id="storage-large-head-size" className="w-24 shrink-0 pr-3 font-medium">
              Size
            </span>
            <span id="storage-large-head-modified" className="w-28 shrink-0 pr-3 font-medium">
              Changed
            </span>
            <span id="storage-large-head-accessed" className="w-28 shrink-0 pr-3 font-medium">
              Opened
            </span>
            <span id="storage-large-head-actions" className="w-16 shrink-0" />
          </div>
          <div id="storage-large-rows" className="relative" style={{ height: shown.length * ROW_HEIGHT }}>
            {visible.map((file, offset) => {
              const index = first + offset;
              const base = `storage-large-row-${pathId(file.path)}`;
              return (
                <div
                  id={base}
                  key={file.path}
                  className="absolute inset-x-0 flex items-center border-t border-zinc-800 text-sm hover:bg-zinc-900"
                  style={{ top: index * ROW_HEIGHT, height: ROW_HEIGHT }}
                >
                  <span id={`${base}-check`} className="w-8 shrink-0 pl-3">
                    <input
                      id={`${base}-checkbox`}
                      type="checkbox"
                      aria-label={`Select ${file.name}`}
                      checked={selected.has(file.path)}
                      onChange={() => toggle(file.path)}
                    />
                  </span>
                  <span id={`${base}-name`} className="flex min-w-0 flex-1 items-center gap-2 pr-3" title={file.path}>
                    <span id={`${base}-dot`} className={cn("size-2 shrink-0 rounded-sm", CATEGORY_COLORS[file.category])} />
                    <span id={`${base}-label`} className="shrink-0 truncate text-zinc-100" style={{ maxWidth: "50%" }}>
                      {file.name}
                    </span>
                    <span id={`${base}-folder`} className="truncate text-xs text-zinc-500">
                      {file.folder}
                    </span>
                  </span>
                  <span id={`${base}-size`} className={cn(CELL, "w-24 shrink-0 text-zinc-200 tabular-nums")}>
                    {formatBytes(file.size)}
                  </span>
                  <span id={`${base}-modified`} className={cn(CELL, "w-28 shrink-0 text-xs text-zinc-400")}>
                    {formatAge(file.modified)}
                  </span>
                  <span id={`${base}-accessed`} className={cn(CELL, "w-28 shrink-0 text-xs text-zinc-400")}>
                    {formatAge(file.accessed)}
                  </span>
                  <span id={`${base}-actions`} className="w-16 shrink-0 pr-2 text-right">
                    <Button
                      id={`${base}-reveal`}
                      variant="ghost"
                      size="xs"
                      onClick={() => void revealPath(file.path).catch((caught) => report(messageOf(caught), true))}
                    >
                      Show
                    </Button>
                  </span>
                </div>
              );
            })}
          </div>
          {files !== null && shown.length === 0 ? (
            <p id="storage-large-empty" className="p-3 text-sm text-zinc-400">
              No files match.
            </p>
          ) : null}
        </div>
      </div>
      <SelectionBar
        id="storage-large-selection"
        count={chosen.length}
        bytes={chosenBytes}
        noun="file"
        permanent={permanent}
        onPermanentChange={setPermanent}
        busy={busy}
        onRemove={() => void removePaths(chosen.map((file) => file.path)).then((removed) => removed && clear())}
      />
    </div>
  );
}
