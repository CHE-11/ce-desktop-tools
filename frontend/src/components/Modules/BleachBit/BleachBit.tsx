import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { File, Folder, ShieldX, TriangleAlert, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ShredItem, ShredProgress, ShredResult } from "../../../../../types/shred";
import { cn } from "../../../lib/cn";
import { baseName, messageOf, pickedFolderPath } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { cancelShred, measureShred, onShredProgress, shredPaths } from "../../../lib/shred-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { formatCount, pathId, plural } from "../StorageOptimizer/storage-format";

const PASS_OPTIONS = [
  { value: 1, label: "1 pass", hint: "Random bytes" },
  { value: 3, label: "3 passes", hint: "Zeros, ones, random" },
  { value: 7, label: "7 passes", hint: "Alternating, then random" },
] as const;

export function BleachBit() {
  const [items, setItems] = useState<ShredItem[]>([]);
  const [passes, setPasses] = useState<number>(3);
  const [measuring, setMeasuring] = useState(false);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<ShredProgress | null>(null);
  const [result, setResult] = useState<ShredResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const { armed, confirm } = useConfirm();
  const runningRef = useRef(running);
  const itemsRef = useRef(items);
  const requestRef = useRef(0);
  const addRef = useRef<(paths: string[]) => Promise<void>>(async () => undefined);
  runningRef.current = running;
  itemsRef.current = items;

  const measure = async (paths: string[]) => {
    const request = ++requestRef.current;
    if (paths.length === 0) {
      setItems([]);
      return;
    }
    setMeasuring(true);
    setError(null);
    try {
      const preview = await measureShred(paths);
      if (request === requestRef.current) {
        setItems(preview.items);
      }
    } catch (caught) {
      if (request === requestRef.current) {
        setError(messageOf(caught));
      }
    } finally {
      if (request === requestRef.current) {
        setMeasuring(false);
      }
    }
  };

  const addPaths = async (paths: string[]) => {
    const next = paths.map((path) => path.trim()).filter((path) => path.length > 0);
    if (next.length === 0) {
      return;
    }
    setResult(null);
    await measure([...itemsRef.current.map((item) => item.path), ...next]);
  };
  addRef.current = addPaths;

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (runningRef.current || payload.type === "leave") {
          setDragOver(false);
          return;
        }
        const over = overBleachBit(payload.position);
        if (payload.type === "drop") {
          setDragOver(false);
          if (over) {
            void addRef.current(payload.paths);
          }
          return;
        }
        setDragOver(over);
      })
      .then((stop) => {
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
      })
      .catch(() => undefined);

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const subscription = onShredProgress((next) => {
      if (runningRef.current) {
        setProgress(next);
      }
    });
    return () => {
      void subscription.then((stop) => stop());
    };
  }, []);

  const chooseFiles = async () => {
    const picked = await open({ multiple: true, directory: false, title: "Choose files to shred" });
    await addPaths(pickedPaths(picked));
  };

  const chooseFolder = async () => {
    const picked = await open({ multiple: false, directory: true, title: "Choose a folder to shred" });
    const folder = pickedFolderPath(picked);
    if (folder) {
      await addPaths([folder]);
    }
  };

  const removeItem = (path: string) => {
    requestRef.current += 1;
    setMeasuring(false);
    setItems((current) => current.filter((item) => item.path !== path));
  };

  const clearQueue = () => {
    requestRef.current += 1;
    setMeasuring(false);
    setItems([]);
    setResult(null);
  };

  const ready = items.filter((item) => !item.refusal);
  const readySize = ready.reduce((total, item) => total + item.size, 0);
  const readyFiles = ready.reduce((total, item) => total + item.files, 0);

  const shred = async () => {
    if (running || ready.length === 0) {
      return;
    }
    requestRef.current += 1;
    setRunning(true);
    runningRef.current = true;
    setProgress(null);
    setResult(null);
    setError(null);
    try {
      const done = await shredPaths({ paths: ready.map((item) => item.path), passes });
      setResult(done);
      const gone = new Set(done.removedPaths);
      const left = itemsRef.current.filter((item) => !gone.has(item.path)).map((item) => item.path);
      await measure(left);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      runningRef.current = false;
      setRunning(false);
      setProgress(null);
    }
  };

  const isArmed = armed === "shred";
  const percent = progress && progress.bytesTotal > 0 ? Math.min(100, (progress.bytesDone / progress.bytesTotal) * 100) : 0;
  const shredLabel = running
    ? "Shredding…"
    : isArmed
      ? "Click again to shred forever"
      : `Shred ${plural(ready.length, "item")}`;

  return (
    <section id="bleachbit-tool" className={cn("relative flex min-h-0 min-w-0 flex-1 flex-col", dragOver && "ring-2 ring-inset ring-red-500")}>
      <header id="bleachbit-header" className="flex items-center justify-between gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="bleachbit-heading" className="min-w-0">
          <h1 id="bleachbit-title" className="text-base font-semibold text-zinc-100">
            BleachBit
          </h1>
          <p id="bleachbit-hint" className="mt-1 text-xs text-zinc-500">
            Overwrites every byte on disk, scrubs the name, then deletes it, so recovery tools find nothing.
          </p>
        </div>
        <div id="bleachbit-pickers" className="flex shrink-0 items-center gap-2">
          <Button id="bleachbit-choose-files" variant="outline" disabled={running} onClick={() => void chooseFiles()}>
            <span id="bleachbit-choose-files-label">Choose files</span>
          </Button>
          <Button id="bleachbit-choose-folder" variant="outline" disabled={running} onClick={() => void chooseFolder()}>
            <span id="bleachbit-choose-folder-label">Choose folder</span>
          </Button>
        </div>
      </header>

      <div id="bleachbit-options" className="flex flex-wrap items-center gap-3 border-b border-zinc-800 px-4 py-3">
        <span id="bleachbit-passes-label" className="text-xs text-zinc-400">
          Overwrite
        </span>
        <div id="bleachbit-passes" className="flex overflow-hidden rounded-md border border-zinc-700" role="group" aria-label="Overwrite passes">
          {PASS_OPTIONS.map((option) => (
            <button
              id={`bleachbit-passes-${option.value}`}
              key={option.value}
              type="button"
              title={option.hint}
              aria-pressed={passes === option.value}
              disabled={running}
              onClick={() => setPasses(option.value)}
              className={cn("h-8 px-3 text-sm", passes === option.value ? "bg-red-600 text-white" : "bg-zinc-950 text-zinc-300 hover:bg-zinc-800")}
            >
              <span id={`bleachbit-passes-${option.value}-label`}>{option.label}</span>
            </button>
          ))}
        </div>
        <span id="bleachbit-passes-hint" className="text-xs text-zinc-500">
          {PASS_OPTIONS.find((option) => option.value === passes)?.hint}
        </span>
        {items.length > 0 ? (
          <Button id="bleachbit-clear" variant="ghost" size="sm" disabled={running} onClick={clearQueue} className="ml-auto">
            <span id="bleachbit-clear-label">Clear list</span>
          </Button>
        ) : null}
      </div>

      <div id="bleachbit-warning" className="flex items-start gap-2 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-xs text-amber-200">
        <TriangleAlert id="bleachbit-warning-icon" className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        <p id="bleachbit-warning-text">
          This cannot be undone. On SSDs and flash drives the drive may keep old copies in cells it no longer uses, and copies in
          backups, shadow copies, System Restore, or OneDrive and MEGA version history are not touched.
        </p>
      </div>

      {error ? (
        <p id="bleachbit-error" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}

      {result ? <ResultPanel result={result} /> : null}

      <div id="bleachbit-queue" className="min-h-0 flex-1 overflow-y-auto">
        {items.length === 0 ? (
          <div id="bleachbit-empty" className="flex h-full flex-col items-center justify-center gap-2 px-6 py-12 text-center">
            <ShieldX id="bleachbit-empty-icon" className="size-10 text-zinc-700" aria-hidden="true" />
            <p id="bleachbit-empty-text" className="text-sm text-zinc-400">
              {measuring ? "Measuring…" : "Drop files or folders here, or choose them above."}
            </p>
            <p id="bleachbit-empty-hint" className="text-xs text-zinc-600">
              Nothing is touched until you press Shred and confirm.
            </p>
          </div>
        ) : (
          <ul id="bleachbit-list" className="divide-y divide-zinc-800/80">
            {items.map((item) => {
              const key = pathId(item.path);
              const Icon = item.folder ? Folder : File;
              return (
                <li id={`bleachbit-item-${key}`} key={item.path} className="flex items-center gap-3 px-4 py-2">
                  <Icon
                    id={`bleachbit-item-${key}-icon`}
                    className={cn("size-4 shrink-0", item.refusal ? "text-zinc-600" : "text-zinc-400")}
                    aria-hidden="true"
                  />
                  <div id={`bleachbit-item-${key}-text`} className="min-w-0 flex-1" title={item.path}>
                    <p id={`bleachbit-item-${key}-name`} className={cn("truncate text-sm", item.refusal ? "text-zinc-500" : "text-zinc-100")}>
                      {baseName(item.path)}
                    </p>
                    <p id={`bleachbit-item-${key}-path`} className="truncate text-xs text-zinc-500">
                      {item.path}
                    </p>
                    {item.refusal ? (
                      <p id={`bleachbit-item-${key}-refusal`} className="truncate text-xs text-amber-400">
                        {item.refusal}
                      </p>
                    ) : null}
                  </div>
                  {item.refusal ? null : (
                    <span id={`bleachbit-item-${key}-size`} className="shrink-0 text-right text-xs tabular-nums text-zinc-400">
                      {item.folder ? `${plural(item.files, "file")} · ` : ""}
                      {formatBytes(item.size)}
                    </span>
                  )}
                  <button
                    id={`bleachbit-item-${key}-remove`}
                    type="button"
                    title="Take off the list"
                    aria-label={`Take ${baseName(item.path)} off the list`}
                    disabled={running}
                    onClick={() => removeItem(item.path)}
                    className="shrink-0 rounded p-1 text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200 disabled:opacity-40"
                  >
                    <X id={`bleachbit-item-${key}-remove-icon`} className="size-3.5" aria-hidden="true" />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>

      {running ? (
        <div id="bleachbit-progress" className="flex flex-col gap-2 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
          <div id="bleachbit-progress-row" className="flex items-center gap-3">
            <div id="bleachbit-progress-track" className="h-2 flex-1 overflow-hidden rounded-full bg-zinc-800">
              <div id="bleachbit-progress-fill" className="h-full bg-red-500 transition-[width]" style={{ width: `${percent}%` }} />
            </div>
            <span id="bleachbit-progress-percent" className="w-12 text-right text-xs tabular-nums text-zinc-300">
              {Math.floor(percent)}%
            </span>
            <Button id="bleachbit-cancel" variant="secondary" size="sm" onClick={() => void cancelShred()}>
              <span id="bleachbit-cancel-label">Cancel</span>
            </Button>
          </div>
          <p id="bleachbit-progress-detail" className="truncate text-xs text-zinc-500" title={progress?.path}>
            {progress
              ? `Pass ${Math.max(1, progress.pass)} of ${progress.passes} · ${formatCount(progress.filesDone)} of ${plural(progress.filesTotal, "file")}${
                  progress.path ? ` · ${progress.path}` : ""
                }`
              : "Starting…"}
          </p>
        </div>
      ) : null}

      <div id="bleachbit-footer" className="flex flex-wrap items-center gap-3 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
        <span id="bleachbit-summary" className="text-sm text-zinc-200">
          {ready.length > 0 ? (
            <>
              {plural(readyFiles, "file")} ·{" "}
              <span id="bleachbit-summary-bytes" className="font-medium tabular-nums">
                {formatBytes(readySize)}
              </span>
            </>
          ) : (
            <span id="bleachbit-summary-empty" className="text-zinc-500">
              {measuring ? "Measuring…" : "Nothing to shred"}
            </span>
          )}
        </span>
        <Button
          id="bleachbit-shred"
          variant="destructive"
          size="sm"
          disabled={running || measuring || ready.length === 0}
          onClick={() => confirm("shred", () => void shred())}
          className={cn("ml-auto", isArmed && "ring-2 ring-red-400")}
        >
          <ShieldX id="bleachbit-shred-icon" className="size-3.5" aria-hidden="true" />
          <span id="bleachbit-shred-label">{shredLabel}</span>
        </Button>
      </div>

      {dragOver ? (
        <div id="bleachbit-drop" className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center bg-red-950/40">
          <p id="bleachbit-drop-label" className="rounded-md border border-red-500 bg-zinc-900 px-3 py-2 text-sm text-red-100">
            Drop to add to the shred list. Nothing is deleted yet.
          </p>
        </div>
      ) : null}
    </section>
  );
}

function ResultPanel({ result }: { result: ShredResult }) {
  const parts: string[] = [];
  if (result.files > 0 || result.shredded > 0) {
    parts.push(`Shredded ${plural(result.files, "file")} (${formatBytes(result.bytes)}).`);
  }
  if (result.partial > 0) {
    parts.push(`${plural(result.partial, "file")} stopped part way through overwriting and were deleted anyway.`);
  }
  if (result.cancelled) {
    parts.push("Cancelled. What was left is still on the list.");
  }
  if (result.failedCount > 0) {
    parts.push(`${plural(result.failedCount, "item")} could not be shredded.`);
  }
  const failed = result.failedCount > 0;

  return (
    <div
      id="bleachbit-result"
      className={cn(
        "border-b px-4 py-2 text-sm",
        failed ? "border-amber-900/60 bg-amber-950/20 text-amber-200" : "border-emerald-900/60 bg-emerald-950/20 text-emerald-300",
      )}
    >
      <p id="bleachbit-result-summary">{parts.join(" ") || "Nothing needed shredding."}</p>
      {failed ? (
        <ul id="bleachbit-result-failures" className="mt-1 max-h-32 overflow-y-auto text-xs text-amber-300/90">
          {result.failed.map((failure, index) => (
            <li id={`bleachbit-result-failure-${index}`} key={`${failure.path}-${index}`} className="truncate" title={failure.path}>
              {failure.path}: {failure.reason}
            </li>
          ))}
          {result.failedCount > result.failed.length ? (
            <li id="bleachbit-result-failures-more" className="text-amber-300/70">
              and {formatCount(result.failedCount - result.failed.length)} more
            </li>
          ) : null}
        </ul>
      ) : null}
    </div>
  );
}

function overBleachBit(position: { x: number; y: number } | null) {
  if (!position) {
    return false;
  }
  const root = document.getElementById("bleachbit-tool");
  if (!root) {
    return false;
  }
  const rect = root.getBoundingClientRect();
  const scale = window.devicePixelRatio || 1;
  const x = position.x / scale;
  const y = position.y / scale;
  return x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom;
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
