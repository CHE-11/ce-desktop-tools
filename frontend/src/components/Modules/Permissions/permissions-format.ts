import type { PermissionApp, PermissionAppKind, PermissionRule } from "../../../../../types/permissions";

export const INPUT =
  "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400";

export function newRule(kind: PermissionAppKind = "desktop", program = "", capabilities: string[] = []): PermissionRule {
  return {
    id: "",
    name: "",
    enabled: true,
    kind,
    program,
    capabilities,
    previous: {},
  };
}

export function slug(text: string) {
  const value = text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 60);
  return value || "item";
}

export function fileName(path: string) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

export function packageName(family: string) {
  const base = family.split("_")[0] ?? family;
  const parts = base.split(".");
  return parts[parts.length - 1] || family;
}

export function programLabel(kind: PermissionAppKind, program: string) {
  if (!program.trim()) {
    return "No program";
  }
  return kind === "packaged" ? packageName(program) : fileName(program);
}

export function ruleLabel(rule: PermissionRule) {
  return rule.name.trim() || programLabel(rule.kind, rule.program);
}

export function timeLabel(ms: number) {
  if (!ms) {
    return "Never";
  }
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function lastUsed(app: PermissionApp) {
  if (app.inUse) {
    return "Now";
  }
  return timeLabel(Math.max(app.lastUsedStop, app.lastUsedStart));
}

export function accessLabel(allowed: boolean | null) {
  if (allowed === true) {
    return "Allowed";
  }
  if (allowed === false) {
    return "Denied";
  }
  return "Not set";
}

export function isProgramPath(path: string) {
  return path.includes("\\") || path.includes("/") || path.toLowerCase().endsWith(".exe");
}

export function sameProgram(left: string, right: string) {
  const clean = (value: string) => value.trim().replace(/^"|"$/g, "").replace(/\//g, "\\").toLowerCase();
  return clean(left) !== "" && clean(left) === clean(right);
}
