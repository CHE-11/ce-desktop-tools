import type { SystemSnapshot } from "../../../../../types/system-optimizer";
import { formatCount } from "./system-optimizer-format";

type SoftwareTabProps = {
  snapshot: SystemSnapshot;
};

export function SoftwareTab({ snapshot }: SoftwareTabProps) {
  return (
    <div id="system-optimizer-software" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      <section id="system-optimizer-startup">
        <h2 id="system-optimizer-startup-title" className="text-sm font-medium text-zinc-100">
          Third-party startup items
        </h2>
        <p id="system-optimizer-startup-help" className="mt-1 text-sm text-zinc-400">
          Enabled programs, services, and tasks that are not from Microsoft. Disable them in Startup Apps if you do not
          need them at sign-in.
        </p>
        {snapshot.software.startup.length === 0 ? (
          <p id="system-optimizer-startup-empty" className="mt-2 text-sm text-zinc-400">
            No enabled third-party startup items were listed.
          </p>
        ) : (
          <table id="system-optimizer-startup-table" className="mt-2 w-full text-left text-xs">
            <thead id="system-optimizer-startup-head" className="text-zinc-500">
              <tr id="system-optimizer-startup-head-row">
                <th id="system-optimizer-startup-col-name" className="py-1 pr-3 font-medium">
                  Name
                </th>
                <th id="system-optimizer-startup-col-source" className="py-1 pr-3 font-medium">
                  Source
                </th>
                <th id="system-optimizer-startup-col-publisher" className="py-1 pr-3 font-medium">
                  Publisher
                </th>
                <th id="system-optimizer-startup-col-command" className="py-1 font-medium">
                  Command
                </th>
              </tr>
            </thead>
            <tbody id="system-optimizer-startup-body">
              {snapshot.software.startup.map((item, index) => (
                <tr id={`system-optimizer-startup-row-${index}`} key={`${item.name}-${item.source}-${index}`}>
                  <td id={`system-optimizer-startup-row-${index}-name`} className="py-1 pr-3 text-zinc-200">
                    {item.name}
                  </td>
                  <td id={`system-optimizer-startup-row-${index}-source`} className="py-1 pr-3 text-zinc-400">
                    {item.source}
                    {item.trigger ? ` · ${item.trigger}` : ""}
                  </td>
                  <td id={`system-optimizer-startup-row-${index}-publisher`} className="py-1 pr-3 text-zinc-400">
                    {item.publisher || "—"}
                  </td>
                  <td id={`system-optimizer-startup-row-${index}-command`} className="max-w-md truncate py-1 text-zinc-400">
                    {item.command}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section id="system-optimizer-high-handles">
        <h2 id="system-optimizer-high-handles-title" className="text-sm font-medium text-zinc-100">
          Processes with 10,000 or more handles
        </h2>
        {snapshot.software.highHandles.length === 0 ? (
          <p id="system-optimizer-high-handles-empty" className="mt-2 text-sm text-zinc-400">
            No process is holding that many handles right now.
          </p>
        ) : (
          <ul id="system-optimizer-high-handles-list" className="mt-2 text-sm text-zinc-300">
            {snapshot.software.highHandles.map((row) => (
              <li id={`system-optimizer-high-handle-${row.pid}`} key={row.pid}>
                {row.name} ({row.pid}) · {formatCount(row.handles)} handles
              </li>
            ))}
          </ul>
        )}
      </section>

      <section id="system-optimizer-agents">
        <h2 id="system-optimizer-agents-title" className="text-sm font-medium text-zinc-100">
          Developer and agent processes
        </h2>
        {snapshot.software.agents.length === 0 ? (
          <p id="system-optimizer-agents-empty" className="mt-2 text-sm text-zinc-400">
            No matching agent or sandbox processes are running.
          </p>
        ) : (
          <table id="system-optimizer-agents-table" className="mt-2 w-full text-left text-xs">
            <thead id="system-optimizer-agents-head" className="text-zinc-500">
              <tr id="system-optimizer-agents-head-row">
                <th id="system-optimizer-agents-col-name" className="py-1 pr-3 font-medium">
                  Name
                </th>
                <th id="system-optimizer-agents-col-pid" className="py-1 pr-3 font-medium">
                  PID
                </th>
                <th id="system-optimizer-agents-col-parent" className="py-1 pr-3 font-medium">
                  Parent
                </th>
                <th id="system-optimizer-agents-col-command" className="py-1 font-medium">
                  Command
                </th>
              </tr>
            </thead>
            <tbody id="system-optimizer-agents-body">
              {snapshot.software.agents.map((row) => (
                <tr id={`system-optimizer-agent-${row.pid}`} key={row.pid}>
                  <td id={`system-optimizer-agent-${row.pid}-name`} className="py-1 pr-3 text-zinc-200">
                    {row.name}
                  </td>
                  <td id={`system-optimizer-agent-${row.pid}-pid`} className="py-1 pr-3 text-zinc-400">
                    {row.pid}
                  </td>
                  <td id={`system-optimizer-agent-${row.pid}-parent`} className="py-1 pr-3 text-zinc-400">
                    {row.parentPid}
                  </td>
                  <td id={`system-optimizer-agent-${row.pid}-command`} className="max-w-lg truncate py-1 text-zinc-400">
                    {row.commandLine || row.path}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {snapshot.software.codexLines.length > 0 ? (
        <section id="system-optimizer-codex">
          <h2 id="system-optimizer-codex-title" className="text-sm font-medium text-zinc-100">
            Codex sandbox lines
          </h2>
          <pre id="system-optimizer-codex-lines" className="mt-2 overflow-auto rounded-md border border-zinc-800 bg-zinc-950 p-3 text-xs text-zinc-300">
            {snapshot.software.codexLines.join("\n")}
          </pre>
        </section>
      ) : null}
    </div>
  );
}
