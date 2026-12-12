import type { SystemSnapshot } from "../../../../../types/system-optimizer";
import { cn } from "../../../lib/cn";
import { formatBytes, formatCount, formatPercent, formatUptime, slug } from "./system-optimizer-format";

type OverviewTabProps = {
  snapshot: SystemSnapshot;
};

export function OverviewTab({ snapshot }: OverviewTabProps) {
  return (
    <div id="system-optimizer-overview" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      <div id="system-optimizer-overview-cards" className="grid gap-3 md:grid-cols-2 xl:grid-cols-4">
        <article id="system-optimizer-card-windows" className="rounded-md border border-zinc-800 bg-zinc-900/50 p-3">
          <h2 id="system-optimizer-card-windows-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            Windows
          </h2>
          <p id="system-optimizer-card-windows-value" className="mt-1 text-sm text-zinc-100">
            {snapshot.windows.productName} {snapshot.windows.displayVersion}
          </p>
          <p id="system-optimizer-card-windows-build" className="mt-1 text-xs text-zinc-400">
            Build {snapshot.windows.currentBuild}.{snapshot.windows.ubr} · up {formatUptime(snapshot.windows.uptimeSeconds)}
          </p>
        </article>
        <article id="system-optimizer-card-memory" className="rounded-md border border-zinc-800 bg-zinc-900/50 p-3">
          <h2 id="system-optimizer-card-memory-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            Memory
          </h2>
          <p id="system-optimizer-card-memory-value" className="mt-1 text-sm text-zinc-100">
            {formatBytes(snapshot.memory.availableBytes)} free of {formatBytes(snapshot.memory.installedBytes)}
          </p>
          <p id="system-optimizer-card-memory-commit" className="mt-1 text-xs text-zinc-400">
            Commit {formatPercent(snapshot.memory.commitPercent)}
          </p>
        </article>
        <article id="system-optimizer-card-cpu" className="rounded-md border border-zinc-800 bg-zinc-900/50 p-3">
          <h2 id="system-optimizer-card-cpu-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            CPU and disk
          </h2>
          <p id="system-optimizer-card-cpu-value" className="mt-1 text-sm text-zinc-100">
            CPU {formatPercent(snapshot.cpu.percent)} · {snapshot.cpu.cores} cores
          </p>
          <p id="system-optimizer-card-cpu-disk" className="mt-1 text-xs text-zinc-400">
            Disk busy {formatPercent(snapshot.pagefile.diskBusyPercent)} · queue {snapshot.pagefile.diskQueue.toFixed(1)}
          </p>
        </article>
        <article id="system-optimizer-card-leaks" className="rounded-md border border-zinc-800 bg-zinc-900/50 p-3">
          <h2 id="system-optimizer-card-leaks-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            Process objects
          </h2>
          <p id="system-optimizer-card-leaks-value" className="mt-1 text-sm text-zinc-100">
            {snapshot.leaks.poolOk ? `${formatCount(snapshot.leaks.zombies)} zombies` : "Pool tags unavailable"}
          </p>
          <p id="system-optimizer-card-leaks-detail" className="mt-1 text-xs text-zinc-400">
            {snapshot.leaks.poolOk
              ? `${formatCount(snapshot.leaks.procObjects)} kernel objects · ${formatCount(snapshot.leaks.liveProcesses)} running`
              : snapshot.leaks.poolError}
          </p>
        </article>
      </div>

      <section id="system-optimizer-findings">
        <h2 id="system-optimizer-findings-title" className="text-sm font-medium text-zinc-100">
          Findings
        </h2>
        <ul id="system-optimizer-findings-list" className="mt-2 flex flex-col gap-2">
          {snapshot.findings.map((finding, index) => (
            <li
              id={`system-optimizer-finding-${index}`}
              key={`${finding.title}-${index}`}
              className={cn(
                "rounded-md border px-3 py-2",
                finding.severity === "warning"
                  ? "border-amber-900 bg-amber-950/30"
                  : finding.severity === "ok"
                    ? "border-emerald-900 bg-emerald-950/20"
                    : "border-zinc-800 bg-zinc-900/40",
              )}
            >
              <p id={`system-optimizer-finding-${index}-title`} className="text-sm font-medium text-zinc-100">
                {finding.title}
              </p>
              <p id={`system-optimizer-finding-${index}-detail`} className="mt-1 text-sm text-zinc-400">
                {finding.detail}
              </p>
              <p id={`system-optimizer-finding-${index}-next`} className="mt-1 text-xs text-zinc-500">
                {finding.nextStep}
              </p>
            </li>
          ))}
        </ul>
      </section>

      <section id="system-optimizer-drives">
        <h2 id="system-optimizer-drives-title" className="text-sm font-medium text-zinc-100">
          Drives
        </h2>
        <ul id="system-optimizer-drives-list" className="mt-2 grid gap-2 md:grid-cols-2">
          {snapshot.drives.map((drive) => (
            <li id={`system-optimizer-drive-${slug(drive.letter)}`} key={drive.letter} className="rounded-md border border-zinc-800 px-3 py-2 text-sm text-zinc-300">
              <span id={`system-optimizer-drive-${slug(drive.letter)}-name`}>
                {drive.letter} {drive.label || "Local disk"}
              </span>
              <span id={`system-optimizer-drive-${slug(drive.letter)}-space`} className="mt-1 block text-xs text-zinc-500">
                {formatBytes(drive.free)} free of {formatBytes(drive.total)}
              </span>
            </li>
          ))}
        </ul>
      </section>

      {snapshot.notes.length > 0 ? (
        <section id="system-optimizer-notes">
          <h2 id="system-optimizer-notes-title" className="text-sm font-medium text-zinc-100">
            Notes
          </h2>
          <ul id="system-optimizer-notes-list" className="mt-2 list-disc pl-5 text-sm text-zinc-400">
            {snapshot.notes.map((note, index) => (
              <li id={`system-optimizer-note-${index}`} key={`${note}-${index}`}>
                {note}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}
