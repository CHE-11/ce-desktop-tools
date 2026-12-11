import { ArrowDown, ArrowUp, ChevronDown, ChevronRight, Copy, FolderOpen, Plus, RefreshCw, Search, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type ComponentProps } from "react";
import type { EnvScope, EnvSnapshot, EnvValueKind, EnvVarEntry } from "../../../../../types/env-editor";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { envEditorDelete, envEditorSave, envEditorSnapshot } from "../../../lib/env-editor-client";
import { storageRelaunchAdmin } from "../../../lib/storage-client";
import { messageOf } from "../../../lib/message";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { Dialog } from "../../Dialogs/Dialog";

interface VarDraft {
  key: string;
  scope: EnvScope;
  originalName: string;
  name: string;
  kind: EnvValueKind;
  isList: boolean;
  values: string[];
}

interface PendingDelete {
  scope: EnvScope;
  name: string;
}

type ValueTone = "missing" | "duplicate" | "empty" | "plain";
type ScopeFilter = "all" | EnvScope;
type SortColumn = "key" | "value";
type SortDir = "asc" | "desc";
type ValueFlag = "inUser" | "inSystem" | "duplicate" | "missing" | "unresolved";
type ScopePairFlag = Extract<ValueFlag, "inUser" | "inSystem">;

const FLAG_ORDER: ValueFlag[] = ["inUser", "inSystem", "duplicate", "missing", "unresolved"];

const FLAG_META: Record<ValueFlag, { label: string; title: string; className: string }> = {
  inUser: {
    label: "Duplicate in User",
    title: "The same name or path is also in User.",
    className: "bg-violet-500/15 text-violet-200",
  },
  inSystem: {
    label: "Duplicate in System",
    title: "The same name or path is also in System.",
    className: "bg-violet-500/15 text-violet-200",
  },
  duplicate: {
    label: "Duplicate",
    title: "This path is listed more than once in this scope.",
    className: "bg-amber-500/15 text-amber-200",
  },
  missing: {
    label: "Missing",
    title: "This folder or file does not exist.",
    className: "bg-red-500/15 text-red-300",
  },
  unresolved: {
    label: "Unresolved",
    title: "A %variable% in this value did not expand.",
    className: "bg-orange-500/15 text-orange-200",
  },
};

const SCOPE_FILTERS: { id: ScopeFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "system", label: "System" },
  { id: "user", label: "User" },
];

function varKey(scope: EnvScope, name: string) {
  return `${scope}:${name.toLowerCase()}`;
}

function rowDomId(draft: VarDraft): string {
  if (draft.originalName === "") {
    return draft.key.replace(/[^a-z0-9-]+/gi, "-");
  }
  return domKey(draft.scope, draft.originalName);
}

function domKey(scope: EnvScope, name: string) {
  let hash = 2166136261;
  const full = `${scope}:${name}`;
  for (let i = 0; i < full.length; i += 1) {
    hash ^= full.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return `${scope}-${(hash >>> 0).toString(36)}`;
}

function splitListRows(value: string): string[] {
  if (value === "") {
    return [""];
  }
  return value.split(";");
}

function normalizePathKey(value: string): string {
  let trimmed = value.trim().replace(/^"+|"+$/g, "").toLowerCase();
  while (trimmed.length > 3 && (trimmed.endsWith("\\") || trimmed.endsWith("/"))) {
    trimmed = trimmed.slice(0, -1);
  }
  return trimmed;
}

function draftsFromSnapshot(snapshot: EnvSnapshot): VarDraft[] {
  return [...snapshot.system, ...snapshot.user].map((entry) => ({
    key: varKey(entry.scope, entry.name),
    scope: entry.scope,
    originalName: entry.name,
    name: entry.name,
    kind: entry.kind,
    isList: entry.isList,
    values: entry.isList ? splitListRows(entry.rawValue) : [entry.rawValue],
  }));
}

function storedValue(draft: VarDraft): string {
  return draft.isList ? draft.values.join(";") : (draft.values[0] ?? "");
}

function pairText(name: string, value: string) {
  return `${name.trim()}=${value}`;
}

function isGrouped(draft: VarDraft): boolean {
  return draft.values.length > 1;
}

function canReveal(expanded: string): boolean {
  const target = expanded.trim();
  return target.includes("\\") || target.includes("/");
}

function isPathName(name: string): boolean {
  return name.trim().toLowerCase() === "path";
}

function hasUnresolvedToken(expanded: string): boolean {
  return /%([^%\\\r\n/]+)%/.test(expanded);
}

interface SaveLine {
  id: string;
  text: string;
}

function scopeWord(scope: EnvScope) {
  return scope === "system" ? "System" : "User";
}

function clipValue(value: string) {
  const flat = value.replace(/\s+/g, " ").trim();
  if (flat.length <= 72) {
    return flat;
  }
  return `${flat.slice(0, 71)}…`;
}

function saveLines(drafts: VarDraft[], deletions: PendingDelete[], baselineByKey: Map<string, VarDraft>, rowDirty: (draft: VarDraft) => boolean): SaveLine[] {
  const lines: SaveLine[] = [];
  for (const deletion of deletions) {
    lines.push({
      id: `delete-${deletion.scope}-${deletion.name}`,
      text: `Delete ${scopeWord(deletion.scope)} ${deletion.name}.`,
    });
  }
  for (const draft of drafts) {
    if (!rowDirty(draft)) {
      continue;
    }
    const scope = scopeWord(draft.scope);
    const name = draft.name.trim();
    const base = baselineByKey.get(draft.key);
    if (!base || draft.originalName === "") {
      const value = clipValue(storedValue(draft));
      lines.push({
        id: draft.key,
        text: value ? `Add ${scope} ${name} set to ${value}.` : `Add ${scope} ${name} with an empty value.`,
      });
      continue;
    }
    const renamed = name !== base.name;
    const valueChanged = storedValue(draft) !== storedValue(base);
    if (renamed && valueChanged) {
      lines.push({ id: draft.key, text: `Rename ${scope} ${base.name} to ${name} and update its value.` });
    } else if (renamed) {
      lines.push({ id: draft.key, text: `Rename ${scope} ${base.name} to ${name}.` });
    } else {
      lines.push({ id: draft.key, text: `Update the value of ${scope} ${name}.` });
    }
  }
  return lines;
}

function summarizeFlags(rows: ValueFlag[][]): { flag: ValueFlag; count: number }[] {
  return FLAG_ORDER.flatMap((flag) => {
    const count = rows.filter((row) => row.includes(flag)).length;
    return count > 0 ? [{ flag, count }] : [];
  });
}

const CELL = "border-b border-zinc-800/80 px-3 py-1 align-middle";
const INPUT =
  "h-7 w-full min-w-0 bg-transparent font-mono text-xs text-zinc-100 outline-none placeholder:text-zinc-600 focus:rounded-sm focus:bg-zinc-950 focus:ring-1 focus:ring-sky-600";
const MARK = "rounded-sm bg-yellow-300 text-zinc-950";

function textHasMatch(text: string, query: string) {
  const needle = query.trim().toLowerCase();
  return needle !== "" && text.toLowerCase().includes(needle);
}

function Highlighted({ id, text, query }: { id: string; text: string; query: string }) {
  const needle = query.trim().toLowerCase();
  if (!needle) {
    return text;
  }
  const lower = text.toLowerCase();
  const parts: { text: string; match: boolean }[] = [];
  let index = 0;
  while (index < text.length) {
    const at = lower.indexOf(needle, index);
    if (at < 0) {
      parts.push({ text: text.slice(index), match: false });
      break;
    }
    if (at > index) {
      parts.push({ text: text.slice(index, at), match: false });
    }
    parts.push({ text: text.slice(at, at + needle.length), match: true });
    index = at + needle.length;
  }
  return parts.map((part, partIndex) =>
    part.match ? (
      <mark id={`${id}-m-${partIndex}`} key={partIndex} className={MARK}>
        {part.text}
      </mark>
    ) : (
      <span id={`${id}-t-${partIndex}`} key={partIndex}>
        {part.text}
      </span>
    ),
  );
}

export function EnvEditor() {
  const [snapshot, setSnapshot] = useState<EnvSnapshot | null>(null);
  const [drafts, setDrafts] = useState<VarDraft[]>([]);
  const [deletions, setDeletions] = useState<PendingDelete[]>([]);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [scopeFilter, setScopeFilter] = useState<ScopeFilter>("all");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<{ column: SortColumn; dir: SortDir } | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [review, setReview] = useState<SaveLine[] | null>(null);
  const [confirmRefresh, setConfirmRefresh] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const showToast = useCallback((text: string) => {
    setToast(text);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2000);
  }, []);

  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

  const { armed, confirm } = useConfirm();
  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const applySnapshot = useCallback((next: EnvSnapshot) => {
    setSnapshot(next);
    setDrafts(draftsFromSnapshot(next));
    setDeletions([]);
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      applySnapshot(await envEditorSnapshot());
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setLoading(false);
    }
  }, [applySnapshot, report]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const baseline = useMemo(() => (snapshot ? draftsFromSnapshot(snapshot) : []), [snapshot]);
  const baselineByKey = useMemo(() => new Map(baseline.map((row) => [row.key, row])), [baseline]);

  const entryMap = useMemo(() => {
    const map = new Map<string, EnvVarEntry>();
    if (!snapshot) {
      return map;
    }
    for (const entry of [...snapshot.system, ...snapshot.user]) {
      map.set(varKey(entry.scope, entry.name), entry);
    }
    return map;
  }, [snapshot]);

  const expansionLookup = useMemo(
    () => new Map(Object.entries(snapshot?.expansionVars ?? {})),
    [snapshot?.expansionVars],
  );

  const expandPreview = useCallback(
    (input: string) =>
      input.replace(/%([^%\\\r\n/]+)%/g, (whole, token: string) => {
        const hit = expansionLookup.get(token.toLowerCase());
        return hit !== undefined ? hit : whole;
      }),
    [expansionLookup],
  );

  const rowDirty = useCallback(
    (draft: VarDraft) => {
      const base = baselineByKey.get(draft.key);
      if (!base) {
        return true;
      }
      return draft.name.trim() !== base.name || storedValue(draft) !== storedValue(base);
    },
    [baselineByKey],
  );

  const dirty = deletions.length > 0 || drafts.some(rowDirty);
  const canEdit = snapshot?.isAdmin ?? false;
  const visibleDrafts = useMemo(() => {
    const scoped = scopeFilter === "all" ? drafts : drafts.filter((draft) => draft.scope === scopeFilter);
    const needle = query.trim().toLowerCase();
    if (!needle) {
      return scoped;
    }
    return scoped.filter(
      (draft) =>
        draft.name.toLowerCase().includes(needle) || draft.values.some((value) => value.toLowerCase().includes(needle)),
    );
  }, [drafts, query, scopeFilter]);
  const sortedDrafts = useMemo(() => {
    if (!sort) {
      return visibleDrafts;
    }
    const factor = sort.dir === "asc" ? 1 : -1;
    return [...visibleDrafts].sort((left, right) => {
      const leftText = sort.column === "key" ? left.name : storedValue(left);
      const rightText = sort.column === "key" ? right.name : storedValue(right);
      return leftText.localeCompare(rightText, undefined, { sensitivity: "base", numeric: true }) * factor;
    });
  }, [sort, visibleDrafts]);

  const toggleSort = useCallback((column: SortColumn) => {
    setSort((current) => {
      if (current?.column !== column) {
        return { column, dir: "asc" };
      }
      return { column, dir: current.dir === "asc" ? "desc" : "asc" };
    });
  }, []);

  const valueFlags = useMemo(() => {
    const pathCounts: Record<EnvScope, Map<string, number>> = { system: new Map(), user: new Map() };
    for (const draft of drafts) {
      if (!isPathName(draft.name)) {
        continue;
      }
      for (const value of draft.values) {
        const key = normalizePathKey(expandPreview(value));
        if (!key) {
          continue;
        }
        const counts = pathCounts[draft.scope];
        counts.set(key, (counts.get(key) ?? 0) + 1);
      }
    }

    const byDraft = new Map<string, ValueFlag[][]>();
    for (const draft of drafts) {
      const entry = entryMap.get(draft.key);
      const pathRow = isPathName(draft.name);
      const otherScope: EnvScope = draft.scope === "system" ? "user" : "system";
      byDraft.set(
        draft.key,
        draft.values.map((value) => {
          const flags: ValueFlag[] = [];
          const trimmed = value.trim();
          if (!trimmed) {
            return flags;
          }
          const expanded = expandPreview(trimmed);
          const key = normalizePathKey(expanded);
          if (pathRow && key) {
            const otherCount = pathCounts[otherScope].get(key) ?? 0;
            const sameCount = pathCounts[draft.scope].get(key) ?? 0;
            if (otherCount > 0) {
              flags.push(draft.scope === "system" ? "inUser" : "inSystem");
            }
            if (sameCount > 1) {
              flags.push("duplicate");
            }
          }
          const diag = entry?.items.find((item) => item.raw === trimmed);
          const sameAsSaved = entry !== undefined && trimmed === entry.rawValue.trim();
          if (diag?.exists === false || (sameAsSaved && entry.singleExists === false)) {
            flags.push("missing");
          }
          if ((diag?.unresolvedVars.length ?? 0) > 0 || hasUnresolvedToken(expanded)) {
            flags.push("unresolved");
          }
          return flags;
        }),
      );
    }
    return byDraft;
  }, [drafts, entryMap, expandPreview]);

  const scopePairFlags = useMemo(() => {
    const present: Record<EnvScope, Set<string>> = { system: new Set(), user: new Set() };
    for (const draft of drafts) {
      if (isPathName(draft.name)) {
        continue;
      }
      const name = draft.name.trim().toLowerCase();
      if (name) {
        present[draft.scope].add(name);
      }
    }
    const flags = new Map<string, ScopePairFlag>();
    for (const draft of drafts) {
      if (isPathName(draft.name)) {
        continue;
      }
      const name = draft.name.trim().toLowerCase();
      if (!name) {
        continue;
      }
      const other = draft.scope === "system" ? present.user : present.system;
      if (other.has(name)) {
        flags.set(draft.key, draft.scope === "system" ? "inUser" : "inSystem");
      }
    }
    return flags;
  }, [drafts]);

  const toggleExpanded = useCallback((key: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }
      return next;
    });
  }, []);

  const patchDraft = useCallback((key: string, update: (draft: VarDraft) => VarDraft) => {
    setDrafts((prev) => prev.map((draft) => (draft.key === key ? update(draft) : draft)));
  }, []);

  const cancel = useCallback(() => {
    if (!snapshot) {
      return;
    }
    setDrafts(draftsFromSnapshot(snapshot));
    setDeletions([]);
    setMessage(null);
  }, [snapshot]);

  const readyToSave = useCallback(() => {
    if (!snapshot || saving || !canEdit) {
      return false;
    }
    const pending = drafts.filter(rowDirty);
    if (pending.length === 0 && deletions.length === 0) {
      return false;
    }
    const blank = pending.find((draft) => draft.name.trim() === "");
    if (blank) {
      report("Variable name cannot be empty.", true);
      return false;
    }
    const seen = new Set<string>();
    for (const draft of drafts) {
      const id = varKey(draft.scope, draft.name.trim());
      if (seen.has(id)) {
        report(`Two ${scopeWord(draft.scope)} variables are both named ${draft.name.trim()}.`, true);
        return false;
      }
      seen.add(id);
    }
    return true;
  }, [canEdit, deletions.length, drafts, report, rowDirty, saving, snapshot]);

  const requestSave = useCallback(() => {
    if (!readyToSave()) {
      return;
    }
    setReview(saveLines(drafts, deletions, baselineByKey, rowDirty));
  }, [baselineByKey, deletions, drafts, readyToSave, rowDirty]);

  const saveAll = useCallback(async () => {
    if (!readyToSave()) {
      return;
    }
    const pending = drafts.filter(rowDirty);
    setReview(null);
    setSaving(true);
    try {
      let next: EnvSnapshot | null = null;
      for (const deletion of deletions) {
        next = await envEditorDelete(deletion.scope, deletion.name);
      }
      for (const draft of pending) {
        next = await envEditorSave({
          scope: draft.scope,
          name: draft.name.trim(),
          originalName: draft.originalName === "" ? null : draft.originalName,
          kind: draft.kind,
          value: storedValue(draft),
        });
      }
      if (!next) {
        return;
      }
      applySnapshot(next);
      report("Saved environment variables and broadcast WM_SETTINGCHANGE.");
    } catch (caught) {
      report(messageOf(caught), true);
      try {
        const latest = await envEditorSnapshot();
        const fresh = draftsFromSnapshot(latest);
        const freshKeys = new Set(fresh.map((row) => row.key));
        const stillDeleting = new Set(
          deletions
            .filter((deletion) => freshKeys.has(varKey(deletion.scope, deletion.name)))
            .map((deletion) => varKey(deletion.scope, deletion.name)),
        );
        setSnapshot(latest);
        setDeletions((current) => current.filter((deletion) => stillDeleting.has(varKey(deletion.scope, deletion.name))));
        setDrafts((current) => {
          const pendingLeft = new Map(
            current
              .filter((row) => freshKeys.has(row.key) && !stillDeleting.has(row.key))
              .map((row) => [row.key, row]),
          );
          const kept = fresh
            .filter((row) => !stillDeleting.has(row.key))
            .map((row) => pendingLeft.get(row.key) ?? row);
          const unsavedNew = current.filter((row) => {
            if (row.originalName !== "") {
              return false;
            }
            const named = row.name.trim();
            return named === "" || !freshKeys.has(varKey(row.scope, named));
          });
          return [...unsavedNew, ...kept];
        });
      } catch {
        // The error above is the one to show.
      }
    } finally {
      setSaving(false);
    }
  }, [applySnapshot, deletions, drafts, readyToSave, report, rowDirty]);

  const deleteVariable = useCallback((draft: VarDraft) => {
    if (draft.originalName !== "") {
      setDeletions((prev) => [...prev, { scope: draft.scope, name: draft.originalName }]);
    }
    setDrafts((prev) => prev.filter((row) => row.key !== draft.key));
    setExpanded((prev) => {
      const next = new Set(prev);
      next.delete(draft.key);
      return next;
    });
  }, []);

  const toneFor = useCallback(
    (draft: VarDraft, value: string): ValueTone => {
      const trimmed = value.trim();
      if (!trimmed) {
        return "empty";
      }
      const expanded = expandPreview(trimmed);
      const key = normalizePathKey(expanded);
      if (key) {
        const copies = draft.values.filter((row) => normalizePathKey(expandPreview(row)) === key).length;
        if (copies > 1) {
          return "duplicate";
        }
      }
      const entry = entryMap.get(draft.key);
      const diag = entry?.items.find((item) => item.raw === trimmed);
      const sameAsSaved = entry !== undefined && trimmed === entry.rawValue.trim();
      if (diag?.exists === false || (sameAsSaved && entry.singleExists === false)) {
        return "missing";
      }
      return "plain";
    },
    [entryMap, expandPreview],
  );

  const addScope: EnvScope = scopeFilter === "system" ? "system" : "user";

  const addRow = useCallback(() => {
    if (saving || !canEdit) {
      return;
    }
    const key = `new-${addScope}-${crypto.randomUUID()}`;
    setDrafts((prev) => [
      {
        key,
        scope: addScope,
        originalName: "",
        name: "",
        kind: "string",
        isList: false,
        values: [""],
      },
      ...prev,
    ]);
    setMessage(null);
    const rowId = `env-var-${key}`;
    window.setTimeout(() => {
      const name = document.getElementById(`${rowId}-name`);
      name?.scrollIntoView({ block: "nearest" });
      name?.focus();
    }, 0);
  }, [addScope, canEdit, saving]);

  const restartAsAdmin = useCallback(() => {
    void storageRelaunchAdmin().catch((caught) => report(messageOf(caught), true));
  }, [report]);

  const copyPair = useCallback(
    (name: string, value: string) => {
      const label = name.trim() || "variable";
      void navigator.clipboard.writeText(pairText(name, value)).then(
        () => showToast(`Copied ${label}.`),
        (caught) => report(messageOf(caught), true),
      );
    },
    [report, showToast],
  );

  const requestRefresh = useCallback(() => {
    if (loading) {
      return;
    }
    if (dirty) {
      setConfirmRefresh(true);
      return;
    }
    void refresh();
  }, [dirty, loading, refresh]);

  const confirmAndRefresh = useCallback(() => {
    setConfirmRefresh(false);
    void refresh();
  }, [refresh]);

  const copyVisible = useCallback(() => {
    const text = sortedDrafts
      .map((draft) => `${scopeWord(draft.scope)} ${pairText(draft.name, draft.values.join(";"))}`)
      .join("\r\n");
    void navigator.clipboard.writeText(text).then(
      () => showToast(`Copied ${sortedDrafts.length} variables.`),
      (caught) => report(messageOf(caught), true),
    );
  }, [report, showToast, sortedDrafts]);

  const revealValue = useCallback(
    (value: string) => {
      const target = expandPreview(value).trim();
      if (!target) {
        return;
      }
      void revealPath(target).catch((caught) => report(messageOf(caught), true));
    },
    [expandPreview, report],
  );

  return (
    <section id="env-editor-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="env-editor-header" className="grid grid-cols-[1fr_auto_1fr] items-center gap-3 border-b border-zinc-800 px-3 py-2">
        <div id="env-editor-header-start" className="flex min-w-0 items-center gap-3">
          <div id="env-editor-search" className="relative w-44 shrink-0">
            <Search
              id="env-editor-search-icon"
              className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              id="env-editor-search-input"
              type="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Search"
              aria-label="Search variables"
              className="h-7 w-full rounded-md border border-zinc-700 bg-zinc-950 pr-7 pl-7 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-sky-600 focus:outline-none [&::-webkit-search-cancel-button]:hidden"
            />
            {query ? (
              <button
                id="env-editor-search-clear"
                type="button"
                title="Clear search"
                onClick={() => setQuery("")}
                className="absolute top-1/2 right-1 flex size-5 -translate-y-1/2 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200"
              >
                <X id="env-editor-search-clear-icon" className="size-3.5" aria-hidden="true" />
              </button>
            ) : null}
          </div>
          <div
            id="env-editor-scope-filter"
            role="radiogroup"
            aria-label="Which variables"
            className="inline-flex shrink-0 rounded-md border border-zinc-700 bg-zinc-950 p-0.5"
          >
            {SCOPE_FILTERS.map((option) => (
              <button
                id={`env-editor-scope-${option.id}`}
                key={option.id}
                type="button"
                role="radio"
                aria-checked={scopeFilter === option.id}
                onClick={() => setScopeFilter(option.id)}
                className={cn(
                  "rounded px-2 py-0.5 text-xs",
                  scopeFilter === option.id ? "bg-zinc-700 text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
                )}
              >
                {option.label}
              </button>
            ))}
          </div>
          {dirty && !saving ? (
            <span id="env-editor-dirty" className="truncate text-xs text-amber-300">
              Unsaved changes
            </span>
          ) : null}
        </div>
        <div id="env-editor-header-center" className="flex items-center gap-2">
          <Button
            id="env-editor-add"
            variant="outline"
            size="sm"
            disabled={saving || !canEdit}
            title={canEdit ? `Add a ${addScope === "system" ? "System" : "User"} variable` : "Restart as administrator to edit environment variables."}
            onClick={addRow}
          >
            <Plus id="env-editor-add-icon" className="size-3.5" aria-hidden="true" />
            Add row
          </Button>
          <Button
            id="env-editor-copy-visible"
            variant="outline"
            size="sm"
            disabled={!snapshot || sortedDrafts.length === 0}
            title="Copy the key and value rows shown in the table"
            onClick={copyVisible}
          >
            <Copy id="env-editor-copy-visible-icon" className="size-3.5" aria-hidden="true" />
            Copy visible
          </Button>
          <Button
            id="env-editor-refresh"
            variant="outline"
            size="sm"
            disabled={loading}
            title={dirty ? "Refresh will lose all changes" : "Refresh environment variables"}
            aria-label="Refresh"
            onClick={requestRefresh}
            className="size-7 px-0"
          >
            <RefreshCw
              id="env-editor-refresh-icon"
              className={cn("size-3.5", loading && "animate-spin")}
              aria-hidden="true"
            />
          </Button>
        </div>
        <div id="env-editor-header-actions" className="flex items-center justify-end gap-2">
          <Button id="env-editor-cancel" variant="outline" size="sm" disabled={!canEdit || !dirty || saving} onClick={cancel}>
            Cancel
          </Button>
          <Button id="env-editor-save" variant="primary" size="sm" disabled={!canEdit || !dirty || saving} onClick={requestSave}>
            {saving ? "Saving..." : "Save"}
          </Button>
        </div>
      </header>

      {snapshot && !canEdit ? (
        <div
          id="env-editor-admin"
          className="flex items-center gap-3 border-b border-amber-900 bg-amber-950/40 px-3 py-2 text-sm text-amber-200"
        >
          <span id="env-editor-admin-text" className="flex-1">
            Restart as administrator to edit environment variables.
          </span>
          <Button id="env-editor-admin-restart" variant="outline" size="sm" onClick={restartAsAdmin}>
            Restart as administrator
          </Button>
        </div>
      ) : null}

      {message ? (
        <p
          id="env-editor-message"
          className={cn(
            "border-b px-3 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}

      <div id="env-editor-table-wrap" className="min-h-0 flex-1 overflow-auto">
        <table id="env-editor-table" className="w-full min-w-[920px] table-fixed border-collapse text-left text-xs">
          <colgroup id="env-editor-cols">
            <col id="env-editor-col-scope-width" className="w-28" />
            <col id="env-editor-col-key-width" className="w-64" />
            <col id="env-editor-col-value-width" />
            <col id="env-editor-col-errors-width" className="w-44" />
            <col id="env-editor-col-actions-width" className="w-44" />
          </colgroup>
          <thead id="env-editor-head" className="sticky top-0 z-10 bg-zinc-950 text-zinc-500">
            <tr id="env-editor-head-row">
              <th id="env-editor-col-scope" className="w-28 border-b border-zinc-800 px-2 py-2 font-medium">
                System or User
              </th>
              <SortHeader
                id="env-editor-col-key"
                label="Key"
                column="key"
                sort={sort}
                onSort={toggleSort}
                className="w-64 border-b border-zinc-800 px-3 py-2 font-medium"
              />
              <SortHeader
                id="env-editor-col-value"
                label="Value"
                column="value"
                sort={sort}
                onSort={toggleSort}
                className="border-b border-zinc-800 px-3 py-2 font-medium"
              />
              <th id="env-editor-col-errors" className="w-44 border-b border-zinc-800 px-3 py-2 font-medium">
                Errors
              </th>
              <th id="env-editor-col-actions" className="w-44 border-b border-zinc-800 px-3 py-2 text-right font-medium">
                Actions
              </th>
            </tr>
          </thead>
          <tbody id="env-editor-body">
            {visibleDrafts.length === 0 ? (
              <tr id="env-editor-empty">
                <td id="env-editor-empty-cell" colSpan={5} className="px-3 py-10 text-center text-zinc-500">
                  {loading || !snapshot
                    ? "Loading environment variables..."
                    : drafts.length === 0
                      ? "No environment variables."
                      : query.trim()
                        ? "No matching variables."
                        : scopeFilter === "system"
                          ? "No system environment variables."
                          : "No user environment variables."}
                </td>
              </tr>
            ) : (
              sortedDrafts.map((draft) => {
                const rowId = `env-var-${rowDomId(draft)}`;
                const grouped = isGrouped(draft);
                const open = grouped && expanded.has(draft.key);
                const locked = !canEdit || saving;
                const changed = rowDirty(draft);
                const single = draft.values[0] ?? "";
                const singleTone = grouped ? "plain" : toneFor(draft, single);
                const singleExpanded = expandPreview(single);
                const scopeLabel = draft.scope === "system" ? "System" : "User";
                const rowFlags = valueFlags.get(draft.key) ?? draft.values.map(() => []);
                const scopePair = scopePairFlags.get(draft.key) ?? null;

                return (
                  <VariableRows
                    key={draft.key}
                    rowId={rowId}
                    draft={draft}
                    rowFlags={rowFlags}
                    scopePair={scopePair}
                    grouped={grouped}
                    open={open}
                    locked={locked}
                    changed={changed}
                    scopeLabel={scopeLabel}
                    query={query}
                    single={single}
                    singleTone={singleTone}
                    singleExpanded={singleExpanded}
                    armed={armed}
                    onToggle={() => toggleExpanded(draft.key)}
                    onName={(name) => patchDraft(draft.key, (row) => ({ ...row, name }))}
                    onValue={(valueIndex, value) =>
                      patchDraft(draft.key, (row) => {
                        const values = [...row.values];
                        values[valueIndex] = value;
                        return { ...row, values };
                      })
                    }
                    onMove={(from, to) =>
                      patchDraft(draft.key, (row) => {
                        if (to < 0 || to >= row.values.length || from === to) {
                          return row;
                        }
                        const values = [...row.values];
                        const [moved] = values.splice(from, 1);
                        values.splice(to, 0, moved);
                        return { ...row, values };
                      })
                    }
                    onRemoveValue={(valueIndex) =>
                      patchDraft(draft.key, (row) => {
                        const values = row.values.filter((_, item) => item !== valueIndex);
                        return { ...row, values: values.length > 0 ? values : [""] };
                      })
                    }
                    onAddValue={() => {
                      const nextIndex = draft.values.length;
                      patchDraft(draft.key, (row) => ({
                        ...row,
                        isList: true,
                        values: [...row.values, ""],
                      }));
                      setExpanded((prev) => {
                        const next = new Set(prev);
                        next.add(draft.key);
                        return next;
                      });
                      const inputId = `${rowId}-v-${nextIndex}-input`;
                      window.setTimeout(() => {
                        document.getElementById(inputId)?.focus();
                      }, 0);
                    }}
                    onDelete={() =>
                      draft.originalName === ""
                        ? deleteVariable(draft)
                        : confirm(`del-${draft.key}`, () => deleteVariable(draft))
                    }
                    onCopy={(value) => copyPair(draft.name, value)}
                    onReveal={revealValue}
                    toneFor={(value) => toneFor(draft, value)}
                    expandPreview={expandPreview}
                  />
                );
              })
            )}
          </tbody>
        </table>
      </div>
      <Dialog
        id="env-editor-refresh-confirm"
        title="Refresh environment variables"
        open={confirmRefresh}
        onClose={() => setConfirmRefresh(false)}
        onEnter={confirmAndRefresh}
        panelClassName="max-w-md"
      >
        <p id="env-editor-refresh-confirm-lead" className="text-sm text-zinc-300">
          Refresh will lose all changes. Please confirm before refreshing.
        </p>
        <div id="env-editor-refresh-confirm-actions" className="mt-4 flex justify-end gap-2">
          <Button id="env-editor-refresh-confirm-cancel" variant="ghost" onClick={() => setConfirmRefresh(false)}>
            Cancel
          </Button>
          <Button id="env-editor-refresh-confirm-ok" variant="primary" autoFocus onClick={confirmAndRefresh}>
            Refresh
          </Button>
        </div>
      </Dialog>
      <Dialog
        id="env-editor-save-review"
        title="Save environment variables"
        open={review !== null}
        onClose={() => setReview(null)}
        onEnter={() => void saveAll()}
        panelClassName="max-w-lg"
      >
        <p id="env-editor-save-review-lead" className="text-sm text-zinc-300">
          These changes will be written, then Windows will be notified.
        </p>
        <ul id="env-editor-save-review-list" className="mt-3 flex flex-col gap-1.5">
          {(review ?? []).map((line, index) => (
            <li id={`env-editor-save-review-line-${index}`} key={line.id} className="text-sm text-zinc-100">
              {line.text}
            </li>
          ))}
        </ul>
        <div id="env-editor-save-review-actions" className="mt-4 flex justify-end gap-2">
          <Button id="env-editor-save-review-cancel" variant="ghost" onClick={() => setReview(null)}>
            Cancel
          </Button>
          <Button id="env-editor-save-review-confirm" variant="primary" autoFocus onClick={() => void saveAll()}>
            Save
          </Button>
        </div>
      </Dialog>
      {toast ? (
        <div
          id="env-editor-toast"
          role="status"
          className="fixed right-4 bottom-4 z-50 rounded-md border border-zinc-700 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 shadow-lg"
        >
          {toast}
        </div>
      ) : null}
    </section>
  );
}

function SortHeader({
  id,
  label,
  column,
  sort,
  onSort,
  className,
}: {
  id: string;
  label: string;
  column: SortColumn;
  sort: { column: SortColumn; dir: SortDir } | null;
  onSort: (column: SortColumn) => void;
  className: string;
}) {
  const active = sort?.column === column;
  return (
    <th id={id} aria-sort={active ? (sort.dir === "asc" ? "ascending" : "descending") : "none"} className={className}>
      <button
        id={`${id}-sort`}
        type="button"
        onClick={() => onSort(column)}
        className={cn("inline-flex items-center gap-1 font-medium", active ? "text-zinc-100" : "hover:text-zinc-200")}
      >
        {label}
        {active ? (
          sort.dir === "asc" ? (
            <ArrowUp id={`${id}-sort-icon`} className="size-3" aria-hidden="true" />
          ) : (
            <ArrowDown id={`${id}-sort-icon`} className="size-3" aria-hidden="true" />
          )
        ) : null}
      </button>
    </th>
  );
}

function VariableRows({
  rowId,
  draft,
  rowFlags,
  scopePair,
  grouped,
  open,
  locked,
  changed,
  scopeLabel,
  query,
  single,
  singleTone,
  singleExpanded,
  armed,
  onToggle,
  onName,
  onValue,
  onMove,
  onRemoveValue,
  onAddValue,
  onDelete,
  onCopy,
  onReveal,
  toneFor,
  expandPreview,
}: {
  rowId: string;
  draft: VarDraft;
  rowFlags: ValueFlag[][];
  scopePair: ScopePairFlag | null;
  grouped: boolean;
  open: boolean;
  locked: boolean;
  changed: boolean;
  scopeLabel: string;
  query: string;
  single: string;
  singleTone: ValueTone;
  singleExpanded: string;
  armed: string | null;
  onToggle: () => void;
  onName: (name: string) => void;
  onValue: (index: number, value: string) => void;
  onMove: (from: number, to: number) => void;
  onRemoveValue: (index: number) => void;
  onAddValue: () => void;
  onDelete: () => void;
  onCopy: (value: string) => void;
  onReveal: (value: string) => void;
  toneFor: (value: string) => ValueTone;
  expandPreview: (value: string) => string;
}) {
  const deleteArmed = armed === `del-${draft.key}`;
  const rowTint = changed ? "bg-amber-950/25" : undefined;
  const needle = query.trim().toLowerCase();
  const searchHidesValues = needle !== "" && draft.values.some((value) => value.toLowerCase().includes(needle));
  const rowSummary = [
    ...(scopePair ? [{ flag: scopePair, count: 1 }] : []),
    ...(grouped ? summarizeFlags(rowFlags) : (rowFlags[0] ?? []).map((flag) => ({ flag, count: 1 }))),
  ];

  return (
    <>
      <tr id={rowId} className={cn("hover:bg-zinc-900/50", rowTint, open && "bg-zinc-900/70")}>
        <td id={`${rowId}-scope`} className={CELL}>
          <span
            id={`${rowId}-scope-badge`}
            title={scopeLabel}
            className={cn(
              "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px]",
              draft.scope === "system" ? "bg-zinc-800 text-zinc-300" : "bg-sky-500/15 text-sky-300",
            )}
          >
            {scopeLabel}
          </span>
        </td>
        <td id={`${rowId}-key`} className={CELL}>
          <div id={`${rowId}-key-wrap`} className="flex items-center gap-1">
            {grouped ? (
              <button
                id={`${rowId}-toggle`}
                type="button"
                aria-expanded={open}
                aria-controls={`${rowId}-values`}
                title={open ? "Collapse values" : "Expand values"}
                onClick={onToggle}
                className="flex size-5 shrink-0 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
              >
                {open ? (
                  <ChevronDown id={`${rowId}-toggle-icon`} className="size-3.5" aria-hidden="true" />
                ) : (
                  <ChevronRight id={`${rowId}-toggle-icon`} className="size-3.5" aria-hidden="true" />
                )}
              </button>
            ) : (
              <span id={`${rowId}-toggle-spacer`} className="size-5 shrink-0" />
            )}
            <MatchInput
              id={`${rowId}-name`}
              value={draft.name}
              query={query}
              readOnly={locked}
              disabled={locked}
              spellCheck={false}
              autoComplete="off"
              aria-label={`${scopeLabel} variable name`}
              placeholder="Name"
              onChange={(event) => onName(event.target.value)}
              className={cn(INPUT, "font-semibold disabled:opacity-100", locked && "cursor-default text-zinc-400")}
            />
          </div>
        </td>
        <td id={`${rowId}-value`} className={CELL}>
          {grouped ? (
            <button
              id={`${rowId}-summary`}
              type="button"
              onClick={onToggle}
              className="flex h-7 w-full min-w-0 items-center text-left font-mono text-xs text-zinc-300"
            >
              <span id={`${rowId}-summary-count`} className="shrink-0 text-zinc-500">
                {draft.values.length} values
              </span>
              <span id={`${rowId}-summary-preview`} className="ml-2 truncate text-zinc-400">
                <Highlighted
                  id={`${rowId}-summary-marks`}
                  text={draft.values.filter((value) => value.trim() !== "").join(" · ")}
                  query={query}
                />
              </span>
            </button>
          ) : (
            <ValueField
              id={`${rowId}-input`}
              value={single}
              query={query}
              locked={locked}
              tone={singleTone}
              expanded={singleExpanded}
              onChange={(value) => onValue(0, value)}
            />
          )}
        </td>
        <td id={`${rowId}-errors`} className={CELL}>
          <ErrorFlags id={`${rowId}-error-flags`} items={rowSummary} counted={grouped} />
        </td>
        <td id={`${rowId}-actions`} className={CELL}>
          <div id={`${rowId}-action-bar`} className="flex items-center justify-end gap-0.5">
            <Button
              id={`${rowId}-add-value`}
              variant="ghost"
              size="xs"
              disabled={locked}
              title="Add a value"
              onClick={onAddValue}
            >
              <Plus id={`${rowId}-add-value-icon`} className="size-3.5" aria-hidden="true" />
            </Button>
            {!grouped && canReveal(singleExpanded) ? (
              <Button
                id={`${rowId}-reveal`}
                variant="ghost"
                size="xs"
                title={singleExpanded !== single ? `Reveal ${singleExpanded}` : "Reveal in Explorer"}
                onClick={() => onReveal(single)}
              >
                <FolderOpen id={`${rowId}-reveal-icon`} className="size-3.5" aria-hidden="true" />
              </Button>
            ) : null}
            <Button
              id={`${rowId}-copy`}
              variant="ghost"
              size="xs"
              title={grouped ? "Copy the key and all of its values" : "Copy the key and value"}
              onClick={() => onCopy(draft.values.join(";"))}
            >
              <Copy id={`${rowId}-copy-icon`} className="size-3.5" aria-hidden="true" />
            </Button>
            <Button
              id={`${rowId}-delete`}
              variant={deleteArmed ? "destructive" : "ghost"}
              size="xs"
              disabled={locked}
              title={deleteArmed ? "Click again to delete" : "Delete variable"}
              onClick={onDelete}
            >
              <Trash2 id={`${rowId}-delete-icon`} className="size-3.5" aria-hidden="true" />
            </Button>
          </div>
        </td>
      </tr>
      {open
        ? draft.values.flatMap((value, valueIndex) => {
            if (searchHidesValues && !value.toLowerCase().includes(needle)) {
              return [];
            }
            const itemId = `${rowId}-v-${valueIndex}`;
            const tone = toneFor(value);
            const expanded = expandPreview(value);
            const itemFlags = (rowFlags[valueIndex] ?? []).map((flag) => ({ flag, count: 1 }));
            return (
              <tr id={itemId} key={`${draft.key}-${valueIndex}`} className={cn("bg-zinc-950/50", rowTint)}>
                <td id={`${itemId}-scope`} className={CELL} />
                <td id={`${itemId}-key`} className={CELL} />
                <td id={`${itemId}-value`} className={cn(CELL, "pl-9")}>
                  <ValueField
                    id={`${itemId}-input`}
                    value={value}
                    query={query}
                    locked={locked}
                    tone={tone}
                    expanded={expanded}
                    onChange={(next) => onValue(valueIndex, next)}
                  />
                  </td>
                <td id={`${itemId}-errors`} className={CELL}>
                  <ErrorFlags id={`${itemId}-error-flags`} items={itemFlags} />
                </td>
                <td id={`${itemId}-actions`} className={CELL}>
                  <div id={`${itemId}-action-bar`} className="flex items-center justify-end gap-0.5">
                    <Button
                      id={`${itemId}-up`}
                      variant="ghost"
                      size="xs"
                      disabled={locked || valueIndex === 0}
                      title="Move up"
                      onClick={() => onMove(valueIndex, valueIndex - 1)}
                    >
                      <ArrowUp id={`${itemId}-up-icon`} className="size-3" aria-hidden="true" />
                    </Button>
                    <Button
                      id={`${itemId}-down`}
                      variant="ghost"
                      size="xs"
                      disabled={locked || valueIndex === draft.values.length - 1}
                      title="Move down"
                      onClick={() => onMove(valueIndex, valueIndex + 1)}
                    >
                      <ArrowDown id={`${itemId}-down-icon`} className="size-3" aria-hidden="true" />
                    </Button>
                          {canReveal(expanded) ? (
                            <Button
                              id={`${itemId}-reveal`}
                              variant="ghost"
                              size="xs"
                              title={expanded !== value ? `Reveal ${expanded}` : "Reveal in Explorer"}
                              onClick={() => onReveal(value)}
                            >
                        <FolderOpen id={`${itemId}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                      </Button>
                    ) : null}
                    <Button
                      id={`${itemId}-copy`}
                      variant="ghost"
                      size="xs"
                      title="Copy the key and this value"
                      onClick={() => onCopy(value)}
                    >
                      <Copy id={`${itemId}-copy-icon`} className="size-3.5" aria-hidden="true" />
                    </Button>
                    <Button
                      id={`${itemId}-remove`}
                      variant="ghost"
                      size="xs"
                      disabled={locked}
                      title="Remove value"
                      onClick={() => onRemoveValue(valueIndex)}
                    >
                      <Trash2 id={`${itemId}-remove-icon`} className="size-3.5 text-zinc-400" aria-hidden="true" />
                    </Button>
                  </div>
                </td>
              </tr>
            );
          })
        : null}
    </>
  );
}

function ErrorFlags({
  id,
  items,
  counted = false,
}: {
  id: string;
  items: { flag: ValueFlag; count: number }[];
  counted?: boolean;
}) {
  if (items.length === 0) {
    return null;
  }
  return (
    <div id={id} className="flex flex-wrap items-center gap-1">
      {items.map((item) => {
        const meta = FLAG_META[item.flag];
        const label = counted && item.count > 1 ? `${meta.label} ${item.count}` : meta.label;
        return (
          <span
            id={`${id}-${item.flag}`}
            key={item.flag}
            title={counted && item.count > 1 ? `${item.count} values. ${meta.title}` : meta.title}
            className={cn("rounded px-1.5 py-0.5 text-[10px]", meta.className)}
          >
            {label}
          </span>
        );
      })}
    </div>
  );
}

function MatchInput({
  id,
  value,
  query,
  className,
  ...props
}: ComponentProps<"input"> & { id: string; value: string; query: string }) {
  const matched = textHasMatch(value, query);
  return (
    <div id={`${id}-match`} className="relative min-w-0 flex-1">
      {matched ? (
        <div
          id={`${id}-highlight`}
          aria-hidden="true"
          className={cn(className, "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-nowrap")}
        >
          <Highlighted id={`${id}-marks`} text={value} query={query} />
        </div>
      ) : null}
      <input
        id={id}
        value={value}
        className={cn(
          className,
          "relative bg-transparent",
          matched && "text-transparent caret-zinc-100 focus:bg-transparent disabled:text-transparent",
        )}
        {...props}
      />
    </div>
  );
}

function ValueField({
  id,
  value,
  query,
  locked,
  tone,
  expanded,
  onChange,
}: {
  id: string;
  value: string;
  query: string;
  locked: boolean;
  tone: ValueTone;
  expanded: string;
  onChange: (value: string) => void;
}) {
  const title =
    tone === "missing"
      ? "This folder or file does not exist on disk."
      : tone === "duplicate"
        ? "Resolves to the same path as another value."
        : tone === "empty"
          ? "Empty value."
          : expanded !== value
            ? `Expanded: ${expanded}`
            : undefined;

  return (
    <MatchInput
      id={id}
      value={value}
      query={query}
      readOnly={locked}
      disabled={locked}
      spellCheck={false}
      autoComplete="off"
      placeholder="(empty)"
      title={title}
      aria-label="Variable value"
      onChange={(event) => onChange(event.target.value)}
      className={cn(
        INPUT,
        "disabled:opacity-100",
        locked && "cursor-default",
        tone === "missing" && "text-red-300",
        tone === "duplicate" && "text-amber-200",
        tone === "empty" && "text-zinc-500",
      )}
    />
  );
}
