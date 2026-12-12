import type { LeakTestStatus, ProcessRow, SystemSnapshot } from "../../../../../types/system-optimizer";

export function formatBytes(bytes: number) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(bytes)} B` : `${value.toFixed(1)} ${units[unit]}`;
}

export function formatPercent(value: number) {
  return `${value.toFixed(0)}%`;
}

export function formatCount(value: number) {
  return value.toLocaleString();
}

export function formatUptime(seconds: number) {
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) {
    return `${days}d ${hours}h`;
  }
  if (hours > 0) {
    return `${hours}h ${minutes}m`;
  }
  return `${minutes}m`;
}

export function formatWhen(unix: number) {
  if (!unix) {
    return "";
  }
  return new Date(unix * 1000).toLocaleString();
}

export function slug(value: string) {
  return value.replace(/[^a-zA-Z0-9]+/g, "-").replace(/^-|-$/g, "") || "item";
}

export function processLabel(row: ProcessRow) {
  return `${row.name} (${row.pid})`;
}

export function leakResultLabel(result: string) {
  if (result === "leaking") {
    return "Leaking";
  }
  if (result === "ok") {
    return "Not leaking";
  }
  if (result === "unclear") {
    return "Unclear";
  }
  return result;
}

export function reportText(snapshot: SystemSnapshot, leak: LeakTestStatus | null) {
  const lines = [
    "System Optimizer report",
    `Collected: ${formatWhen(snapshot.collectedAt)}`,
    `Administrator: ${snapshot.isAdmin ? "yes" : "no"}`,
    "",
    "=== Findings ===",
    ...snapshot.findings.map((finding) => `${finding.severity.toUpperCase()}: ${finding.title} — ${finding.detail}`),
    "",
    "=== Windows ===",
    `${snapshot.windows.productName} ${snapshot.windows.displayVersion} build ${snapshot.windows.currentBuild}.${snapshot.windows.ubr}`,
    `Uptime: ${formatUptime(snapshot.windows.uptimeSeconds)}`,
    "",
    "=== Memory ===",
    `Installed ${formatBytes(snapshot.memory.installedBytes)}, available ${formatBytes(snapshot.memory.availableBytes)}`,
    `Commit ${formatPercent(snapshot.memory.commitPercent)} (${formatBytes(snapshot.memory.committedBytes)} of ${formatBytes(snapshot.memory.commitLimitBytes)})`,
    `Paged pool ${formatBytes(snapshot.memory.pagedPoolBytes)}, non-paged pool ${formatBytes(snapshot.memory.nonpagedPoolBytes)}`,
    `Pages in/sec ${snapshot.memory.pagesInputPerSec.toFixed(1)}, out/sec ${snapshot.memory.pagesOutputPerSec.toFixed(1)}`,
    "",
    "=== Leaks ===",
    snapshot.leaks.poolOk
      ? `Proc objects ${formatCount(snapshot.leaks.procObjects)}, live processes ${formatCount(snapshot.leaks.liveProcesses)}, zombies ${formatCount(snapshot.leaks.zombies)}`
      : snapshot.leaks.poolError,
    "",
    "=== Top handles ===",
    ...snapshot.processes.topHandles.map(
      (row) => `${row.name} ${row.pid} handles ${row.handles} private ${formatBytes(row.privateBytes)} threads ${row.threads}`,
    ),
    "",
    "=== Third-party startup ===",
    ...snapshot.software.startup.map((item) => `${item.name} [${item.source}] ${item.command}`),
    "",
    "=== Events ===",
    ...snapshot.events.exhaustion.map((event) => `${formatWhen(event.timeUnix)} ${event.id} ${event.provider}: ${event.message}`),
    ...snapshot.events.hardware.map((event) => `${formatWhen(event.timeUnix)} ${event.id} ${event.provider}: ${event.message}`),
  ];
  if (leak && (leak.result || leak.error || leak.message)) {
    lines.push(
      "",
      "=== Leak test ===",
      leak.error || leak.message,
      leak.result ? `${leakResultLabel(leak.result)}: before ${leak.before}, after ${leak.after}, increase ${leak.increase}` : "",
    );
  }
  return lines.filter((line) => line !== undefined).join("\n");
}
