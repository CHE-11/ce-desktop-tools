import { FolderOpen, Plus, RefreshCw, Search, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { EnvScope, EnvSnapshot, PathCheck } from "../../../../../types/env-editor";
import { cn } from "../../../lib/cn";
import { envEditorCheckPaths } from "../../../lib/env-editor-client";
import { messageOf } from "../../../lib/message";
import { Button } from "../../Button";
import { PATH_PRESETS } from "./path-presets";

interface PathPresetPanelProps {
  snapshot: EnvSnapshot | null;
  saving: boolean;
  findOnPath: (expanded: string) => EnvScope | null;
  onAdd: (dir: string, label: string) => void;
  onBrowse: () => void;
  onClose: () => void;
  onError: (text: string) => void;
}

type PresetStatus = "user" | "system" | "missing" | "ready" | "checking";

const STATUS_META: Record<PresetStatus, { label: string; className: string }> = {
  user: { label: "On User PATH", className: "bg-emerald-500/15 text-emerald-300" },
  system: { label: "On System PATH", className: "bg-emerald-500/15 text-emerald-300" },
  missing: { label: "Not installed", className: "bg-zinc-800 text-zinc-500" },
  ready: { label: "Ready", className: "bg-sky-500/15 text-sky-300" },
  checking: { label: "Checking...", className: "bg-zinc-800 text-zinc-400" },
};

export function PathPresetPanel({ snapshot, saving, findOnPath, onAdd, onBrowse, onClose, onError }: PathPresetPanelProps) {
  const [checks, setChecks] = useState<Map<string, PathCheck>>(() => new Map());
  const [checking, setChecking] = useState(false);
  const [filter, setFilter] = useState("");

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

  useEffect(() => {
    void runChecks();
  }, [runChecks, snapshot]);

  const visiblePresets = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    if (!needle) {
      return PATH_PRESETS;
    }
    return PATH_PRESETS.filter(
      (preset) =>
        preset.label.toLowerCase().includes(needle) ||
        preset.id.includes(needle) ||
        preset.dir.toLowerCase().includes(needle) ||
        (preset.marker?.toLowerCase().includes(needle) ?? false),
    );
  }, [filter]);

  return (
    <div
      id="env-preset-panel"
      className="flex max-h-[45vh] flex-col gap-2 border-b border-sky-900/60 bg-sky-950/20 px-4 py-2.5"
    >
      <div id="env-preset-header" className="flex flex-wrap items-center gap-2">
        <span id="env-preset-title" className="text-xs font-semibold tracking-wide text-sky-200 uppercase">
          Add a tool to User PATH
        </span>
        <div id="env-preset-filter-wrap" className="relative w-60">
          <Search
            id="env-preset-filter-icon"
            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="env-preset-filter"
            value={filter}
            placeholder="Filter tools"
            onChange={(event) => setFilter(event.target.value)}
            className="h-7 w-full rounded-md border border-zinc-700 bg-zinc-950 pr-2 pl-8 text-xs text-zinc-100 placeholder:text-zinc-500"
          />
        </div>
        <div id="env-preset-header-actions" className="ml-auto flex items-center gap-1">
          <Button id="env-preset-browse" variant="outline" size="sm" disabled={saving} onClick={onBrowse}>
            <FolderOpen id="env-preset-browse-icon" className="size-3.5" aria-hidden="true" />
            Browse folder...
          </Button>
          <Button
            id="env-preset-recheck"
            variant="ghost"
            size="sm"
            disabled={checking}
            title="Check the folders again"
            onClick={() => void runChecks()}
          >
            <RefreshCw id="env-preset-recheck-icon" className={cn("size-3.5", checking && "animate-spin")} aria-hidden="true" />
          </Button>
          <Button id="env-preset-close" variant="ghost" size="sm" title="Close" onClick={onClose}>
            <X id="env-preset-close-icon" className="size-4" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <ul id="env-preset-list" className="grid min-h-0 grid-cols-1 gap-1 overflow-y-auto lg:grid-cols-2">
        {visiblePresets.length === 0 ? (
          <li id="env-preset-empty" className="py-3 text-xs text-zinc-500">
            No tools match "{filter.trim()}". Use Browse folder to add any other folder.
          </li>
        ) : (
          visiblePresets.map((preset) => {
            const check = checks.get(preset.dir);
            const onPath = check ? findOnPath(check.expanded) : null;
            const status: PresetStatus = !check
              ? "checking"
              : onPath
                ? onPath
                : check.exists
                  ? "ready"
                  : "missing";
            const meta = STATUS_META[status];
            const rowId = `env-preset-${preset.id}`;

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
                          check?.markerExists ? "bg-emerald-500/15 text-emerald-300" : "bg-amber-500/15 text-amber-300",
                        )}
                      >
                        {check?.markerExists ? `${preset.marker} found` : `${preset.marker} not found`}
                      </span>
                    ) : null}
                  </div>
                  <p id={`${rowId}-dir`} className="truncate font-mono text-[11px] text-zinc-400" title={check?.expanded ?? preset.dir}>
                    {preset.dir}
                  </p>
                  {check && check.expanded !== preset.dir ? (
                    <p id={`${rowId}-expanded`} className="truncate font-mono text-[11px] text-zinc-500" title={check.expanded}>
                      → {check.expanded}
                    </p>
                  ) : null}
                </div>
                <Button
                  id={`${rowId}-add`}
                  variant={status === "ready" ? "primary" : "outline"}
                  size="sm"
                  disabled={saving || status !== "ready"}
                  title={
                    status === "missing"
                      ? "This folder does not exist yet. Install the tool first."
                      : status === "user" || status === "system"
                        ? "Already on PATH"
                        : `Add ${preset.dir} to User PATH`
                  }
                  onClick={() => onAdd(preset.dir, preset.label)}
                >
                  <Plus id={`${rowId}-add-icon`} className="size-3.5" aria-hidden="true" />
                  Add
                </Button>
              </li>
            );
          })
        )}
      </ul>
    </div>
  );
}
