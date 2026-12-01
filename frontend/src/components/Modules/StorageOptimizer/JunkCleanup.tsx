import { Info, RefreshCw } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { JunkItem, RemoveResult } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageCleanJunk } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { SelectionBar } from "./SelectionBar";
import { formatCount, type StorageTabProps, useSelection } from "./storage-format";

type JunkCleanupProps = StorageTabProps & {
  junk: JunkItem[] | null;
  loading: boolean;
  isAdmin: boolean;
  onReload: () => void;
  onCleaned: (result: RemoveResult) => void;
};

const SAFETY_LABEL = { safe: "Safe", review: "Review", info: "Info only" } as const;
const SAFETY_STYLE = {
  safe: "bg-emerald-950 text-emerald-300",
  review: "bg-amber-950 text-amber-300",
  info: "bg-zinc-800 text-zinc-400",
} as const;

function selectable(item: JunkItem, isAdmin: boolean) {
  return item.action !== "info" && item.size > 0 && (!item.requiresAdmin || isAdmin);
}

export function JunkCleanup({
  junk,
  loading,
  isAdmin,
  onReload,
  onCleaned,
  permanent,
  setPermanent,
  report,
}: JunkCleanupProps) {
  const { selected, toggle, replace, clear } = useSelection();
  const [cleaning, setCleaning] = useState(false);
  const seeded = useRef<JunkItem[] | null>(null);

  useEffect(() => {
    if (junk && seeded.current !== junk) {
      seeded.current = junk;
      replace(junk.filter((item) => item.safety === "safe" && selectable(item, isAdmin)).map((item) => item.id));
    }
  }, [junk, isAdmin, replace]);

  const groups = useMemo(() => {
    const byCategory = new Map<string, { label: string; items: JunkItem[]; size: number }>();
    for (const item of junk ?? []) {
      const group = byCategory.get(item.category) ?? { label: item.categoryLabel, items: [], size: 0 };
      group.items.push(item);
      if (item.action !== "info") {
        group.size += item.size;
      }
      byCategory.set(item.category, group);
    }
    for (const group of byCategory.values()) {
      group.items.sort((left, right) => right.size - left.size);
    }
    return [...byCategory.entries()];
  }, [junk]);

  const chosen = (junk ?? []).filter((item) => selected.has(item.id) && selectable(item, isAdmin));
  const chosenBytes = chosen.reduce((sum, item) => sum + item.size, 0);
  const total = (junk ?? []).filter((item) => item.action !== "info").reduce((sum, item) => sum + item.size, 0);

  async function cleanSelected() {
    setCleaning(true);
    try {
      const result = await storageCleanJunk(
        chosen.map((item) => item.id),
        permanent,
      );
      clear();
      onCleaned(result);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setCleaning(false);
    }
  }

  return (
    <div id="storage-junk" className="flex min-h-0 flex-1 flex-col">
      <div id="storage-junk-content" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto px-4 py-3">
        <div id="storage-junk-controls" className="flex flex-wrap items-center gap-2">
          <p id="storage-junk-total" className="text-sm text-zinc-300">
            {junk === null ? "Measuring temp folders and caches" : `${formatBytes(total)} of junk and caches found on every drive.`}
          </p>
          <Button id="storage-junk-reload" variant="outline" size="sm" className="ml-auto" disabled={loading} onClick={onReload}>
            <RefreshCw id="storage-junk-reload-icon" className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
            {loading ? "Measuring" : "Measure again"}
          </Button>
        </div>
        {!isAdmin ? (
          <p id="storage-junk-admin-note" className="text-xs text-zinc-500">
            Items marked Administrator are inside Windows folders. Restart as administrator to clean them.
          </p>
        ) : null}
        {groups.map(([category, group]) => (
          <section id={`storage-junk-group-${category}`} key={category} className="flex flex-col gap-2">
            <h2 id={`storage-junk-group-${category}-title`} className="flex items-baseline gap-2 text-sm font-medium text-zinc-100">
              {group.label}
              {group.size > 0 ? (
                <span id={`storage-junk-group-${category}-size`} className="text-xs font-normal text-zinc-500 tabular-nums">
                  {formatBytes(group.size)}
                </span>
              ) : null}
            </h2>
            <ul id={`storage-junk-group-${category}-list`} className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800">
              {group.items.map((item) => {
                const base = `storage-junk-item-${item.id}`;
                const canPick = selectable(item, isAdmin);
                return (
                  <li id={base} key={item.id} className={cn("flex items-start gap-3 px-3 py-2", !canPick && "opacity-80")}>
                    {item.action === "info" ? (
                      <Info id={`${base}-info-icon`} className="mt-0.5 size-4 shrink-0 text-zinc-500" aria-hidden="true" />
                    ) : (
                      <input
                        id={`${base}-checkbox`}
                        type="checkbox"
                        className="mt-1"
                        aria-label={`Clean ${item.label}`}
                        disabled={!canPick}
                        checked={canPick && selected.has(item.id)}
                        onChange={() => toggle(item.id)}
                      />
                    )}
                    <div id={`${base}-text`} className="min-w-0 flex-1">
                      <div id={`${base}-title-row`} className="flex flex-wrap items-center gap-2">
                        <span id={`${base}-label`} className="text-sm text-zinc-100">
                          {item.label}
                        </span>
                        <span id={`${base}-safety`} className={cn("rounded px-1.5 text-[11px]", SAFETY_STYLE[item.safety])}>
                          {SAFETY_LABEL[item.safety]}
                        </span>
                        {item.requiresAdmin && item.action !== "info" ? (
                          <span
                            id={`${base}-admin`}
                            className={cn(
                              "rounded px-1.5 text-[11px]",
                              isAdmin ? "bg-zinc-800 text-zinc-400" : "bg-red-950 text-red-300",
                            )}
                          >
                            Administrator
                          </span>
                        ) : null}
                      </div>
                      <p id={`${base}-description`} className="mt-0.5 text-xs text-zinc-400">
                        {item.description}
                      </p>
                      {item.paths.length > 0 ? (
                        <p id={`${base}-paths`} className="mt-0.5 truncate text-xs text-zinc-600" title={item.paths.join("\n")}>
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
                        {formatCount(item.files)} {item.action === "empty-bin" ? "items" : "files"}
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
          </section>
        ))}
      </div>
      <SelectionBar
        id="storage-junk-selection"
        count={chosen.length}
        bytes={chosenBytes}
        noun="location"
        permanent={permanent}
        onPermanentChange={setPermanent}
        busy={cleaning}
        hint={
          permanent
            ? "The Recycle Bin is always emptied for good."
            : "Junk in the Recycle Bin still takes space. Most people delete it permanently."
        }
        onRemove={() => void cleanSelected()}
      />
    </div>
  );
}
