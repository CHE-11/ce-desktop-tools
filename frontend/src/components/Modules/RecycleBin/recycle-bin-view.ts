import type { RecycleItem } from "../../../../../types/recycle-bin";

export type SortKey = "name" | "location" | "deleted" | "size" | "type";
export type SortDirection = "asc" | "desc";
export type KindFilter = "all" | "files" | "folders";
export type AgeFilter = "any" | "today" | "week" | "month";

export type RecycleFilters = {
  query: string;
  /** `""` means every drive. */
  drive: string;
  kind: KindFilter;
  age: AgeFilter;
};

export type RecycleSort = { key: SortKey; direction: SortDirection };

export const DEFAULT_SORT: RecycleSort = { key: "deleted", direction: "desc" };

export const DEFAULT_FILTERS: RecycleFilters = { query: "", drive: "", kind: "all", age: "any" };

export const KIND_OPTIONS: { value: KindFilter; label: string }[] = [
  { value: "all", label: "Files and folders" },
  { value: "files", label: "Files" },
  { value: "folders", label: "Folders" },
];

export const AGE_OPTIONS: { value: AgeFilter; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Last 7 days" },
  { value: "month", label: "Last 30 days" },
];

/** Columns a new sort starts with. Dates and sizes start biggest first. */
export const FIRST_DIRECTION: Record<SortKey, SortDirection> = {
  name: "asc",
  location: "asc",
  deleted: "desc",
  size: "desc",
  type: "asc",
};

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export function extensionOf(item: RecycleItem) {
  if (item.folder) {
    return "";
  }
  const dot = item.name.lastIndexOf(".");
  return dot > 0 ? item.name.slice(dot + 1).toLowerCase() : "";
}

export function folderOf(path: string) {
  const cut = path.replace(/\\+$/, "").lastIndexOf("\\");
  return cut > 0 ? path.slice(0, cut) : path;
}

function oldestAllowed(age: AgeFilter, now: Date) {
  if (age === "today") {
    const midnight = new Date(now);
    midnight.setHours(0, 0, 0, 0);
    return midnight.getTime() / 1000;
  }
  if (age === "week") {
    return now.getTime() / 1000 - 7 * 86_400;
  }
  if (age === "month") {
    return now.getTime() / 1000 - 30 * 86_400;
  }
  return 0;
}

function compare(left: RecycleItem, right: RecycleItem, key: SortKey) {
  switch (key) {
    case "name":
      return collator.compare(left.name, right.name);
    case "location":
      return collator.compare(folderOf(left.originalPath), folderOf(right.originalPath));
    case "deleted":
      return left.deletedAt - right.deletedAt;
    case "size":
      return left.size - right.size;
    case "type":
      if (left.folder !== right.folder) {
        return left.folder ? -1 : 1;
      }
      return collator.compare(extensionOf(left), extensionOf(right));
  }
}

/** Every word of the search has to appear in the name or the original path. */
export function filterAndSort(items: RecycleItem[], filters: RecycleFilters, sort: RecycleSort, now = new Date()) {
  const words = filters.query.toLowerCase().split(/\s+/).filter(Boolean);
  const oldest = oldestAllowed(filters.age, now);
  const shown = items.filter((item) => {
    if (filters.drive && item.drive !== filters.drive) {
      return false;
    }
    if ((filters.kind === "files" && item.folder) || (filters.kind === "folders" && !item.folder)) {
      return false;
    }
    if (oldest && item.deletedAt < oldest) {
      return false;
    }
    if (words.length === 0) {
      return true;
    }
    const haystack = item.originalPath.toLowerCase();
    return words.every((word) => haystack.includes(word));
  });
  const sign = sort.direction === "asc" ? 1 : -1;
  return shown.sort(
    (left, right) => sign * compare(left, right, sort.key) || right.deletedAt - left.deletedAt || collator.compare(left.name, right.name),
  );
}

/** "Today 3:42 PM", "Yesterday 9:05 AM", or a date and time. */
export function formatDeleted(unixSeconds: number, now = new Date()) {
  if (!unixSeconds) {
    return "Unknown";
  }
  const when = new Date(unixSeconds * 1000);
  const time = when.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const today = new Date(now);
  today.setHours(0, 0, 0, 0);
  const day = new Date(when);
  day.setHours(0, 0, 0, 0);
  const daysAgo = Math.round((today.getTime() - day.getTime()) / 86_400_000);
  if (daysAgo === 0) {
    return `Today ${time}`;
  }
  if (daysAgo === 1) {
    return `Yesterday ${time}`;
  }
  const sameYear = when.getFullYear() === now.getFullYear();
  const date = when.toLocaleDateString(undefined, { month: "short", day: "numeric", ...(sameYear ? {} : { year: "numeric" }) });
  return `${date} ${time}`;
}
