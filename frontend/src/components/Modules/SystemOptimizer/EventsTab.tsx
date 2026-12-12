import type { EventRow, SystemSnapshot } from "../../../../../types/system-optimizer";
import { formatWhen, slug } from "./system-optimizer-format";

type EventsTabProps = {
  snapshot: SystemSnapshot;
};

function EventList({ id, title, rows, empty }: { id: string; title: string; rows: EventRow[]; empty: string }) {
  return (
    <section id={id}>
      <h2 id={`${id}-title`} className="text-sm font-medium text-zinc-100">
        {title}
      </h2>
      {rows.length === 0 ? (
        <p id={`${id}-empty`} className="mt-2 text-sm text-zinc-400">
          {empty}
        </p>
      ) : (
        <ul id={`${id}-list`} className="mt-2 flex flex-col gap-2">
          {rows.map((event, index) => (
            <li id={`${id}-row-${index}`} key={`${event.timeUnix}-${event.id}-${index}`} className="rounded-md border border-zinc-800 px-3 py-2">
              <p id={`${id}-row-${index}-meta`} className="text-xs text-zinc-500">
                {formatWhen(event.timeUnix)} · {event.provider} · {event.id}
              </p>
              <p id={`${id}-row-${index}-message`} className="mt-1 whitespace-pre-wrap text-sm text-zinc-300">
                {event.message}
              </p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function EventsTab({ snapshot }: EventsTabProps) {
  return (
    <div id="system-optimizer-events" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      {snapshot.events.error ? (
        <p id="system-optimizer-events-error" className="text-sm text-amber-300">
          {snapshot.events.error}
        </p>
      ) : null}
      <EventList
        id="system-optimizer-exhaustion"
        title="Resource exhaustion events"
        rows={snapshot.events.exhaustion}
        empty="No System event 2004 entries in the last 14 days."
      />
      <EventList
        id="system-optimizer-hardware"
        title="Driver and hardware errors"
        rows={snapshot.events.hardware}
        empty="No matching System log warnings or errors in the last 7 days."
      />

      <section id="system-optimizer-hotfixes">
        <h2 id="system-optimizer-hotfixes-title" className="text-sm font-medium text-zinc-100">
          Recent Windows updates
        </h2>
        {snapshot.hotfixes.length === 0 ? (
          <p id="system-optimizer-hotfixes-empty" className="mt-2 text-sm text-zinc-400">
            No hotfixes were listed.
          </p>
        ) : (
          <ul id="system-optimizer-hotfixes-list" className="mt-2 text-sm text-zinc-300">
            {snapshot.hotfixes.map((hotfix, index) => (
              <li id={`system-optimizer-hotfix-${slug(hotfix.id)}-${index}`} key={`${hotfix.id}-${index}`}>
                {hotfix.id} · {hotfix.installedOn || "date unknown"}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section id="system-optimizer-fs-drivers">
        <h2 id="system-optimizer-fs-drivers-title" className="text-sm font-medium text-zinc-100">
          Filesystem driver versions
        </h2>
        <table id="system-optimizer-fs-drivers-table" className="mt-2 w-full text-left text-xs">
          <thead id="system-optimizer-fs-drivers-head" className="text-zinc-500">
            <tr id="system-optimizer-fs-drivers-head-row">
              <th id="system-optimizer-fs-col-name" className="py-1 pr-3 font-medium">
                File
              </th>
              <th id="system-optimizer-fs-col-version" className="py-1 pr-3 font-medium">
                Version
              </th>
              <th id="system-optimizer-fs-col-write" className="py-1 font-medium">
                Last write
              </th>
            </tr>
          </thead>
          <tbody id="system-optimizer-fs-drivers-body">
            {snapshot.fsDrivers.map((driver) => (
              <tr id={`system-optimizer-fs-${slug(driver.name)}`} key={driver.name}>
                <td id={`system-optimizer-fs-${slug(driver.name)}-name`} className="py-1 pr-3 text-zinc-200">
                  {driver.name}
                </td>
                <td id={`system-optimizer-fs-${slug(driver.name)}-version`} className="py-1 pr-3 text-zinc-400">
                  {driver.present ? driver.version || "—" : "Not present"}
                </td>
                <td id={`system-optimizer-fs-${slug(driver.name)}-write`} className="py-1 text-zinc-400">
                  {driver.lastWriteUnix ? formatWhen(driver.lastWriteUnix) : "—"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}
