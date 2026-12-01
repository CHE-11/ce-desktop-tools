import { open } from "@tauri-apps/plugin-dialog";
import { File, Folder, Info, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CleanerItem, CleanerTier } from "../../../../../types/cleaner";
import type { RemoveFailure, RemoveResult } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cleanerMeasure, cleanerScan, cleanerWipe } from "../../../lib/cleaner-client";
import { cn } from "../../../lib/cn";
import { baseName, messageOf, pickedFolderPath } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";

const TIERS: { id: CleanerTier; title: string; note: string }[] = [
  {
    id: "recommended",
    title: "Recommended",
    note: "Caches that apps rebuild. These start selected and are deleted permanently.",
  },
  {
    id: "review",
    title: "Review",
    note: "Package caches, build folders, and files you add. Nothing here is selected until you check it.",
  },
  {
    id: "info",
    title: "Info only",
    note: "Shown so you know what they are. Cleaner cannot delete them.",
  },
];

const TIER_STYLE = {
  recommended: "bg-emerald-950 text-emerald-300",
  review: "bg-amber-950 text-amber-300",
  info: "bg-zinc-800 text-zinc-400",
} as const;

function plural(count: number, word: string) {
  return `${count.toLocaleString()} ${word}${count === 1 ? "" : "s"}`;
}

function rowKey(id: string) {
  let hash = 2166136261;
  for (let index = 0; index < id.length; index += 1) {
    hash ^= id.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return `c${(hash >>> 0).toString(36)}`;
}

function isAddedPath(item: CleanerItem) {
  return item.id.startsWith("build:") || item.id.startsWith("pick:");
}

function pathKey(path: string) {
  return path.trim().replace(/[\\/]+$/, "").toLowerCase();
}

function pickedPaths(picked: unknown) {
  if (Array.isArray(picked)) {
    return picked.filter((item): item is string => typeof item === "string" && item.trim().length > 0);
  }
  if (typeof picked === "string" && picked.trim()) {
    return [picked];
  }
  return [];
}

function describeWipe(result: RemoveResult) {
  const parts: string[] = [];
  if (result.removed > 0) {
    parts.push(`Permanently deleted ${plural(result.removed, "item")} and freed ${formatBytes(result.bytes)}.`);
  }
  if (result.failedCount > 0) {
    parts.push(`${plural(result.failedCount, "item")} could not be deleted.`);
  }
  return parts.join(" ") || "Nothing needed deleting.";
}

export function Cleaner() {
  const [items, setItems] = useState<CleanerItem[] | null>(null);
  const [picks, setPicks] = useState<CleanerItem[]>([]);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [scanning, setScanning] = useState(false);
  const [wiping, setWiping] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [failures, setFailures] = useState<RemoveFailure[]>([]);
  const request = useRef(0);
  const picksRef = useRef(picks);
  picksRef.current = picks;
  const { armed, confirm } = useConfirm();

  const report = useCallback((text: string, error = false) => {
    setMessage({ text, error });
    setFailures([]);
  }, []);

  const scan = useCallback(
    async (keepMessage = false) => {
      const id = request.current + 1;
      request.current = id;
      setScanning(true);
      if (!keepMessage) {
        setMessage(null);
        setFailures([]);
      }
      try {
        const result = await cleanerScan();
        if (id !== request.current) {
          return;
        }
        setItems(result.items);
        setSelected((current) => {
          const next = new Set(
            result.items.filter((item) => item.tier === "recommended" && item.selectable).map((item) => item.id),
          );
          for (const pick of picksRef.current) {
            if (current.has(pick.id)) {
              next.add(pick.id);
            }
          }
          return next;
        });
      } catch (caught) {
        if (id === request.current) {
          report(messageOf(caught), true);
        }
      } finally {
        if (id === request.current) {
          setScanning(false);
        }
      }
    },
    [report],
  );

  useEffect(() => {
    void scan();
  }, [scan]);

  const knownPaths = useMemo(() => {
    const keys = new Set<string>();
    for (const item of [...(items ?? []), ...picks]) {
      for (const path of item.paths) {
        keys.add(pathKey(path));
      }
    }
    return keys;
  }, [items, picks]);

  const visiblePicks = useMemo(() => {
    const scanned = new Set<string>();
    for (const item of items ?? []) {
      for (const path of item.paths) {
        scanned.add(pathKey(path));
      }
    }
    return picks.filter((pick) => pick.paths.every((path) => !scanned.has(pathKey(path))));
  }, [items, picks]);

  const groups = useMemo(() => {
    const all = [...(items ?? []), ...visiblePicks];
    return TIERS.map((tier) => ({
      ...tier,
      items: all.filter((item) => item.tier === tier.id).sort((left, right) => right.size - left.size),
    }));
  }, [items, visiblePicks]);

  const chosen = useMemo(() => {
    const all = [...(items ?? []), ...visiblePicks];
    return all.filter((item) => item.selectable && selected.has(item.id));
  }, [items, selected, visiblePicks]);

  const chosenBytes = chosen.reduce((sum, item) => sum + item.size, 0);
  const busy = scanning || wiping;
  const armedWipe = armed === "wipe";

  function toggle(id: string) {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  async function addPaths(paths: string[], folder: boolean) {
    const existing = [...(items ?? []), ...picks].filter((item) =>
      item.paths.some((path) => paths.some((picked) => pathKey(picked) === pathKey(path))),
    );
    if (existing.length > 0) {
      setSelected((current) => {
        const next = new Set(current);
        for (const item of existing) {
          if (item.selectable) {
            next.add(item.id);
          }
        }
        return next;
      });
    }
    const fresh = paths.filter((path) => !knownPaths.has(pathKey(path)));
    if (fresh.length === 0) {
      return;
    }
    try {
      const measured = await cleanerMeasure(fresh);
      const next: CleanerItem[] = measured.map((row) => ({
        id: `pick:${row.path}`,
        tier: "review",
        label: baseName(row.path),
        description: folder
          ? "You chose this folder and everything inside it. It will be deleted permanently and will not go to the Recycle Bin."
          : "You chose this file. It will be deleted permanently and will not go to the Recycle Bin.",
        size: row.size,
        files: row.files,
        paths: [row.path],
        selectable: true,
      }));
      picksRef.current = [...picksRef.current, ...next];
      setPicks(picksRef.current);
      setSelected((current) => {
        const copy = new Set(current);
        for (const item of next) {
          copy.add(item.id);
        }
        return copy;
      });
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function chooseFiles() {
    try {
      const picked = await open({ multiple: true, directory: false, title: "Choose files to delete permanently" });
      await addPaths(pickedPaths(picked), false);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function chooseFolder() {
    try {
      const picked = await open({ multiple: false, directory: true, title: "Choose a folder to delete permanently" });
      const folder = pickedFolderPath(picked);
      if (folder) {
        await addPaths([folder], true);
      }
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function wipe() {
    const cacheIds = chosen.filter((item) => !isAddedPath(item)).map((item) => item.id);
    const paths = chosen.filter(isAddedPath).flatMap((item) => item.paths);
    if (cacheIds.length === 0 && paths.length === 0) {
      return;
    }
    setWiping(true);
    try {
      const result = await cleanerWipe(cacheIds, paths);
      setMessage({ text: describeWipe(result), error: result.removed === 0 && result.failedCount > 0 });
      setFailures(result.failed);
      const failed = new Set(result.failed.map((failure) => pathKey(failure.path)));
      const kept = picksRef.current.filter((pick) => pick.paths.some((path) => failed.has(pathKey(path))));
      picksRef.current = kept;
      setPicks(kept);
      setWiping(false);
      await scan(true);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setWiping(false);
    }
  }

  const buttonLabel = wiping
    ? "Deleting"
    : armedWipe
      ? "Click again to delete permanently"
      : chosen.length > 0
        ? `Permanently delete ${plural(chosen.length, "item")} (${formatBytes(chosenBytes)})`
        : "Permanently delete";

  return (
    <section id="cleaner" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="cleaner-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="cleaner-heading" className="min-w-0">
          <h1 id="cleaner-title" className="text-base font-semibold text-zinc-100">
            Cleaner
          </h1>
          <p id="cleaner-summary" className="mt-1 text-sm text-zinc-400">
            Review caches, build folders, and files you choose. Nothing is deleted until you confirm, and a confirmed
            delete does not go to the Recycle Bin.
          </p>
        </div>
        <div id="cleaner-actions" className="flex flex-wrap items-center gap-2">
          <Button id="cleaner-scan" variant="primary" size="sm" disabled={busy} onClick={() => void scan()}>
            <RefreshCw id="cleaner-scan-icon" className={cn("size-3.5", scanning && "animate-spin")} aria-hidden="true" />
            {scanning ? "Scanning" : items ? "Scan again" : "Scan"}
          </Button>
          <Button id="cleaner-add-files" variant="outline" size="sm" disabled={wiping} onClick={() => void chooseFiles()}>
            <File id="cleaner-add-files-icon" className="size-3.5" aria-hidden="true" />
            Add files
          </Button>
          <Button id="cleaner-add-folder" variant="outline" size="sm" disabled={wiping} onClick={() => void chooseFolder()}>
            <Folder id="cleaner-add-folder-icon" className="size-3.5" aria-hidden="true" />
            Add folder
          </Button>
        </div>
        {message ? (
          <p id="cleaner-message" className={cn("text-sm", message.error ? "text-red-300" : "text-zinc-300")}>
            {message.text}
          </p>
        ) : null}
        {failures.length > 0 ? (
          <ul id="cleaner-failures" className="flex max-h-28 flex-col gap-1 overflow-auto text-xs text-red-300">
            {failures.map((failure) => {
              const key = rowKey(failure.path);
              return (
                <li id={`cleaner-failure-${key}`} key={failure.path} title={`${failure.path} — ${failure.reason}`}>
                  <span id={`cleaner-failure-${key}-path`} className="text-zinc-300">
                    {failure.path}
                  </span>{" "}
                  <span id={`cleaner-failure-${key}-reason`}>{failure.reason}</span>
                </li>
              );
            })}
          </ul>
        ) : null}
      </header>
      <div id="cleaner-list" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto px-4 py-3">
        {groups.map((group) => (
          <section id={`cleaner-tier-${group.id}`} key={group.id} className="flex flex-col gap-2">
            <div id={`cleaner-tier-${group.id}-heading`} className="flex flex-col gap-0.5">
              <h2 id={`cleaner-tier-${group.id}-title`} className="text-sm font-medium text-zinc-100">
                {group.title}
              </h2>
              <p id={`cleaner-tier-${group.id}-note`} className="text-xs text-zinc-500">
                {group.note}
              </p>
            </div>
            {group.items.length === 0 ? (
              <p id={`cleaner-tier-${group.id}-empty`} className="text-sm text-zinc-500">
                {scanning && items === null ? "Scanning caches and project folders." : "Nothing in this group."}
              </p>
            ) : (
              <ul
                id={`cleaner-tier-${group.id}-items`}
                className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800"
              >
                {group.items.map((item) => {
                  const base = `cleaner-item-${rowKey(item.id)}`;
                  return (
                    <li id={base} key={item.id} className={cn("flex items-start gap-3 px-3 py-2", !item.selectable && "opacity-80")}>
                      {item.tier === "info" ? (
                        <Info id={`${base}-info-icon`} className="mt-0.5 size-4 shrink-0 text-zinc-500" aria-hidden="true" />
                      ) : (
                        <input
                          id={`${base}-checkbox`}
                          type="checkbox"
                          className="mt-1"
                          aria-label={`Delete ${item.label} permanently`}
                          disabled={!item.selectable || wiping}
                          checked={item.selectable && selected.has(item.id)}
                          onChange={() => toggle(item.id)}
                        />
                      )}
                      <div id={`${base}-text`} className="min-w-0 flex-1">
                        <div id={`${base}-title-row`} className="flex flex-wrap items-center gap-2">
                          <span id={`${base}-label`} className="text-sm text-zinc-100">
                            {item.label}
                          </span>
                          <span id={`${base}-tier`} className={cn("rounded px-1.5 text-[11px]", TIER_STYLE[item.tier])}>
                            {group.title}
                          </span>
                        </div>
                        <p id={`${base}-description`} className="mt-0.5 text-xs text-zinc-400">
                          {item.description}
                        </p>
                        {item.paths[0] ? (
                          <p id={`${base}-path`} className="mt-0.5 truncate text-xs text-zinc-600" title={item.paths.join("\n")}>
                            {item.paths[0]}
                            {item.paths.length > 1 ? ` and ${item.paths.length - 1} more` : ""}
                          </p>
                        ) : null}
                      </div>
                      <div id={`${base}-numbers`} className="flex shrink-0 flex-col items-end gap-1">
                        <span id={`${base}-size`} className="text-sm font-medium text-zinc-200 tabular-nums">
                          {formatBytes(item.size)}
                        </span>
                        <span id={`${base}-files`} className="text-xs text-zinc-500 tabular-nums">
                          {plural(item.files, "file")}
                        </span>
                        {item.paths[0] ? (
                          <Button
                            id={`${base}-reveal`}
                            variant="ghost"
                            size="xs"
                            onClick={() => void revealPath(item.paths[0]).catch((caught) => report(messageOf(caught), true))}
                          >
                            Show
                          </Button>
                        ) : null}
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        ))}
      </div>
      <footer id="cleaner-wipe-bar" className="flex flex-wrap items-center gap-3 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
        <span id="cleaner-wipe-summary" className="text-sm text-zinc-200">
          {chosen.length > 0 ? (
            <>
              {plural(chosen.length, "item")} selected ·{" "}
              <span id="cleaner-wipe-bytes" className="font-medium tabular-nums">
                {formatBytes(chosenBytes)}
              </span>
            </>
          ) : (
            <span id="cleaner-wipe-empty" className="text-zinc-500">
              Nothing selected
            </span>
          )}
        </span>
        <span id="cleaner-wipe-hint" className="text-xs text-zinc-500">
          These will not go to the Recycle Bin.
        </span>
        <Button
          id="cleaner-wipe"
          variant="destructive"
          size="sm"
          className={cn("ml-auto", armedWipe && "ring-2 ring-red-400")}
          disabled={busy || chosen.length === 0}
          onClick={() => confirm("wipe", () => void wipe())}
        >
          <Trash2 id="cleaner-wipe-icon" className="size-3.5" aria-hidden="true" />
          {buttonLabel}
        </Button>
      </footer>
    </section>
  );
}
