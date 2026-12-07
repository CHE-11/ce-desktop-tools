import { Plus, Radar } from "lucide-react";
import { useMemo, useState } from "react";
import type { EnvScope, PathDiscovery, PathSuggestion, PathSuggestionReason } from "../../../../../types/env-editor";
import { cn } from "../../../lib/cn";
import { Button } from "../../Button";

interface PathScanListProps {
  discovery: PathDiscovery | null;
  scanning: boolean;
  filter: string;
  saving: boolean;
  findOnPath: (expanded: string) => EnvScope | null;
  onAdd: (dir: string, label: string) => void;
  onScan: () => void;
}

const REASON_LABELS: Record<PathSuggestionReason, string> = {
  binFolder: "bin folder",
  commandShims: "command scripts",
  cliPrograms: "CLI programs",
};

const VISIBLE_COMMANDS = 8;

function commandStem(name: string) {
  const dot = name.lastIndexOf(".");
  return (dot > 0 ? name.slice(0, dot) : name).toLowerCase();
}

export function PathScanList({ discovery, scanning, filter, saving, findOnPath, onAdd, onScan }: PathScanListProps) {
  const [showCovered, setShowCovered] = useState(false);

  const needle = filter.trim().toLowerCase();

  const visible = useMemo(() => {
    if (!discovery) {
      return [];
    }
    const matches = (suggestion: PathSuggestion) =>
      !needle ||
      suggestion.label.toLowerCase().includes(needle) ||
      suggestion.expanded.toLowerCase().includes(needle) ||
      suggestion.commands.some((name) => name.toLowerCase().includes(needle));
    return discovery.suggestions.filter(
      (suggestion) => (showCovered || suggestion.newCommandCount > 0 || needle !== "") && matches(suggestion),
    );
  }, [discovery, needle, showCovered]);

  const coveredCount = discovery?.suggestions.filter((suggestion) => suggestion.newCommandCount === 0).length ?? 0;

  if (!discovery) {
    return (
      <div id="env-scan-empty" className="flex flex-1 flex-col items-center justify-center gap-2 py-6 text-xs text-zinc-400">
        <Radar id="env-scan-empty-icon" className={cn("size-6 text-sky-400", scanning && "animate-pulse")} aria-hidden="true" />
        {scanning ? (
          <p id="env-scan-empty-text">Looking through Program Files, AppData and your home folder for command-line tools...</p>
        ) : (
          <>
            <p id="env-scan-empty-text">Find installed tools whose folders are not on PATH yet.</p>
            <Button id="env-scan-start" variant="primary" size="sm" onClick={onScan}>
              <Radar id="env-scan-start-icon" className="size-3.5" aria-hidden="true" />
              Scan this PC
            </Button>
          </>
        )}
      </div>
    );
  }

  return (
    <>
      <div id="env-scan-summary" className="flex flex-wrap items-center gap-2 text-[11px] text-zinc-400">
        <span id="env-scan-summary-text">
          {scanning
            ? "Scanning again..."
            : `Checked ${discovery.scannedDirs.toLocaleString()} folders in ${(discovery.elapsedMs / 1000).toFixed(1)}s. Found ${discovery.suggestions.length} folders with programs that are not on PATH.`}
          {discovery.truncated ? " The scan stopped early, so some folders were skipped." : ""}
        </span>
        {coveredCount > 0 ? (
          <label id="env-scan-covered-label" className="ml-auto flex items-center gap-1.5">
            <input
              id="env-scan-covered"
              type="checkbox"
              checked={showCovered}
              onChange={(event) => setShowCovered(event.target.checked)}
            />
            Show {coveredCount} folders whose commands already work
          </label>
        ) : null}
      </div>

      <ul id="env-scan-list" className="grid min-h-0 grid-cols-1 gap-1 overflow-y-auto lg:grid-cols-2">
        {visible.length === 0 ? (
          <li id="env-scan-none" className="py-3 text-xs text-zinc-500">
            {needle
              ? `No scanned folder has a program matching "${filter.trim()}". It may be installed somewhere the scan does not look; use Browse folder to add it.`
              : "Every tool the scan found is already reachable from PATH."}
          </li>
        ) : (
          visible.map((suggestion, index) => {
            const rowId = `env-scan-${index}`;
            const onPath = findOnPath(suggestion.expanded);
            const newStems = new Set(suggestion.newCommands.map(commandStem));
            const matching = needle ? suggestion.commands.filter((name) => name.toLowerCase().includes(needle)) : [];
            const shown = [...matching, ...suggestion.commands.filter((name) => !matching.includes(name))].slice(
              0,
              VISIBLE_COMMANDS,
            );
            const hidden = suggestion.commandCount - shown.length;

            return (
              <li
                id={rowId}
                key={suggestion.expanded}
                className="flex items-center gap-2 rounded-md border border-zinc-800 bg-zinc-950/70 px-2.5 py-1.5"
              >
                <div id={`${rowId}-info`} className="min-w-0 flex-1">
                  <div id={`${rowId}-top`} className="flex flex-wrap items-center gap-1.5">
                    <span id={`${rowId}-label`} className="text-xs font-semibold text-zinc-100">
                      {suggestion.label}
                    </span>
                    {onPath ? (
                      <span id={`${rowId}-status`} className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] text-emerald-300">
                        On {onPath === "user" ? "User" : "System"} PATH
                      </span>
                    ) : suggestion.newCommandCount > 0 ? (
                      <span id={`${rowId}-status`} className="rounded bg-sky-500/15 px-1.5 py-0.5 text-[10px] text-sky-300">
                        {suggestion.newCommandCount} new {suggestion.newCommandCount === 1 ? "command" : "commands"}
                      </span>
                    ) : (
                      <span id={`${rowId}-status`} className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-400">
                        Commands already on PATH
                      </span>
                    )}
                    <span id={`${rowId}-source`} className="text-[10px] text-zinc-500">
                      {suggestion.source} · {REASON_LABELS[suggestion.reason]}
                    </span>
                  </div>
                  <p id={`${rowId}-dir`} className="truncate font-mono text-[11px] text-zinc-400" title={suggestion.expanded}>
                    {suggestion.dir}
                  </p>
                  <div id={`${rowId}-commands`} className="mt-0.5 flex flex-wrap gap-1">
                    {shown.map((name) => (
                      <span
                        id={`${rowId}-command-${name}`}
                        key={name}
                        className={cn(
                          "rounded px-1 font-mono text-[10px]",
                          matching.includes(name)
                            ? "bg-amber-500/20 text-amber-200"
                            : newStems.has(commandStem(name))
                              ? "bg-sky-500/10 text-sky-200"
                              : "bg-zinc-800 text-zinc-500",
                        )}
                      >
                        {name}
                      </span>
                    ))}
                    {hidden > 0 ? (
                      <span id={`${rowId}-commands-more`} className="text-[10px] text-zinc-500" title={suggestion.commands.join(", ")}>
                        +{hidden} more
                      </span>
                    ) : null}
                  </div>
                </div>
                <Button
                  id={`${rowId}-add`}
                  variant={onPath ? "outline" : "primary"}
                  size="sm"
                  disabled={saving || onPath !== null}
                  title={onPath ? "Already on PATH" : `Add ${suggestion.dir} to User PATH`}
                  onClick={() => onAdd(suggestion.dir, suggestion.label)}
                >
                  <Plus id={`${rowId}-add-icon`} className="size-3.5" aria-hidden="true" />
                  Add
                </Button>
              </li>
            );
          })
        )}
      </ul>
    </>
  );
}
