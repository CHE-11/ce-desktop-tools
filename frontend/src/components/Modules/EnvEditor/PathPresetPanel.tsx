import { FolderOpen, ListChecks, RefreshCw, Radar, Search, ShieldAlert, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  EnvScope,
  EnvSnapshot,
  PathCheck,
  PathDiscovery,
  PathPreset,
  PathPresetCategory,
} from "../../../../../types/env-editor";
import { cn } from "../../../lib/cn";
import { envEditorCheckPaths, envEditorDiscoverPaths } from "../../../lib/env-editor-client";
import { messageOf } from "../../../lib/message";
import { Button } from "../../Button";
import { AddToPathButtons } from "./AddToPathButtons";
import { PATH_PRESET_CATEGORIES, PATH_PRESETS } from "./path-presets";
import { PathScanList } from "./PathScanList";

interface PathPresetPanelProps {
  snapshot: EnvSnapshot | null;
  saving: boolean;
  findOnPath: (expanded: string) => EnvScope | null;
  onAdd: (scope: EnvScope, dir: string, label: string) => void;
  onBrowse: (scope: EnvScope) => void;
  onClose: () => void;
  onError: (text: string) => void;
}

type PanelMode = "common" | "scan";
type PresetStatus = "user" | "system" | "missing" | "ready" | "checking";

const STATUS_META: Record<PresetStatus, { label: string; className: string; rank: number }> = {
  ready: { label: "Ready", className: "bg-sky-500/15 text-sky-300", rank: 0 },
  user: { label: "On User PATH", className: "bg-emerald-500/15 text-emerald-300", rank: 1 },
  system: { label: "On System PATH", className: "bg-emerald-500/15 text-emerald-300", rank: 1 },
  checking: { label: "Checking...", className: "bg-zinc-800 text-zinc-400", rank: 2 },
  missing: { label: "Not installed", className: "bg-zinc-800 text-zinc-500", rank: 3 },
};

const CATEGORY_LABELS = new Map(PATH_PRESET_CATEGORIES.map((category) => [category.id, category.label]));

function presetStatus(check: PathCheck | undefined, findOnPath: (expanded: string) => EnvScope | null): PresetStatus {
  if (!check) {
    return "checking";
  }
  const onPath = findOnPath(check.expanded);
  if (onPath) {
    return onPath;
  }
  return check.exists ? "ready" : "missing";
}

export function PathPresetPanel({ snapshot, saving, findOnPath, onAdd, onBrowse, onClose, onError }: PathPresetPanelProps) {
  const [mode, setMode] = useState<PanelMode>("common");
  const [checks, setChecks] = useState<Map<string, PathCheck>>(() => new Map());
  const [checking, setChecking] = useState(false);
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState<PathPresetCategory | "all">("all");
  const [installedOnly, setInstalledOnly] = useState(false);
  const [discovery, setDiscovery] = useState<PathDiscovery | null>(null);
  const [scanning, setScanning] = useState(false);

  const runChecks = useCallback(async () => {
    setChecking(true);
    try {
      const results = await envEditorCheckPaths(
        PATH_PRESETS.map((preset) => ({ dir: preset.dir, marker: preset.marker ?? null })),
      );
      setChecks(new Map(results.map((result) => [result.dir, result])));
    } catch (caught) {
      onError(messageOf(caught));
    } finally {
      setChecking(false);
    }
  }, [onError]);

  const runScan = useCallback(async () => {
    setScanning(true);
    try {
      setDiscovery(await envEditorDiscoverPaths());
    } catch (caught) {
      onError(messageOf(caught));
    } finally {
      setScanning(false);
    }
  }, [onError]);

  useEffect(() => {
    void runChecks();
  }, [runChecks, snapshot]);

  const selectMode = (next: PanelMode) => {
    setMode(next);
    if (next === "scan" && !discovery && !scanning) {
      void runScan();
    }
  };

  const statuses = useMemo(
    () => new Map(PATH_PRESETS.map((preset) => [preset.id, presetStatus(checks.get(preset.dir), findOnPath)])),
    [checks, findOnPath],
  );

  const categoryCounts = useMemo(() => {
    const counts = new Map<PathPresetCategory, number>();
    for (const preset of PATH_PRESETS) {
      if (statuses.get(preset.id) === "ready") {
        counts.set(preset.category, (counts.get(preset.category) ?? 0) + 1);
      }
    }
    return counts;
  }, [statuses]);

  const visiblePresets = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const matches = (preset: PathPreset) =>
      !needle ||
      preset.label.toLowerCase().includes(needle) ||
      preset.id.includes(needle) ||
      preset.dir.toLowerCase().includes(needle) ||
      (preset.marker?.toLowerCase().includes(needle) ?? false);

    return PATH_PRESETS.filter(
      (preset) =>
        (category === "all" || preset.category === category) &&
        (!installedOnly || statuses.get(preset.id) !== "missing") &&
        matches(preset),
    ).sort(
      (a, b) =>
        STATUS_META[statuses.get(a.id) ?? "checking"].rank - STATUS_META[statuses.get(b.id) ?? "checking"].rank,
    );
  }, [category, filter, installedOnly, statuses]);

  const readyCount = useMemo(() => [...statuses.values()].filter((status) => status === "ready").length, [statuses]);
  const isAdmin = snapshot?.isAdmin ?? false;

  return (
    <div
      id="env-preset-panel"
      className="flex min-h-0 flex-1 flex-col gap-2 border-b border-sky-900/60 bg-sky-950/20 px-4 py-2.5"
    >
      <div id="env-preset-header" className="flex flex-wrap items-center gap-2">
        <span id="env-preset-title" className="text-xs font-semibold tracking-wide text-sky-200 uppercase">
          Add a tool to PATH
        </span>
        <div
          id="env-preset-modes"
          role="tablist"
          aria-label="Ways to find tools"
          className="flex items-center rounded-md border border-zinc-800 bg-zinc-900/60 p-0.5 text-xs"
        >
          {(
            [
              { id: "common", label: `Common tools${readyCount ? ` (${readyCount} ready)` : ""}`, icon: ListChecks },
              {
                id: "scan",
                label: `Scan this PC${discovery ? ` (${discovery.suggestions.length})` : ""}`,
                icon: Radar,
              },
            ] as const
          ).map((entry) => {
            const Icon = entry.icon;
            return (
              <button
                id={`env-preset-mode-${entry.id}`}
                key={entry.id}
                type="button"
                role="tab"
                aria-selected={mode === entry.id}
                onClick={() => selectMode(entry.id)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded px-2.5 py-1 transition-colors",
                  mode === entry.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
                )}
              >
                <Icon id={`env-preset-mode-${entry.id}-icon`} className="size-3.5" aria-hidden="true" />
                {entry.label}
              </button>
            );
          })}
        </div>
        <div id="env-preset-filter-wrap" className="relative w-64">
          <Search
            id="env-preset-filter-icon"
            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="env-preset-filter"
            value={filter}
            placeholder={mode === "scan" ? "Find a command, e.g. python or psql" : "Filter tools"}
            onChange={(event) => setFilter(event.target.value)}
            className="h-7 w-full rounded-md border border-zinc-700 bg-zinc-950 pr-2 pl-8 text-xs text-zinc-100 placeholder:text-zinc-500"
          />
        </div>
        <div id="env-preset-header-actions" className="ml-auto flex items-center gap-1">
          <Button
            id="env-preset-browse-user"
            variant="outline"
            size="sm"
            disabled={saving}
            title="Pick a folder and add it to User PATH"
            onClick={() => onBrowse("user")}
          >
            <FolderOpen id="env-preset-browse-user-icon" className="size-3.5" aria-hidden="true" />
            Browse to User...
          </Button>
          <Button
            id="env-preset-browse-system"
            variant="outline"
            size="sm"
            disabled={saving || !isAdmin}
            title={isAdmin ? "Pick a folder and add it to System PATH" : "Restart as administrator to edit System PATH"}
            onClick={() => onBrowse("system")}
          >
            {isAdmin ? (
              <FolderOpen id="env-preset-browse-system-icon" className="size-3.5" aria-hidden="true" />
            ) : (
              <ShieldAlert id="env-preset-browse-system-icon" className="size-3.5" aria-hidden="true" />
            )}
            Browse to System...
          </Button>
          <Button
            id="env-preset-recheck"
            variant="ghost"
            size="sm"
            disabled={mode === "scan" ? scanning : checking}
            title={mode === "scan" ? "Scan this PC again" : "Check the folders again"}
            onClick={() => void (mode === "scan" ? runScan() : runChecks())}
          >
            <RefreshCw
              id="env-preset-recheck-icon"
              className={cn("size-3.5", (mode === "scan" ? scanning : checking) && "animate-spin")}
              aria-hidden="true"
            />
          </Button>
          <Button id="env-preset-close" variant="ghost" size="sm" title="Close" onClick={onClose}>
            <X id="env-preset-close-icon" className="size-4" aria-hidden="true" />
          </Button>
        </div>
      </div>

      {mode === "scan" ? (
        <PathScanList
          discovery={discovery}
          scanning={scanning}
          filter={filter}
          saving={saving}
          isAdmin={isAdmin}
          findOnPath={findOnPath}
          onAdd={onAdd}
          onScan={() => void runScan()}
        />
      ) : (
        <>
          <div id="env-preset-categories" className="flex flex-wrap items-center gap-1">
            {[{ id: "all" as const, label: "All" }, ...PATH_PRESET_CATEGORIES].map((entry) => {
              const count = entry.id === "all" ? readyCount : (categoryCounts.get(entry.id) ?? 0);
              return (
                <button
                  id={`env-preset-category-${entry.id}`}
                  key={entry.id}
                  type="button"
                  onClick={() => setCategory(entry.id)}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] transition-colors",
                    category === entry.id
                      ? "border-sky-600 bg-sky-500/15 font-medium text-sky-200"
                      : "border-zinc-800 bg-zinc-900/60 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200",
                  )}
                >
                  {entry.label}
                  {count > 0 ? (
                    <span id={`env-preset-category-${entry.id}-count`} className="rounded bg-sky-500/20 px-1 text-[10px] text-sky-200">
                      {count}
                    </span>
                  ) : null}
                </button>
              );
            })}
            <label id="env-preset-installed-label" className="ml-auto flex items-center gap-1.5 text-[11px] text-zinc-400">
              <input
                id="env-preset-installed"
                type="checkbox"
                checked={installedOnly}
                onChange={(event) => setInstalledOnly(event.target.checked)}
              />
              Installed only
            </label>
          </div>

          <ul id="env-preset-list" className="grid min-h-0 grid-cols-1 gap-1 overflow-y-auto lg:grid-cols-2">
            {visiblePresets.length === 0 ? (
              <li id="env-preset-empty" className="py-3 text-xs text-zinc-500">
                No tools match. Try Scan this PC to find other installed tools, or Browse to add any folder.
              </li>
            ) : (
              visiblePresets.map((preset) => {
                const check = checks.get(preset.dir);
                const status = statuses.get(preset.id) ?? "checking";
                const meta = STATUS_META[status];
                const rowId = `env-preset-${preset.id}`;
                const addDir = check?.resolvedDir ?? preset.dir;

                return (
                  <li
                    id={rowId}
                    key={preset.id}
                    className={cn(
                      "flex items-center gap-2 rounded-md border border-zinc-800 bg-zinc-950/70 px-2.5 py-1.5",
                      status === "missing" && "opacity-60",
                    )}
                  >
                    <div id={`${rowId}-info`} className="min-w-0 flex-1">
                      <div id={`${rowId}-top`} className="flex flex-wrap items-center gap-1.5">
                        <span id={`${rowId}-label`} className="text-xs font-semibold text-zinc-100">
                          {preset.label}
                        </span>
                        <span id={`${rowId}-status`} className={cn("rounded px-1.5 py-0.5 text-[10px]", meta.className)}>
                          {meta.label}
                        </span>
                        {status === "ready" && preset.marker && check?.markerExists !== null ? (
                          <span
                            id={`${rowId}-marker`}
                            className={cn(
                              "rounded px-1.5 py-0.5 text-[10px]",
                              check?.markerExists
                                ? "bg-emerald-500/15 text-emerald-300"
                                : "bg-amber-500/15 text-amber-300",
                            )}
                          >
                            {check?.markerExists ? `${preset.marker} found` : `${preset.marker} not found`}
                          </span>
                        ) : null}
                        {category === "all" ? (
                          <span id={`${rowId}-category`} className="text-[10px] text-zinc-500">
                            {CATEGORY_LABELS.get(preset.category)}
                          </span>
                        ) : null}
                      </div>
                      <p id={`${rowId}-dir`} className="truncate font-mono text-[11px] text-zinc-400" title={addDir}>
                        {addDir}
                      </p>
                      {check && check.expanded !== addDir ? (
                        <p
                          id={`${rowId}-expanded`}
                          className="truncate font-mono text-[11px] text-zinc-500"
                          title={check.expanded}
                        >
                          → {check.expanded}
                        </p>
                      ) : null}
                    </div>
                    <AddToPathButtons
                      id={`${rowId}-add`}
                      dir={addDir}
                      isAdmin={isAdmin}
                      saving={saving}
                      blockedReason={
                        status === "missing"
                          ? "This folder does not exist yet. Install the tool first."
                          : status === "user" || status === "system"
                            ? `Already on ${status === "user" ? "User" : "System"} PATH`
                            : status === "checking"
                              ? "Checking this folder..."
                              : null
                      }
                      onAdd={(scope) => onAdd(scope, addDir, preset.label)}
                    />
                  </li>
                );
              })
            )}
          </ul>
        </>
      )}
    </div>
  );
}
