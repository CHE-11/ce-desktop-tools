import { open } from "@tauri-apps/plugin-dialog";
import { File, Folder, HardDrive, ListFilter, RefreshCw, ShieldCheck, Square, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { DriveInfo, JunkItem, RemoveResult, ScanProgress, ScanStatus, StorageSaved } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { baseName, messageOf, pickedFolderPath } from "../../../lib/message";
import { fileLockers, formatBytes } from "../../../lib/processes-client";
import {
  onStorageScanProgress,
  storageDrives,
  storageJunkList,
  storageMeasure,
  storageRelaunchAdmin,
  storageRemove,
  storageSaveSettings,
  storageScanCancel,
  storageScanStart,
  storageScanStatus,
  storageSettings,
} from "../../../lib/storage-client";
import { Button } from "../../Button";
import { DevJunk } from "./DevJunk";
import { DriveOverview } from "./DriveOverview";
import { Duplicates } from "./Duplicates";
import { ExcludeRules } from "./ExcludeRules";
import { FolderExplorer } from "./FolderExplorer";
import { InstalledApps } from "./InstalledApps";
import { JunkCleanup } from "./JunkCleanup";
import { LargeFiles } from "./LargeFiles";
import { SelectionBar } from "./SelectionBar";
import {
  countRules,
  describeRemoval,
  formatCount,
  formatDuration,
  pathId,
  plural,
  ruleForPath,
  SELECT,
  type StorageTabId as Tab,
  type StorageTabProps,
} from "./storage-format";

type AddedPath = {
  path: string;
  folder: boolean;
  size: number;
  files: number;
};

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

const TABS: { id: Tab; label: string; needsScan: boolean }[] = [
  { id: "overview", label: "Overview", needsScan: false },
  { id: "folders", label: "Folders", needsScan: true },
  { id: "junk", label: "Cleanup", needsScan: false },
  { id: "dev", label: "Developer junk", needsScan: true },
  { id: "large", label: "Large and old files", needsScan: true },
  { id: "dupes", label: "Duplicates", needsScan: true },
  { id: "apps", label: "Apps", needsScan: false },
];

export function StorageOptimizer() {
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [drive, setDrive] = useState("C:");
  const [status, setStatus] = useState<ScanStatus | null>(null);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [tab, setTab] = useState<Tab>("overview");
  const [folderPath, setFolderPath] = useState("");
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [lastResult, setLastResult] = useState<RemoveResult | null>(null);
  const [revision, setRevision] = useState(0);
  const [permanent, setPermanent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [junk, setJunk] = useState<JunkItem[] | null>(null);
  const [junkLoading, setJunkLoading] = useState(false);
  const [rules, setRules] = useState<string | null>(null);
  const [rulesOpen, setRulesOpen] = useState(false);
  const [savingRules, setSavingRules] = useState(false);
  const [added, setAdded] = useState<AddedPath[]>([]);
  const [addedSelected, setAddedSelected] = useState<Set<string>>(() => new Set());
  const [measuring, setMeasuring] = useState(false);
  const running = useRef(false);
  const addedRef = useRef(added);
  addedRef.current = added;

  const report = useCallback((text: string, error = false) => {
    setMessage({ text, error });
    setLastResult(null);
  }, []);

  const refreshDrives = useCallback(async () => {
    try {
      const list = await storageDrives();
      setDrives(list);
      setDrive((current) => (list.some((each) => each.letter === current) ? current : (list[0]?.letter ?? current)));
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }, [report]);

  const refreshStatus = useCallback(async () => {
    try {
      const next = await storageScanStatus();
      setStatus(next);
      setProgress(next.progress);
      running.current = Boolean(next.progress?.running);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }, [report]);

  const loadJunk = useCallback(async () => {
    setJunkLoading(true);
    try {
      setJunk(await storageJunkList());
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setJunkLoading(false);
    }
  }, [report]);

  useEffect(() => {
    void refreshDrives();
    storageSettings()
      .then((settings) => setRules(settings.exclude))
      .catch((caught) => {
        setRules("");
        report(messageOf(caught), true);
      })
      .finally(() => void refreshStatus());
  }, [refreshDrives, refreshStatus, report]);

  useEffect(() => {
    const stop = onStorageScanProgress((next) => {
      setProgress(next);
      if (next.running) {
        running.current = true;
        return;
      }
      if (!running.current) {
        return;
      }
      running.current = false;
      if (next.error) {
        report(next.error, true);
      }
      void refreshStatus();
      void refreshDrives();
      setRevision((current) => current + 1);
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [refreshDrives, refreshStatus, report]);

  useEffect(() => {
    if (junk === null && !junkLoading && (tab === "junk" || tab === "overview")) {
      void loadJunk();
    }
  }, [junk, junkLoading, loadJunk, tab]);

  const handleResult = useCallback(
    (result: RemoveResult) => {
      setMessage({ text: describeRemoval(result), error: result.removed === 0 && result.failedCount > 0 });
      setLastResult(result.failed.length > 0 ? result : null);
      setRevision((current) => current + 1);
      void refreshDrives();
      void refreshStatus();
    },
    [refreshDrives, refreshStatus],
  );

  const removePaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) {
        return false;
      }
      setBusy(true);
      try {
        const result = await storageRemove(paths, permanent);
        handleResult(result);
        return result.removed > 0;
      } catch (caught) {
        report(messageOf(caught), true);
        return false;
      } finally {
        setBusy(false);
      }
    },
    [handleResult, permanent, report],
  );

  async function startScan(target = drive) {
    try {
      const started = await storageScanStart(target);
      running.current = true;
      setProgress(started);
      setMessage(null);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function saveRules(text: string, rescan: boolean, describe?: (saved: StorageSaved) => string) {
    setSavingRules(true);
    try {
      const saved = await storageSaveSettings({ exclude: text });
      setRules(saved.settings.exclude);
      setRevision((current) => current + 1);
      await refreshStatus();
      const problems = saved.problems.length > 0 ? ` ${plural(saved.problems.length, "line")} could not be used.` : "";
      const removed = saved.removed > 0 ? ` ${plural(saved.removed, "item")} left the scan results.` : "";
      report(`${describe ? describe(saved) : "Saved the exclude rules."}${removed}${problems}`, saved.problems.length > 0);
      if (rescan) {
        await startScan();
      }
      return true;
    } catch (caught) {
      report(messageOf(caught), true);
      return false;
    } finally {
      setSavingRules(false);
    }
  }

  function excludePath(path: string, isDir: boolean) {
    const rule = ruleForPath(path, isDir);
    const current = rules ?? "";
    if (current.split("\n").some((line) => line.trim().toLowerCase() === rule.toLowerCase())) {
      report(`${path} is already excluded.`);
      return;
    }
    const next = current.trim() ? `${current.replace(/\n+$/, "")}\n${rule}` : rule;
    void saveRules(next, false, () => `Excluded ${path} from scans.`);
  }

  async function elevate() {
    try {
      await storageRelaunchAdmin();
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  function selectDrive(letter: string) {
    setDrive(letter);
    setFolderPath("");
  }

  function toggleAdded(key: string) {
    setAddedSelected((current) => {
      const next = new Set(current);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }
      return next;
    });
  }

  async function addPaths(paths: string[], folder: boolean) {
    const incoming = new Set(paths.map(pathKey));
    const existing = addedRef.current.filter((item) => incoming.has(pathKey(item.path)));
    if (existing.length > 0) {
      setAddedSelected((current) => {
        const next = new Set(current);
        for (const item of existing) {
          next.add(pathKey(item.path));
        }
        return next;
      });
    }
    const known = new Set(addedRef.current.map((item) => pathKey(item.path)));
    const fresh: string[] = [];
    for (const path of paths) {
      const key = pathKey(path);
      if (known.has(key)) {
        continue;
      }
      known.add(key);
      fresh.push(path);
    }
    if (fresh.length === 0) {
      return;
    }
    setMeasuring(true);
    try {
      const measured = await storageMeasure(fresh);
      const next: AddedPath[] = measured.map((row) => ({
        path: row.path,
        folder,
        size: row.size,
        files: row.files,
      }));
      addedRef.current = [...addedRef.current, ...next];
      setAdded(addedRef.current);
      setAddedSelected((current) => {
        const copy = new Set(current);
        for (const item of next) {
          copy.add(pathKey(item.path));
        }
        return copy;
      });
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setMeasuring(false);
    }
  }

  async function chooseFiles() {
    try {
      const picked = await open({ multiple: true, directory: false, title: "Choose files to remove" });
      await addPaths(pickedPaths(picked), false);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function chooseFolder() {
    try {
      const picked = await open({ multiple: false, directory: true, title: "Choose a folder to remove" });
      const folder = pickedFolderPath(picked);
      if (folder) {
        await addPaths([folder], true);
      }
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function removeAdded() {
    const paths = addedRef.current.filter((item) => addedSelected.has(pathKey(item.path))).map((item) => item.path);
    if (paths.length === 0) {
      return;
    }
    setBusy(true);
    try {
      const result = await storageRemove(paths, permanent);
      handleResult(result);
      const failed = new Set(result.failed.map((failure) => pathKey(failure.path)));
      const attempted = new Set(paths.map(pathKey));
      const kept = addedRef.current.filter((item) => {
        const key = pathKey(item.path);
        return !attempted.has(key) || failed.has(key);
      });
      addedRef.current = kept;
      setAdded(kept);
      setAddedSelected((current) => {
        const next = new Set<string>();
        for (const item of kept) {
          const key = pathKey(item.path);
          if (current.has(key)) {
            next.add(key);
          }
        }
        return next;
      });
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setBusy(false);
    }
  }

  const isAdmin = status?.isAdmin ?? false;
  const scan = status?.scans.find((each) => each.drive === drive);
  const scanning = Boolean(progress?.running);
  const current = drives.find((each) => each.letter === drive);
  const activeTab = TABS.find((entry) => entry.id === tab) ?? TABS[0];

  const tabProps: StorageTabProps = {
    drive,
    scan,
    revision,
    permanent,
    setPermanent,
    busy,
    report,
    removePaths,
    excludePath,
  };
  const ruleCount = countRules(rules ?? "");

  return (
    <section id="storage-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="storage-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="storage-heading" className="flex items-start gap-3">
          <div id="storage-heading-text" className="min-w-0 flex-1">
            <h1 id="storage-title" className="text-base font-semibold text-zinc-100">
              Storage Optimizer
            </h1>
            <p id="storage-summary" className="mt-1 text-sm text-zinc-400">
              See what fills each drive, then clear junk, build output, copies, apps you no longer use, and files or
              folders you add. Removed items go to the Recycle Bin unless you choose to delete them permanently.
            </p>
          </div>
          {isAdmin ? (
            <span
              id="storage-admin-badge"
              className="flex shrink-0 items-center gap-1 rounded-md bg-emerald-950 px-2 py-1 text-xs text-emerald-300"
            >
              <ShieldCheck id="storage-admin-badge-icon" className="size-3.5" aria-hidden="true" />
              Administrator
            </span>
          ) : (
            <Button
              id="storage-elevate"
              variant="outline"
              size="sm"
              onClick={() => void elevate()}
              title="Reads the Master File Table directly. A full drive scans in seconds and includes protected folders."
            >
              <ShieldCheck id="storage-elevate-icon" className="size-3.5" aria-hidden="true" />
              Restart as administrator for a faster scan
            </Button>
          )}
        </div>
        <div id="storage-scan-row" className="flex flex-wrap items-center gap-2">
          <label id="storage-drive-label" htmlFor="storage-drive" className="sr-only">
            Drive
          </label>
          <HardDrive id="storage-drive-icon" className="size-4 text-zinc-400" aria-hidden="true" />
          <select
            id="storage-drive"
            value={drive}
            onChange={(event) => selectDrive(event.target.value)}
            disabled={scanning}
            className={cn(SELECT, "h-8 text-sm")}
          >
            {drives.map((each) => (
              <option id={`storage-drive-option-${each.letter[0]}`} key={each.letter} value={each.letter}>
                {each.letter} {each.label || (each.removable ? "Removable drive" : "Local disk")} · {formatBytes(each.free)} free
                of {formatBytes(each.total)}
              </option>
            ))}
          </select>
          {scanning ? (
            <Button id="storage-scan-cancel" variant="outline" size="sm" onClick={() => void storageScanCancel()}>
              <Square id="storage-scan-cancel-icon" className="size-3" aria-hidden="true" />
              Stop
            </Button>
          ) : (
            <Button id="storage-scan" variant="primary" size="sm" onClick={() => void startScan()} disabled={!drive}>
              <RefreshCw id="storage-scan-icon" className="size-3.5" aria-hidden="true" />
              {scan ? "Scan again" : `Scan ${drive}`}
            </Button>
          )}
          <ScanLine
            progress={progress}
            scanning={scanning}
            scan={scan}
            isAdmin={isAdmin}
            drive={drive}
            onScan={() => void startScan()}
          />
          <Button
            id="storage-add-files"
            variant="outline"
            size="sm"
            disabled={busy || measuring}
            onClick={() => void chooseFiles()}
          >
            <File id="storage-add-files-icon" className="size-3.5" aria-hidden="true" />
            Add files
          </Button>
          <Button
            id="storage-add-folder"
            variant="outline"
            size="sm"
            disabled={busy || measuring}
            onClick={() => void chooseFolder()}
          >
            <Folder id="storage-add-folder-icon" className="size-3.5" aria-hidden="true" />
            Add folder
          </Button>
          <Button
            id="storage-exclude-toggle"
            variant={rulesOpen ? "secondary" : "ghost"}
            size="sm"
            aria-expanded={rulesOpen}
            aria-controls="storage-exclude"
            disabled={rules === null}
            onClick={() => setRulesOpen(!rulesOpen)}
            title="Folders and file types that scans leave out"
          >
            <ListFilter id="storage-exclude-toggle-icon" className="size-3.5" aria-hidden="true" />
            Exclude rules
            {ruleCount > 0 ? (
              <span id="storage-exclude-toggle-count" className="rounded bg-zinc-700 px-1.5 text-xs tabular-nums text-zinc-100">
                {ruleCount}
              </span>
            ) : null}
          </Button>
        </div>
        {rulesOpen && rules !== null ? (
          <ExcludeRules
            key={rules}
            saved={rules}
            saving={savingRules}
            scanning={scanning}
            onSave={(text, rescan) => saveRules(text, rescan)}
            onClose={() => setRulesOpen(false)}
          />
        ) : null}
        {scanning && progress ? (
          <ScanBar progress={progress} used={current ? current.total - current.free : 0} />
        ) : null}
        <nav id="storage-tabs" role="tablist" aria-label="Storage tools" className="flex flex-wrap gap-1">
          {TABS.map((entry) => (
            <button
              id={`storage-tab-${entry.id}`}
              key={entry.id}
              type="button"
              role="tab"
              aria-selected={tab === entry.id}
              onClick={() => setTab(entry.id)}
              className={cn(
                "rounded-md px-3 py-1.5 text-sm",
                tab === entry.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:bg-zinc-800",
              )}
            >
              {entry.label}
            </button>
          ))}
        </nav>
      </header>
      {message ? (
        <div
          id="storage-message"
          className={cn(
            "flex items-start gap-2 border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          <div id="storage-message-body" className="min-w-0 flex-1">
            <p id="storage-message-text">{message.text}</p>
            {lastResult ? <RemoveReport result={lastResult} /> : null}
          </div>
          <button
            id="storage-message-close"
            type="button"
            aria-label="Dismiss"
            onClick={() => {
              setMessage(null);
              setLastResult(null);
            }}
            className="rounded p-0.5 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
          >
            <X id="storage-message-close-icon" className="size-3.5" aria-hidden="true" />
          </button>
        </div>
      ) : null}
      <div id="storage-body" className="flex min-h-0 flex-1 flex-col overflow-hidden">
        {added.length > 0 || measuring ? (
          <AddedPaths
            items={added}
            selected={addedSelected}
            measuring={measuring}
            permanent={permanent}
            busy={busy}
            onToggle={toggleAdded}
            onPermanentChange={setPermanent}
            onRemove={() => void removeAdded()}
            onReveal={(path) => void revealPath(path).catch((caught) => report(messageOf(caught), true))}
          />
        ) : null}
        {activeTab.needsScan && !scan ? (
          <NeedsScan drive={drive} scanning={scanning} onScan={() => void startScan()} />
        ) : null}
        {tab === "overview" ? (
          <DriveOverview
            {...tabProps}
            drives={drives}
            junk={junk}
            scanning={scanning}
            onSelectDrive={selectDrive}
            onScan={(letter) => void startScan(letter)}
            onOpenTab={(next) => setTab(next)}
            onOpenFolder={(path) => {
              setFolderPath(path);
              setTab("folders");
            }}
          />
        ) : null}
        {tab === "folders" && scan ? (
          <FolderExplorer {...tabProps} path={folderPath || `${drive}\\`} onPathChange={setFolderPath} />
        ) : null}
        {tab === "junk" ? (
          <JunkCleanup
            {...tabProps}
            junk={junk}
            loading={junkLoading}
            isAdmin={isAdmin}
            onReload={() => void loadJunk()}
            onCleaned={(result) => {
              handleResult(result);
              void loadJunk();
            }}
          />
        ) : null}
        {tab === "dev" && scan ? <DevJunk {...tabProps} /> : null}
        {tab === "large" && scan ? <LargeFiles {...tabProps} /> : null}
        {tab === "dupes" && scan ? <Duplicates {...tabProps} /> : null}
        {tab === "apps" ? <InstalledApps {...tabProps} /> : null}
      </div>
    </section>
  );
}
function AddedPaths({
  items,
  selected,
  measuring,
  permanent,
  busy,
  onToggle,
  onPermanentChange,
  onRemove,
  onReveal,
}: {
  items: AddedPath[];
  selected: Set<string>;
  measuring: boolean;
  permanent: boolean;
  busy: boolean;
  onToggle: (key: string) => void;
  onPermanentChange: (permanent: boolean) => void;
  onRemove: () => void;
  onReveal: (path: string) => void;
}) {
  const chosen = items.filter((item) => selected.has(pathKey(item.path)));
  const bytes = chosen.reduce((sum, item) => sum + item.size, 0);

  return (
    <section id="storage-added" className="flex max-h-72 shrink-0 flex-col border-b border-zinc-800">
      <div id="storage-added-list" className="min-h-0 overflow-auto px-4 py-3">
        <h2 id="storage-added-title" className="text-sm font-medium text-zinc-100">
          Files you added
        </h2>
        <p id="storage-added-note" className="mt-0.5 text-xs text-zinc-500">
          You picked these. Nothing is removed until you confirm.
        </p>
        {measuring && items.length === 0 ? (
          <p id="storage-added-measuring" className="mt-2 text-sm text-zinc-500">
            Measuring the files you chose.
          </p>
        ) : (
          <ul id="storage-added-items" className="mt-2 flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800">
            {items.map((item) => {
              const key = pathKey(item.path);
              const base = `storage-added-item-${pathId(item.path)}`;
              return (
                <li id={base} key={key} className="flex items-start gap-3 px-3 py-2">
                  <input
                    id={`${base}-checkbox`}
                    type="checkbox"
                    className="mt-1"
                    aria-label={`Remove ${baseName(item.path)}`}
                    disabled={busy}
                    checked={selected.has(key)}
                    onChange={() => onToggle(key)}
                  />
                  <div id={`${base}-text`} className="min-w-0 flex-1">
                    <span id={`${base}-label`} className="text-sm text-zinc-100">
                      {baseName(item.path)}
                    </span>
                    <p id={`${base}-description`} className="mt-0.5 text-xs text-zinc-400">
                      {item.folder
                        ? "You chose this folder and everything inside it."
                        : "You chose this file."}
                    </p>
                    <p id={`${base}-path`} className="mt-0.5 truncate text-xs text-zinc-600" title={item.path}>
                      {item.path}
                    </p>
                  </div>
                  <div id={`${base}-numbers`} className="flex shrink-0 flex-col items-end gap-1">
                    <span id={`${base}-size`} className="text-sm font-medium text-zinc-200 tabular-nums">
                      {formatBytes(item.size)}
                    </span>
                    <span id={`${base}-files`} className="text-xs text-zinc-500 tabular-nums">
                      {plural(item.files, "file")}
                    </span>
                    <Button id={`${base}-reveal`} variant="ghost" size="xs" onClick={() => onReveal(item.path)}>
                      Show
                    </Button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </div>
      <SelectionBar
        id="storage-added-selection"
        count={chosen.length}
        bytes={bytes}
        noun="item"
        permanent={permanent}
        onPermanentChange={onPermanentChange}
        busy={busy || measuring}
        hint={permanent ? "These will not go to the Recycle Bin." : "These go to the Recycle Bin."}
        onRemove={onRemove}
      />
    </section>
  );
}

function ScanLine({
  progress,
  scanning,
  scan,
  isAdmin,
  drive,
  onScan,
}: {
  progress: ScanProgress | null;
  scanning: boolean;
  scan: ScanStatus["scans"][number] | undefined;
  isAdmin: boolean;
  drive: string;
  onScan: () => void;
}) {
  if (scanning && progress) {
    return (
      <div id="storage-scan-line" className="flex min-w-0 flex-1 flex-col text-xs">
        <span id="storage-scan-line-counts" className="text-zinc-300 tabular-nums">
          {progress.method === "mft" ? "Reading the Master File Table" : "Walking every folder"} ·{" "}
          {formatCount(progress.files)} files · {formatBytes(progress.bytes)} · {formatDuration(progress.elapsedMs)}
        </span>
        <span id="storage-scan-line-path" className="truncate text-zinc-500" title={progress.currentPath}>
          {progress.currentPath}
        </span>
      </div>
    );
  }
  if (scan) {
    return (
      <div id="storage-scan-line" className="flex min-w-0 flex-1 flex-col text-xs">
        <span id="storage-scan-line-done" className="text-zinc-400">
          Scanned at {new Date(scan.scannedAt * 1000).toLocaleTimeString()} with{" "}
          {scan.method === "mft" ? "the Master File Table" : "a folder walk"} in {formatDuration(scan.durationMs)} ·{" "}
          {formatCount(scan.files)} files · {formatBytes(scan.size)}
          {scan.excluded > 0 ? ` · ${plural(scan.excluded, "item")} left out by exclude rules` : ""}
        </span>
        {scan.rulesOutdated ? (
          <span id="storage-scan-line-outdated" className="text-amber-400">
            The exclude rules changed since this scan. What they now leave out is gone from the results, but anything
            they no longer leave out needs a new scan.{" "}
            <Button id="storage-scan-line-rescan" variant="link" size="xs" onClick={onScan}>
              Scan again
            </Button>
          </span>
        ) : null}
        {scan.note ? (
          <span id="storage-scan-line-note" className="text-amber-400">
            {scan.note}
          </span>
        ) : null}
        {scan.unreadable > 0 && !isAdmin ? (
          <span id="storage-scan-line-unreadable" className="text-amber-400">
            {formatCount(scan.unreadable)} folders could not be read. Restart as administrator to include them.
          </span>
        ) : null}
      </div>
    );
  }
  return (
    <span id="storage-scan-line-idle" className="text-xs text-zinc-500">
      {drive} has not been scanned yet.{" "}
      {isAdmin
        ? "Running as administrator, so an NTFS drive scans in seconds."
        : "A folder walk of a full drive takes a minute or two."}
    </span>
  );
}

function ScanBar({ progress, used }: { progress: ScanProgress; used: number }) {
  const percent = used > 0 ? Math.min(99, Math.round((progress.bytes / used) * 100)) : 0;
  return (
    <div id="storage-scan-bar" className="h-1.5 overflow-hidden rounded-full bg-zinc-800" title={`About ${percent}% of the used space`}>
      <div
        id="storage-scan-bar-fill"
        className="h-full rounded-full bg-sky-500 transition-[width] duration-300"
        style={{ width: `${Math.max(2, percent)}%` }}
      />
    </div>
  );
}

function NeedsScan({ drive, scanning, onScan }: { drive: string; scanning: boolean; onScan: () => void }) {
  return (
    <div id="storage-needs-scan" className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
      <HardDrive id="storage-needs-scan-icon" className="size-8 text-zinc-600" aria-hidden="true" />
      <p id="storage-needs-scan-text" className="max-w-md text-sm text-zinc-400">
        {scanning
          ? "The scan is still running. This view fills in when it finishes."
          : `This view reads the scan of ${drive}. Scan the drive to see it.`}
      </p>
      {scanning ? null : (
        <Button id="storage-needs-scan-button" variant="primary" size="sm" onClick={onScan}>
          Scan {drive}
        </Button>
      )}
    </div>
  );
}

function RemoveReport({ result }: { result: RemoveResult }) {
  const [open, setOpen] = useState(false);
  const [holders, setHolders] = useState<Record<string, string>>({});
  const shown = open ? result.failed : result.failed.slice(0, 3);

  async function whoHas(path: string) {
    try {
      const found = await fileLockers(path);
      setHolders((current) => ({
        ...current,
        [path]: found.length > 0 ? `Open in ${found.map((each) => each.appName || each.name).join(", ")}` : "No program has it open.",
      }));
    } catch (caught) {
      setHolders((current) => ({ ...current, [path]: messageOf(caught) }));
    }
  }

  return (
    <ul id="storage-failures" className="mt-1.5 flex flex-col gap-1 text-xs text-zinc-300">
      {shown.map((failure, index) => (
        <li id={`storage-failure-${index}`} key={failure.path} className="flex flex-wrap items-center gap-x-2">
          <button
            id={`storage-failure-${index}-path`}
            type="button"
            className="max-w-[28rem] truncate text-left text-zinc-200 hover:underline"
            title={failure.path}
            onClick={() => void revealPath(failure.path)}
          >
            {failure.path}
          </button>
          <span id={`storage-failure-${index}-reason`} className="text-zinc-500">
            {failure.reason}
          </span>
          {holders[failure.path] ? (
            <span id={`storage-failure-${index}-holders`} className="text-amber-300">
              {holders[failure.path]}
            </span>
          ) : (
            <Button id={`storage-failure-${index}-who`} variant="link" size="xs" onClick={() => void whoHas(failure.path)}>
              Who is using this?
            </Button>
          )}
        </li>
      ))}
      {result.failed.length > 3 ? (
        <li id="storage-failures-more">
          <Button id="storage-failures-toggle" variant="link" size="xs" onClick={() => setOpen(!open)}>
            {open ? "Show fewer" : `Show all ${result.failedCount}`}
          </Button>
        </li>
      ) : null}
    </ul>
  );
}
