import type { PermissionBlockEvent } from "../../../../../types/permissions";
import { cn } from "../../../lib/cn";
import { fileName, timeLabel } from "./permissions-format";

type PermissionActivityProps = {
  events: PermissionBlockEvent[];
};

export function PermissionActivity({ events }: PermissionActivityProps) {
  return (
    <div id="permissions-activity" className="min-h-0 min-w-0 flex-1 overflow-auto rounded-md border border-zinc-800">
      <table id="permissions-activity-table" className="w-full min-w-[640px] text-left text-sm">
        <thead id="permissions-activity-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
          <tr id="permissions-activity-head-row">
            <th id="permissions-activity-column-time" className="w-36 px-3 py-2 font-medium">
              Time
            </th>
            <th id="permissions-activity-column-program" className="px-3 py-2 font-medium">
              Program
            </th>
            <th id="permissions-activity-column-permission" className="w-32 px-3 py-2 font-medium">
              Permission
            </th>
            <th id="permissions-activity-column-rule" className="w-40 px-3 py-2 font-medium">
              Rule
            </th>
            <th id="permissions-activity-column-result" className="px-3 py-2 font-medium">
              Result
            </th>
          </tr>
        </thead>
        <tbody id="permissions-activity-body">
          {events.length === 0 ? (
            <tr id="permissions-activity-empty-row">
              <td id="permissions-activity-empty" colSpan={5} className="px-3 py-6 text-sm text-zinc-500">
                Nothing has been blocked since ce-desktop-tools started.
              </td>
            </tr>
          ) : (
            events.map((event, index) => {
              const key = `${event.at}-${event.pid}-${index}`;
              return (
                <tr id={`permissions-activity-${key}`} key={key} className="border-t border-zinc-800">
                  <td id={`permissions-activity-${key}-time`} className="px-3 py-2 text-xs text-zinc-400">
                    {timeLabel(event.at)}
                  </td>
                  <td id={`permissions-activity-${key}-program`} className="max-w-56 truncate px-3 py-2 text-zinc-100" title={event.program}>
                    {fileName(event.program)} <span id={`permissions-activity-${key}-pid`} className="text-xs text-zinc-500">PID {event.pid}</span>
                  </td>
                  <td id={`permissions-activity-${key}-permission`} className="px-3 py-2 text-zinc-300">
                    {event.capabilityLabel}
                  </td>
                  <td id={`permissions-activity-${key}-rule`} className="max-w-40 truncate px-3 py-2 text-zinc-400" title={event.ruleName}>
                    {event.ruleName}
                  </td>
                  <td
                    id={`permissions-activity-${key}-result`}
                    className={cn("px-3 py-2 text-xs", event.outcome === "closed" ? "text-emerald-400" : "text-red-300")}
                  >
                    {event.detail}
                  </td>
                </tr>
              );
            })
          )}
        </tbody>
      </table>
    </div>
  );
}
