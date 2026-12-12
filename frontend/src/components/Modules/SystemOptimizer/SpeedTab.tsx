import type { ProcessRow, SystemSnapshot } from "../../../../../types/system-optimizer";
import { formatBytes, formatCount, formatPercent } from "./system-optimizer-format";

type SpeedTabProps = {
  snapshot: SystemSnapshot;
};

function ProcessTable({ id, title, rows, metric }: { id: string; title: string; rows: ProcessRow[]; metric: (row: ProcessRow) => string }) {
  return (
    <section id={id}>
      <h2 id={`${id}-title`} className="text-sm font-medium text-zinc-100">
        {title}
      </h2>
      <table id={`${id}-table`} className="mt-2 w-full text-left text-xs">
        <thead id={`${id}-head`} className="text-zinc-500">
          <tr id={`${id}-head-row`}>
            <th id={`${id}-col-name`} className="py-1 pr-3 font-medium">
              Process
            </th>
            <th id={`${id}-col-pid`} className="py-1 pr-3 font-medium">
              PID
            </th>
            <th id={`${id}-col-metric`} className="py-1 pr-3 font-medium">
              Value
            </th>
            <th id={`${id}-col-handles`} className="py-1 pr-3 font-medium">
              Handles
            </th>
            <th id={`${id}-col-private`} className="py-1 font-medium">
              Private
            </th>
          </tr>
        </thead>
        <tbody id={`${id}-body`}>
          {rows.map((row) => (
            <tr id={`${id}-row-${row.pid}`} key={`${id}-${row.pid}`}>
              <td id={`${id}-row-${row.pid}-name`} className="py-1 pr-3 text-zinc-200">
                {row.name}
              </td>
              <td id={`${id}-row-${row.pid}-pid`} className="py-1 pr-3 text-zinc-400">
                {row.pid}
              </td>
              <td id={`${id}-row-${row.pid}-metric`} className="py-1 pr-3 text-zinc-300">
                {metric(row)}
              </td>
              <td id={`${id}-row-${row.pid}-handles`} className="py-1 pr-3 text-zinc-400">
                {formatCount(row.handles)}
              </td>
              <td id={`${id}-row-${row.pid}-private`} className="py-1 text-zinc-400">
                {formatBytes(row.privateBytes)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

export function SpeedTab({ snapshot }: SpeedTabProps) {
  return (
    <div id="system-optimizer-speed" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      <section id="system-optimizer-speed-memory" className="rounded-md border border-zinc-800 p-3">
        <h2 id="system-optimizer-speed-memory-title" className="text-sm font-medium text-zinc-100">
          Memory pressure
        </h2>
        <dl id="system-optimizer-speed-memory-stats" className="mt-2 grid gap-2 text-sm md:grid-cols-2 xl:grid-cols-3">
          <div id="system-optimizer-speed-available">
            <dt id="system-optimizer-speed-available-label" className="text-xs text-zinc-500">
              Available RAM
            </dt>
            <dd id="system-optimizer-speed-available-value" className="text-zinc-100">
              {formatBytes(snapshot.memory.availableBytes)}
            </dd>
          </div>
          <div id="system-optimizer-speed-commit">
            <dt id="system-optimizer-speed-commit-label" className="text-xs text-zinc-500">
              Commit
            </dt>
            <dd id="system-optimizer-speed-commit-value" className="text-zinc-100">
              {formatBytes(snapshot.memory.committedBytes)} of {formatBytes(snapshot.memory.commitLimitBytes)} (
              {formatPercent(snapshot.memory.commitPercent)})
            </dd>
          </div>
          <div id="system-optimizer-speed-pools">
            <dt id="system-optimizer-speed-pools-label" className="text-xs text-zinc-500">
              Kernel pools
            </dt>
            <dd id="system-optimizer-speed-pools-value" className="text-zinc-100">
              Paged {formatBytes(snapshot.memory.pagedPoolBytes)} · non-paged {formatBytes(snapshot.memory.nonpagedPoolBytes)}
            </dd>
          </div>
          <div id="system-optimizer-speed-pages">
            <dt id="system-optimizer-speed-pages-label" className="text-xs text-zinc-500">
              Pages in / out per second
            </dt>
            <dd id="system-optimizer-speed-pages-value" className="text-zinc-100">
              {snapshot.memory.pagesInputPerSec.toFixed(1)} / {snapshot.memory.pagesOutputPerSec.toFixed(1)}
            </dd>
          </div>
          <div id="system-optimizer-speed-pagefile">
            <dt id="system-optimizer-speed-pagefile-label" className="text-xs text-zinc-500">
              Pagefile usage
            </dt>
            <dd id="system-optimizer-speed-pagefile-value" className="text-zinc-100">
              {formatPercent(snapshot.pagefile.usagePercent)}
            </dd>
          </div>
          <div id="system-optimizer-speed-handles">
            <dt id="system-optimizer-speed-handles-label" className="text-xs text-zinc-500">
              System handles / threads
            </dt>
            <dd id="system-optimizer-speed-handles-value" className="text-zinc-100">
              {formatCount(snapshot.memory.handleCount)} / {formatCount(snapshot.memory.threadCount)}
            </dd>
          </div>
        </dl>
      </section>

      <ProcessTable
        id="system-optimizer-top-handles"
        title="Top handle consumers"
        rows={snapshot.processes.topHandles}
        metric={(row) => formatCount(row.handles)}
      />
      <ProcessTable
        id="system-optimizer-top-memory"
        title="Top private memory"
        rows={snapshot.processes.topMemory}
        metric={(row) => formatBytes(row.privateBytes)}
      />
      <ProcessTable
        id="system-optimizer-top-threads"
        title="Top thread counts"
        rows={snapshot.processes.topThreads}
        metric={(row) => formatCount(row.threads)}
      />
      <ProcessTable
        id="system-optimizer-top-cpu"
        title="Top CPU in the last sample"
        rows={snapshot.processes.topCpu}
        metric={(row) => formatPercent(row.cpuPercent)}
      />
    </div>
  );
}
