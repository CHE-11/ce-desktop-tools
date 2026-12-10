import type { AiToolId, AiUsageRange, LimitWindow } from "../../../../../types/ai-usage";

export const AI_TOOLS: readonly { id: AiToolId; label: string; color: string }[] = [
  { id: "claude", label: "Claude Code", color: "#d97757" },
  { id: "codex", label: "Codex", color: "#10a37f" },
  { id: "cursor", label: "Cursor", color: "#a1a1aa" },
  { id: "gemini", label: "Gemini CLI", color: "#4285f4" },
  { id: "opencode", label: "OpenCode", color: "#f59e0b" },
  { id: "copilot", label: "GitHub Copilot", color: "#a855f7" },
  { id: "grok", label: "Grok Build", color: "#f43f5e" },
];

const TOOL_BY_ID = new Map(AI_TOOLS.map((tool) => [tool.id, tool]));

export function toolColor(tool: AiToolId) {
  return TOOL_BY_ID.get(tool)?.color ?? "#71717a";
}

export function toolLabel(tool: AiToolId) {
  return TOOL_BY_ID.get(tool)?.label ?? tool;
}

export const OTHER_MODEL = "Other";
const MODEL_COLORS = ["#38bdf8", "#a78bfa", "#34d399", "#fbbf24", "#f472b6", "#60a5fa", "#fb923c", "#4ade80"];

export function modelColor(model: string, models: readonly string[]) {
  const index = models.indexOf(model);
  return index < 0 ? "#52525b" : MODEL_COLORS[index % MODEL_COLORS.length];
}

/** A model or window name made safe for an element id. */
export function slug(text: string) {
  return text.replace(/[^a-zA-Z0-9_-]/g, "-");
}

export const RANGES: readonly { id: AiUsageRange; label: string }[] = [
  { id: "today", label: "Today" },
  { id: "7d", label: "7 days" },
  { id: "30d", label: "30 days" },
  { id: "month", label: "This month" },
  { id: "all", label: "All" },
];

export function formatTokens(value: number) {
  const units: [number, string][] = [
    [1e9, "B"],
    [1e6, "M"],
    [1e3, "K"],
  ];
  for (const [size, suffix] of units) {
    if (value >= size) {
      const scaled = value / size;
      return `${scaled >= 100 ? scaled.toFixed(0) : scaled.toFixed(1)}${suffix}`;
    }
  }
  return String(Math.round(value));
}

export function formatCost(value: number) {
  if (value <= 0) {
    return "$0";
  }
  if (value < 0.01) {
    return "<$0.01";
  }
  if (value >= 1000) {
    return `$${Math.round(value).toLocaleString()}`;
  }
  return `$${value.toFixed(2)}`;
}

export function formatPercent(value: number) {
  return `${value >= 10 || value === 0 ? value.toFixed(0) : value.toFixed(1)}%`;
}

/** `2d 4h`, `3h 12m`, `5m 3s`, or `40s`. */
export function formatSpan(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) {
    return `${days}d ${hours}h`;
  }
  if (hours > 0) {
    return `${hours}h ${minutes}m`;
  }
  if (minutes > 0) {
    return `${minutes}m ${seconds % 60}s`;
  }
  return `${seconds}s`;
}

export function formatAgo(at: number | null, now: number) {
  if (at == null) {
    return "never";
  }
  const elapsed = now - at;
  if (elapsed < 60_000) {
    return "just now";
  }
  if (elapsed < 3_600_000) {
    return `${Math.floor(elapsed / 60_000)} min ago`;
  }
  if (elapsed < 86_400_000) {
    return `${Math.floor(elapsed / 3_600_000)} h ago`;
  }
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function formatDateTime(at: number) {
  return new Date(at).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function formatDay(day: string) {
  const [year, month, date] = day.split("-").map(Number);
  return new Date(year, month - 1, date).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function cacheHitRate(input: number, cacheRead: number) {
  const prompt = input + cacheRead;
  return prompt > 0 ? (cacheRead / prompt) * 100 : null;
}

/** `$12.40 of $20.00`, `225 of 300 requests`, or null for a plain percentage. */
export function windowAmount(window: LimitWindow) {
  if (window.used == null) {
    return null;
  }
  if (window.unit === "usd") {
    return window.limit != null
      ? `${formatCost(window.used)} of ${formatCost(window.limit)}`
      : `${formatCost(window.used)} spent`;
  }
  if (window.unit === "requests") {
    const used = Math.round(window.used).toLocaleString();
    return window.limit != null ? `${used} of ${Math.round(window.limit).toLocaleString()} requests` : `${used} requests`;
  }
  return null;
}

export function usageTone(percent: number) {
  if (percent >= 90) {
    return "bg-red-500";
  }
  if (percent >= 70) {
    return "bg-amber-500";
  }
  return "bg-emerald-500";
}
