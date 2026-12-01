import { Copy, Square } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { DupesProgress, DupesResult } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import {
  onStorageDupesProgress,
  storageDupesCancel,
  storageDupesResult,
  storageDupesStart,
} from "../../../lib/storage-client";
import { Button } from "../../Button";
import { SelectionBar } from "./SelectionBar";
import { formatAge, formatCount, formatDuration, plural, SELECT, type StorageTabProps, useSelection } from "./storage-format";

const MB = 1024 * 1024;
const MIN_SIZES = [
  { value: MB, label: "1 MB or more" },
  { value: 10 * MB, label: "10 MB or more" },
  { value: 100 * MB, label: "100 MB or more" },
];
const PAGE = 100;

export function Duplicates({ drive, revision, permanent, setPermanent, busy, report, removePaths }: StorageTabProps) {
  const [minSize, setMinSize] = useState(MB);
  const [progress, setProgress] = useState<DupesProgress | null>(null);
  const [result, setResult] = useState<DupesResult | null>(null);
  const [pages, setPages] = useState(1);
  const { selected, toggle, replace, clear } = useSelection();

  const load = useCallback(async () => {
    try {
      const status = await storageDupesResult();
      setProgress(status.progress);
      setResult(status.result?.drive === drive ? status.result : null);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }, [drive, report]);

  useEffect(() => {
    void load();
  }, [load, revision]);

  useEffect(() => {
    const stop = onStorageDupesProgress((next) => {
      setProgress(next);
      if (!next.running) {
        if (next.error) {
          report(next.error, true);
        }
        void load();
      }
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [load, report]);

  async function start() {
    try {
      clear();
      setPages(1);
      setProgress(await storageDupesStart(drive, minSize));
      setResult(null);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  function keep(which: "newest" | "oldest") {
    const picks: string[] = [];
    for (const group of result?.groups ?? []) {
      const sorted = [...group.files].sort((left, right) =>
        which === "newest" ? right.modified - left.modified : left.modified - right.modified,
      );
      picks.push(...sorted.slice(1).map((file) => file.path));
    }
    replace(picks);
  }

  const running = Boolean(progress?.running);
  const groups = result?.groups ?? [];
  const shownGroups = groups.slice(0, pages * PAGE);

  const { chosenBytes, chosenCount, wholeGroups } = useMemo(() => {
    let bytes = 0;
    let count = 0;
    let whole = 0;
    for (const group of groups) {
      const picked = group.files.filter((file) => selected.has(file.path)).length;
      bytes += picked * group.size;
      count += picked;
      if (picked > 0 && picked === group.files.length) {
        whole += 1;
      }
    }
    return { chosenBytes: bytes, chosenCount: count, wholeGroups: whole };
  }, [groups, selected]);

  const percent =
    progress && progress.running
      ? progress.stage === "full" && progress.bytesTotal > 0
        ? (progress.bytesDone / progress.bytesTotal) * 100
        : progress.total > 0
          ? (progress.done / progress.total) * 100
          : 0
      : 0;

  return (
    <div id="storage-dupes" className="flex min-h-0 flex-1 flex-col">
      <div id="storage-dupes-content" className="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
        <p id="storage-dupes-summary" className="text-sm text-zinc-400">
          Files are matched by their contents, not their names. Only files with the same size are compared, then the
          start and end of each, and only real matches are read in full. Hard links to one file are not counted as
          copies, and Windows and Program Files are left out.
        </p>
        <div id="storage-dupes-controls" className="flex flex-wrap items-center gap-2">
          <label id="storage-dupes-size-label" htmlFor="storage-dupes-size" className="text-xs text-zinc-400">
            Compare files of
          </label>
          <select
            id="storage-dupes-size"
            value={minSize}
            disabled={running}
            onChange={(event) => setMinSize(Number(event.target.value))}
            className={SELECT}
          >
            {MIN_SIZES.map((option) => (
              <option id={`storage-dupes-size-${option.value}`} key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          {running ? (
            <Button id="storage-dupes-cancel" variant="outline" size="sm" onClick={() => void storageDupesCancel()}>
              <Square id="storage-dupes-cancel-icon" className="size-3" aria-hidden="true" />
              Stop
            </Button>
          ) : (
            <Button id="storage-dupes-start" variant="primary" size="sm" onClick={() => void start()}>
              <Copy id="storage-dupes-start-icon" className="size-3.5" aria-hidden="true" />
              {result ? "Check again" : "Find duplicates"}
            </Button>
          )}
          {result && !running ? (
            <>
              <Button id="storage-dupes-keep-newest" variant="ghost" size="sm" onClick={() => keep("newest")}>
                Keep the newest copy
              </Button>
              <Button id="storage-dupes-keep-oldest" variant="ghost" size="sm" onClick={() => keep("oldest")}>
                Keep the oldest copy
              </Button>
              <Button id="storage-dupes-clear" variant="ghost" size="sm" onClick={clear}>
                Clear
              </Button>
              <span id="storage-dupes-total" className="ml-auto text-xs text-zinc-400">
                {plural(groups.length, "group")} · {formatBytes(result.wastedBytes)} in extra copies · compared{" "}
                {formatCount(result.filesCompared)} files in {formatDuration(result.durationMs)}
              </span>
            </>
          ) : null}
        </div>
        {running && progress ? (
          <div id="storage-dupes-progress" className="flex flex-col gap-1">
            <span id="storage-dupes-progress-text" className="text-xs text-zinc-300 tabular-nums">
              {progress.stage === "full"
                ? `Reading matching files in full · ${formatBytes(progress.bytesDone)} of ${formatBytes(progress.bytesTotal)}`
                : `Comparing the start and end of each file · ${formatCount(progress.done)} of ${formatCount(progress.total)}`}
            </span>
            <div id="storage-dupes-progress-bar" className="h-1.5 overflow-hidden rounded-full bg-zinc-800">
              <div
                id="storage-dupes-progress-fill"
                className="h-full rounded-full bg-sky-500 transition-[width]"
                style={{ width: `${Math.max(2, percent)}%` }}
              />
            </div>
          </div>
        ) : null}
        {!running && result && groups.length === 0 ? (
          <p id="storage-dupes-none" className="text-sm text-zinc-400">
            No duplicate files of {formatBytes(result.minSize)} or more on {drive}.
          </p>
        ) : null}
        {groups.length > 0 ? (
          <div id="storage-dupes-list" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto">
            {shownGroups.map((group) => {
              const base = `storage-dupes-group-${group.id.slice(0, 12)}`;
              return (
                <section id={base} key={group.id} className="rounded-md border border-zinc-800">
                  <header id={`${base}-head`} className="flex items-center gap-2 border-b border-zinc-800 bg-zinc-900 px-3 py-1.5 text-xs">
                    <span id={`${base}-name`} className="truncate font-medium text-zinc-100">
                      {group.files[0]?.name}
                    </span>
                    <span id={`${base}-detail`} className="text-zinc-400 tabular-nums">
                      {formatCount(group.files.length)} copies of {formatBytes(group.size)}
                    </span>
                    <span id={`${base}-wasted`} className="ml-auto text-amber-300 tabular-nums">
                      {formatBytes(group.wasted)} extra
                    </span>
                  </header>
                  <ul id={`${base}-files`} className="divide-y divide-zinc-800/70">
                    {group.files.map((file, index) => {
                      const row = `${base}-file-${index}`;
                      return (
                        <li id={row} key={file.path} className="flex items-center gap-3 px-3 py-1.5 text-sm hover:bg-zinc-900">
                          <input
                            id={`${row}-checkbox`}
                            type="checkbox"
                            aria-label={`Select ${file.path}`}
                            checked={selected.has(file.path)}
                            onChange={() => toggle(file.path)}
                          />
                          <span id={`${row}-folder`} className="min-w-0 flex-1 truncate text-zinc-300" title={file.path}>
                            {file.folder}
                            <span id={`${row}-sep`} className="text-zinc-600">\</span>
                            <span id={`${row}-name`} className="text-zinc-100">
                              {file.name}
                            </span>
                          </span>
                          <span id={`${row}-modified`} className="w-28 shrink-0 text-xs text-zinc-500">
                            {formatAge(file.modified)}
                          </span>
                          <Button
                            id={`${row}-reveal`}
                            variant="ghost"
                            size="xs"
                            onClick={() => void revealPath(file.path).catch((caught) => report(messageOf(caught), true))}
                          >
                            Show
                          </Button>
                        </li>
                      );
                    })}
                  </ul>
                </section>
              );
            })}
            {groups.length > shownGroups.length ? (
              <Button id="storage-dupes-more" variant="outline" size="sm" className="self-center" onClick={() => setPages(pages + 1)}>
                Show {Math.min(PAGE, groups.length - shownGroups.length)} more groups
              </Button>
            ) : null}
          </div>
        ) : null}
      </div>
      <SelectionBar
        id="storage-dupes-selection"
        count={chosenCount}
        bytes={chosenBytes}
        noun="file"
        permanent={permanent}
        onPermanentChange={setPermanent}
        busy={busy}
        warning={wholeGroups > 0 ? `Every copy is selected in ${plural(wholeGroups, "group")}. Leave one copy of each file.` : undefined}
        onRemove={() =>
          void removePaths(
            groups.flatMap((group) => group.files.filter((file) => selected.has(file.path)).map((file) => file.path)),
          ).then((removed) => removed && clear())
        }
      />
    </div>
  );
}
