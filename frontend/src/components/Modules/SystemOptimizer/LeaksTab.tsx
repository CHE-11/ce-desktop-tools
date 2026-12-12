import { Button } from "../../Button";
import type { LeakTestStatus, SystemSnapshot } from "../../../../../types/system-optimizer";
import { cn } from "../../../lib/cn";
import { formatBytes, formatCount, leakResultLabel, slug } from "./system-optimizer-format";

type LeaksTabProps = {
  snapshot: SystemSnapshot;
  leak: LeakTestStatus | null;
  count: number;
  settleSeconds: number;
  armed: boolean;
  onCountChange: (value: number) => void;
  onSettleChange: (value: number) => void;
  onStart: () => void;
  onCancel: () => void;
};

const INPUT = "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100";

export function LeaksTab({
  snapshot,
  leak,
  count,
  settleSeconds,
  armed,
  onCountChange,
  onSettleChange,
  onStart,
  onCancel,
}: LeaksTabProps) {
  const running = Boolean(leak?.running);

  return (
    <div id="system-optimizer-leaks" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      <section id="system-optimizer-zombie" className="rounded-md border border-zinc-800 p-3">
        <h2 id="system-optimizer-zombie-title" className="text-sm font-medium text-zinc-100">
          Zombie process objects
        </h2>
        {snapshot.leaks.poolOk ? (
          <dl id="system-optimizer-zombie-stats" className="mt-2 grid gap-2 text-sm md:grid-cols-2">
            <div id="system-optimizer-zombie-proc">
              <dt id="system-optimizer-zombie-proc-label" className="text-xs text-zinc-500">
                Process objects in kernel
              </dt>
              <dd id="system-optimizer-zombie-proc-value" className="text-zinc-100">
                {formatCount(snapshot.leaks.procObjects)}
              </dd>
            </div>
            <div id="system-optimizer-zombie-live">
              <dt id="system-optimizer-zombie-live-label" className="text-xs text-zinc-500">
                Processes actually running
              </dt>
              <dd id="system-optimizer-zombie-live-value" className="text-zinc-100">
                {formatCount(snapshot.leaks.liveProcesses)}
              </dd>
            </div>
            <div id="system-optimizer-zombie-count">
              <dt id="system-optimizer-zombie-count-label" className="text-xs text-zinc-500">
                Exited but never freed
              </dt>
              <dd id="system-optimizer-zombie-count-value" className="text-zinc-100">
                {formatCount(snapshot.leaks.zombies)}
              </dd>
            </div>
            <div id="system-optimizer-zombie-rate">
              <dt id="system-optimizer-zombie-rate-label" className="text-xs text-zinc-500">
                Zombies per day
              </dt>
              <dd id="system-optimizer-zombie-rate-value" className="text-zinc-100">
                {formatCount(Math.round(snapshot.leaks.zombiesPerDay))}
              </dd>
            </div>
            <div id="system-optimizer-zombie-threads">
              <dt id="system-optimizer-zombie-threads-label" className="text-xs text-zinc-500">
                Thread objects / running threads
              </dt>
              <dd id="system-optimizer-zombie-threads-value" className="text-zinc-100">
                {formatCount(snapshot.leaks.threadObjects)} / {formatCount(snapshot.leaks.liveThreads)}
              </dd>
            </div>
            <div id="system-optimizer-zombie-uptime">
              <dt id="system-optimizer-zombie-uptime-label" className="text-xs text-zinc-500">
                Days since last boot
              </dt>
              <dd id="system-optimizer-zombie-uptime-value" className="text-zinc-100">
                {snapshot.leaks.uptimeDays.toFixed(1)}
              </dd>
            </div>
          </dl>
        ) : (
          <p id="system-optimizer-zombie-error" className="mt-2 text-sm text-amber-300">
            {snapshot.leaks.poolError}
          </p>
        )}
      </section>

      <section id="system-optimizer-leak-test" className="rounded-md border border-zinc-800 p-3">
        <h2 id="system-optimizer-leak-test-title" className="text-sm font-medium text-zinc-100">
          Leak test
        </h2>
        <p id="system-optimizer-leak-test-help" className="mt-1 text-sm text-zinc-400">
          Starts a batch of short-lived cmd.exe processes and reports how many stay behind in the kernel. Other programs
          that start and stop processes can make the result unclear.
        </p>
        <div id="system-optimizer-leak-test-controls" className="mt-3 flex flex-wrap items-end gap-2">
          <label id="system-optimizer-leak-count-label" htmlFor="system-optimizer-leak-count" className="text-xs text-zinc-400">
            Processes
            <input
              id="system-optimizer-leak-count"
              type="number"
              min={50}
              max={5000}
              value={count}
              disabled={running}
              onChange={(event) => onCountChange(Number(event.target.value) || 1000)}
              className={cn(INPUT, "mt-1 block w-28")}
            />
          </label>
          <label id="system-optimizer-leak-settle-label" htmlFor="system-optimizer-leak-settle" className="text-xs text-zinc-400">
            Settle seconds
            <input
              id="system-optimizer-leak-settle"
              type="number"
              min={5}
              max={120}
              value={settleSeconds}
              disabled={running}
              onChange={(event) => onSettleChange(Number(event.target.value) || 30)}
              className={cn(INPUT, "mt-1 block w-28")}
            />
          </label>
          {running ? (
            <Button id="system-optimizer-leak-cancel" variant="outline" size="sm" onClick={onCancel}>
              Stop
            </Button>
          ) : (
            <Button id="system-optimizer-leak-start" variant={armed ? "destructive" : "primary"} size="sm" onClick={onStart}>
              {armed ? "Click again to start" : "Run leak test"}
            </Button>
          )}
        </div>
        {leak ? (
          <div id="system-optimizer-leak-status" className="mt-3 text-sm text-zinc-300">
            <p id="system-optimizer-leak-status-message">{leak.error || leak.message}</p>
            {leak.running ? (
              <p id="system-optimizer-leak-status-progress" className="mt-1 text-xs text-zinc-500">
                {leak.phase} · {leak.launched}/{leak.count} · {leak.elapsedSeconds.toFixed(0)}s
              </p>
            ) : null}
            {leak.result ? (
              <p
                id="system-optimizer-leak-status-result"
                className={cn(
                  "mt-2 font-medium",
                  leak.result === "leaking" ? "text-amber-300" : leak.result === "ok" ? "text-emerald-400" : "text-zinc-200",
                )}
              >
                {leakResultLabel(leak.result)} · before {formatCount(leak.before)}, after {formatCount(leak.after)}, increase{" "}
                {formatCount(leak.increase)}
              </p>
            ) : null}
          </div>
        ) : null}
      </section>

      <section id="system-optimizer-lockstep">
        <h2 id="system-optimizer-lockstep-title" className="text-sm font-medium text-zinc-100">
          Pool tags that track process objects
        </h2>
        {snapshot.leaks.procObjects < 20_000 ? (
          <p id="system-optimizer-lockstep-skip" className="mt-2 text-sm text-zinc-400">
            Fewer than 20,000 process objects, so there is no large pile-up to match right now.
          </p>
        ) : snapshot.leaks.lockstepTags.length === 0 ? (
          <p id="system-optimizer-lockstep-empty" className="mt-2 text-sm text-zinc-400">
            No other tag tracks the process-object count.
          </p>
        ) : (
          <table id="system-optimizer-lockstep-table" className="mt-2 w-full text-left text-xs">
            <thead id="system-optimizer-lockstep-head" className="text-zinc-500">
              <tr id="system-optimizer-lockstep-head-row">
                <th id="system-optimizer-lockstep-col-tag" className="py-1 pr-3 font-medium">
                  Tag
                </th>
                <th id="system-optimizer-lockstep-col-pool" className="py-1 pr-3 font-medium">
                  Pool
                </th>
                <th id="system-optimizer-lockstep-col-count" className="py-1 pr-3 font-medium">
                  Count
                </th>
                <th id="system-optimizer-lockstep-col-ratio" className="py-1 pr-3 font-medium">
                  Ratio
                </th>
                <th id="system-optimizer-lockstep-col-found" className="py-1 font-medium">
                  Found in
                </th>
              </tr>
            </thead>
            <tbody id="system-optimizer-lockstep-body">
              {snapshot.leaks.lockstepTags.map((tag, index) => (
                <tr id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}`} key={`${tag.tag}-${tag.pool}-${index}`}>
                  <td id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}-tag`} className="py-1 pr-3 text-zinc-200">
                    {tag.tag}
                  </td>
                  <td id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}-pool`} className="py-1 pr-3 text-zinc-400">
                    {tag.pool}
                  </td>
                  <td id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}-count`} className="py-1 pr-3 text-zinc-300">
                    {formatCount(tag.count)}
                  </td>
                  <td id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}-ratio`} className="py-1 pr-3 text-zinc-300">
                    {tag.ratio.toFixed(3)}
                  </td>
                  <td id={`system-optimizer-lockstep-row-${slug(tag.tag)}-${index}-found`} className="py-1 text-zinc-400">
                    {tag.foundIn}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section id="system-optimizer-largest-tags">
        <h2 id="system-optimizer-largest-tags-title" className="text-sm font-medium text-zinc-100">
          Largest kernel pool tags
        </h2>
        <table id="system-optimizer-largest-tags-table" className="mt-2 w-full text-left text-xs">
          <thead id="system-optimizer-largest-tags-head" className="text-zinc-500">
            <tr id="system-optimizer-largest-tags-head-row">
              <th id="system-optimizer-largest-col-tag" className="py-1 pr-3 font-medium">
                Tag
              </th>
              <th id="system-optimizer-largest-col-np" className="py-1 pr-3 font-medium">
                Non-paged
              </th>
              <th id="system-optimizer-largest-col-p" className="py-1 pr-3 font-medium">
                Paged
              </th>
              <th id="system-optimizer-largest-col-total" className="py-1 font-medium">
                Total
              </th>
            </tr>
          </thead>
          <tbody id="system-optimizer-largest-tags-body">
            {snapshot.leaks.largestTags.map((tag) => (
              <tr id={`system-optimizer-largest-${slug(tag.tag)}`} key={tag.tag}>
                <td id={`system-optimizer-largest-${slug(tag.tag)}-tag`} className="py-1 pr-3 text-zinc-200">
                  {tag.tag}
                </td>
                <td id={`system-optimizer-largest-${slug(tag.tag)}-np`} className="py-1 pr-3 text-zinc-400">
                  {formatBytes(tag.nonpagedBytes)} · {formatCount(tag.nonpagedCount)}
                </td>
                <td id={`system-optimizer-largest-${slug(tag.tag)}-p`} className="py-1 pr-3 text-zinc-400">
                  {formatBytes(tag.pagedBytes)} · {formatCount(tag.pagedCount)}
                </td>
                <td id={`system-optimizer-largest-${slug(tag.tag)}-total`} className="py-1 text-zinc-300">
                  {formatBytes(tag.totalBytes)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      <section id="system-optimizer-drivers">
        <h2 id="system-optimizer-drivers-title" className="text-sm font-medium text-zinc-100">
          Running drivers not made by Microsoft
        </h2>
        {snapshot.thirdPartyDrivers.length === 0 ? (
          <p id="system-optimizer-drivers-empty" className="mt-2 text-sm text-zinc-400">
            No third-party running drivers were listed.
          </p>
        ) : (
          <table id="system-optimizer-drivers-table" className="mt-2 w-full text-left text-xs">
            <thead id="system-optimizer-drivers-head" className="text-zinc-500">
              <tr id="system-optimizer-drivers-head-row">
                <th id="system-optimizer-drivers-col-driver" className="py-1 pr-3 font-medium">
                  Driver
                </th>
                <th id="system-optimizer-drivers-col-company" className="py-1 pr-3 font-medium">
                  Company
                </th>
                <th id="system-optimizer-drivers-col-version" className="py-1 pr-3 font-medium">
                  Version
                </th>
                <th id="system-optimizer-drivers-col-file" className="py-1 font-medium">
                  File
                </th>
              </tr>
            </thead>
            <tbody id="system-optimizer-drivers-body">
              {snapshot.thirdPartyDrivers.map((driver, index) => (
                <tr id={`system-optimizer-driver-${slug(driver.driver)}-${index}`} key={`${driver.driver}-${index}`}>
                  <td id={`system-optimizer-driver-${slug(driver.driver)}-${index}-name`} className="py-1 pr-3 text-zinc-200">
                    {driver.driver}
                  </td>
                  <td id={`system-optimizer-driver-${slug(driver.driver)}-${index}-company`} className="py-1 pr-3 text-zinc-400">
                    {driver.company || "(unknown)"}
                  </td>
                  <td id={`system-optimizer-driver-${slug(driver.driver)}-${index}-version`} className="py-1 pr-3 text-zinc-400">
                    {driver.version}
                  </td>
                  <td id={`system-optimizer-driver-${slug(driver.driver)}-${index}-file`} className="py-1 text-zinc-400">
                    {driver.file}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
