import { useCallback, useState } from "react";
import type { FileCategory, RemoveResult, ScanSummary } from "../../../../../types/storage";
import { formatBytes } from "../../../lib/processes-client";

export type StorageTabId = "overview" | "folders" | "junk" | "dev" | "large" | "dupes" | "apps";

/** What every Storage Optimizer tab gets from the tool around it. */
export type StorageTabProps = {
  drive: string;
  scan: ScanSummary | undefined;
  /** Goes up after each scan and removal, so tabs reload. */
  revision: number;
  permanent: boolean;
  setPermanent: (permanent: boolean) => void;
  busy: boolean;
  report: (text: string, error?: boolean) => void;
  /** Resolves `true` when at least one path was removed. */
  removePaths: (paths: string[]) => Promise<boolean>;
  /** Adds an exclude rule for one file or folder and saves it. */
  excludePath: (path: string, isDir: boolean) => void;
};

/**
 * An exclude rule that matches exactly one path. `[`, `{`, and `}` mean
 * something in a pattern, so they are wrapped in brackets to match themselves.
 */
export function ruleForPath(path: string, isDir: boolean) {
  const escaped = path.replace(/\\+$/, "").replace(/[[{}]/g, (character) => `[${character}]`);
  return isDir ? `${escaped}\\` : escaped;
}

/** Lines that do something: not blank and not a `#` note. */
export function countRules(text: string) {
  return text.split("\n").filter((line) => line.trim() && !line.trim().startsWith("#")).length;
}

export const CATEGORY_COLORS: Record<FileCategory, string> = {
  video: "bg-rose-500",
  images: "bg-amber-400",
  audio: "bg-fuchsia-500",
  documents: "bg-sky-400",
  archives: "bg-orange-500",
  installers: "bg-violet-500",
  code: "bg-emerald-500",
  programs: "bg-cyan-600",
  system: "bg-zinc-500",
  other: "bg-zinc-600",
};

export const CATEGORY_OPTIONS: { id: FileCategory; label: string }[] = [
  { id: "video", label: "Video" },
  { id: "images", label: "Pictures" },
  { id: "audio", label: "Music and audio" },
  { id: "documents", label: "Documents" },
  { id: "archives", label: "Archives" },
  { id: "installers", label: "Installers and disk images" },
  { id: "code", label: "Code and build files" },
  { id: "programs", label: "Programs and libraries" },
  { id: "system", label: "System and app data" },
  { id: "other", label: "Other" },
];

export const SELECT = "h-7 rounded-md border border-zinc-700 bg-zinc-950 px-1.5 text-xs text-zinc-100";
export const CELL = "truncate py-1.5 pr-3";

const MB = 1024 * 1024;
export const SIZE_OPTIONS = [
  { value: 0, label: "Any size" },
  { value: MB, label: "1 MB or more" },
  { value: 10 * MB, label: "10 MB or more" },
  { value: 100 * MB, label: "100 MB or more" },
  { value: 500 * MB, label: "500 MB or more" },
  { value: 1024 * MB, label: "1 GB or more" },
];

export const DAY_OPTIONS = [30, 90, 180, 365, 730];

export function formatCount(value: number) {
  return value.toLocaleString();
}

export function formatAge(unixSeconds: number) {
  if (!unixSeconds) {
    return "Unknown";
  }
  const days = Math.floor((Date.now() / 1000 - unixSeconds) / 86_400);
  if (days < 1) {
    return "Today";
  }
  if (days < 2) {
    return "Yesterday";
  }
  if (days < 45) {
    return `${days} days ago`;
  }
  if (days < 365) {
    return `${Math.round(days / 30)} months ago`;
  }
  const years = Math.floor(days / 365);
  return years === 1 ? "1 year ago" : `${years} years ago`;
}

export function formatDate(unixSeconds: number) {
  return unixSeconds ? new Date(unixSeconds * 1000).toLocaleDateString() : "";
}

export function formatDuration(ms: number) {
  if (ms < 60_000) {
    return `${(ms / 1000).toFixed(1)} s`;
  }
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.round((ms % 60_000) / 1000);
  return `${minutes} min ${seconds} s`;
}

export function plural(count: number, word: string) {
  return `${formatCount(count)} ${word}${count === 1 ? "" : "s"}`;
}

/** A short stable id for a path, for element ids. */
export function pathId(path: string) {
  let hash = 2166136261;
  for (let index = 0; index < path.length; index += 1) {
    hash ^= path.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

export function describeRemoval(result: RemoveResult) {
  const parts: string[] = [];
  if (result.removed > 0) {
    parts.push(
      result.recycled
        ? `Moved ${plural(result.removed, "item")} (${formatBytes(result.bytes)}) to the Recycle Bin. Empty it to get the space back.`
        : `Removed ${plural(result.removed, "item")} and freed ${formatBytes(result.bytes)}.`,
    );
  }
  if (result.failedCount > 0) {
    parts.push(`${plural(result.failedCount, "item")} could not be removed.`);
  }
  return parts.join(" ") || "Nothing needed removing.";
}

/** Checked rows, by key. */
export function useSelection() {
  const [selected, setSelected] = useState<Set<string>>(() => new Set());

  const toggle = useCallback((key: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }
      return next;
    });
  }, []);

  const replace = useCallback((keys: Iterable<string>) => setSelected(new Set(keys)), []);
  const clear = useCallback(() => setSelected(new Set()), []);

  return { selected, toggle, replace, clear };
}
