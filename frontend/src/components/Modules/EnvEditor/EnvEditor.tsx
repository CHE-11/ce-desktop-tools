import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  GripVertical,
  List,
  Plus,
  RefreshCw,
  Search,
  ShieldAlert,
  Sparkles,
  Trash2,
  Undo2,
  Upload,
  X,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type CSSProperties, type DragEvent } from "react";
import type {
  EnvEntryIssue,
  EnvScope,
  EnvSnapshot,
  EnvValueKind,
  EnvVarEntry,
  ImportPreview,
  WhereMatch,
} from "../../../../../types/env-editor";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import {
  envEditorApplyImport,
  envEditorDelete,
  envEditorExport,
  envEditorPreviewImport,
  envEditorSave,
  envEditorSnapshot,
  envEditorWhere,
} from "../../../lib/env-editor-client";
import { messageOf } from "../../../lib/message";
import { shellOpenRegedit } from "../../../lib/shell-menu-client";
import { storageRelaunchAdmin } from "../../../lib/storage-client";
import { useConfirm } from "../../../lib/use-confirm";
import { useResizableWidth } from "../../../lib/use-resizable-width";
import { Button } from "../../Button";
import { PathPresetPanel } from "./PathPresetPanel";

type ViewMode = "split" | "user" | "system" | "effective";
type FilterKind = "all" | "issues" | "list" | "expandable";
type EnvEditorTab = "all" | "addPath" | "newVar";

const TABS: { id: EnvEditorTab; label: string; icon: LucideIcon }[] = [
  { id: "all", label: "All Variables", icon: List },
  { id: "addPath", label: "Add to PATH", icon: Sparkles },
  { id: "newVar", label: "New Variable", icon: Plus },
];

interface UndoAction {
  label: string;
  apply: () => Promise<EnvSnapshot>;
}

interface EditorDraft {
  isNew: boolean;
  scope: EnvScope;
  originalName: string | null;
  name: string;
  kind: EnvValueKind;
  listMode: boolean;
  rawValue: string;
  listRows: string[];
}

type RowIssue = "missing" | "duplicate" | "empty" | "unresolvedVar";
type RowSortKey = "index" | "issue" | "name";

interface RowSort {
  key: RowSortKey;
  dir: "asc" | "desc";
}

interface DraftRow {
  row: string;
  index: number;
  expanded: string;
  hasTokens: boolean;
  issues: RowIssue[];
  exists: boolean | null;
}

interface SearchHit {
  kind: "name" | "value" | "item";
  /** Position in the variable's `;`-separated list, which matches the editor row index. */
  index: number | null;
  raw: string;
  expanded: string;
  rawMatch: boolean;
}

interface FocusRow {
  index: number;
  nonce: number;
}

interface PendingImport {
  path: string;
  preview: ImportPreview;
  includeSystem: boolean;
  includeUser: boolean;
}

const LIST_NAMES = new Set([
  "PATH",
  "PATHEXT",
  "PSMODULEPATH",
  "CLASSPATH",
  "INCLUDE",
  "LIB",
  "LIBPATH",
  "PYTHONPATH",
  "NODE_PATH",
]);

const ISSUE_META: Record<EnvEntryIssue, { label: string; className: string; title: string }> = {
  missing: {
    label: "Missing",
    className: "bg-red-500/15 text-red-300",
    title: "One or more referenced folders/files do not exist on disk.",
  },
  duplicate: {
    label: "Duplicate",
    className: "bg-amber-500/15 text-amber-300",
    title: "Contains duplicate entries.",
  },
  empty: {
    label: "Empty item",
    className: "bg-amber-500/15 text-amber-300",
    title: "Contains empty semicolon-separated segments.",
  },
  unresolvedVar: {
    label: "Unresolved %VAR%",
    className: "bg-amber-500/15 text-amber-300",
    title: "References an environment variable that is not defined.",
  },
  shouldBeExpand: {
    label: "Use EXPAND_SZ",
    className: "bg-sky-500/15 text-sky-300",
    title: "Uses %VAR% syntax while stored as REG_SZ instead of REG_EXPAND_SZ.",
  },
};

const ROW_ISSUE_ORDER: RowIssue[] = ["missing", "duplicate", "empty", "unresolvedVar"];

const ROW_ISSUE_META: Record<RowIssue, { label: string; className: string; title: string }> = {
  missing: {
    label: "Missing",
    className: "bg-red-500/15 text-red-300",
    title: "This folder or file does not exist on disk.",
  },
  duplicate: {
    label: "Duplicate",
    className: "bg-amber-500/15 text-amber-300",
    title: "Resolves to the same path as another row.",
  },
  empty: {
    label: "Empty",
    className: "bg-amber-500/15 text-amber-300",
    title: "Blank row; saves as an empty semicolon-separated segment.",
  },
  unresolvedVar: {
    label: "Unresolved %VAR%",
    className: "bg-amber-500/15 text-amber-300",
    title: "References an environment variable that is not defined.",
  },
};

const MAX_INLINE_HITS = 6;

function varKey(scope: EnvScope, name: string) {
  return `${scope}:${name.toLowerCase()}`;
}

function HighlightedText({ id, text, needle }: { id: string; text: string; needle: string }) {
  if (!needle) {
    return <span id={id}>{text}</span>;
  }
  const lower = text.toLowerCase();
  const parts: { text: string; match: boolean }[] = [];
  let from = 0;
  let at = lower.indexOf(needle);
  while (at !== -1) {
    if (at > from) {
      parts.push({ text: text.slice(from, at), match: false });
    }
    parts.push({ text: text.slice(at, at + needle.length), match: true });
    from = at + needle.length;
    at = lower.indexOf(needle, from);
  }
  if (from < text.length) {
    parts.push({ text: text.slice(from), match: false });
  }
  return (
    <span id={id}>
      {parts.map((part, i) =>
        part.match ? (
          <mark id={`${id}-m${i}`} key={i} className="rounded-sm bg-amber-400/30 px-px text-amber-100">
            {part.text}
          </mark>
        ) : (
          <span id={`${id}-t${i}`} key={i}>
            {part.text}
          </span>
        ),
      )}
    </span>
  );
}

function issueRank(issues: RowIssue[]): number {
  return issues.length === 0 ? ROW_ISSUE_ORDER.length : Math.min(...issues.map((i) => ROW_ISSUE_ORDER.indexOf(i)));
}

function compareRowNames(a: DraftRow, b: DraftRow): number {
  return a.row.trim().localeCompare(b.row.trim(), undefined, { sensitivity: "base" });
}

const INPUT = "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2.5 text-sm text-zinc-100 placeholder:text-zinc-500";

function domKey(scope: EnvScope, name: string) {
  let hash = 2166136261;
  const full = `${scope}:${name}`;
  for (let i = 0; i < full.length; i += 1) {
    hash ^= full.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return `${scope}-${(hash >>> 0).toString(36)}`;
}

function shouldUseListMode(name: string, value: string, isList?: boolean): boolean {
  if (isList) {
    return true;
  }
  if (value.includes(";")) {
    return true;
  }
  return LIST_NAMES.has(name.trim().toUpperCase());
}

function splitListRows(value: string): string[] {
  if (value === "") {
    return [""];
  }
  return value.split(";");
}

function containsEnvToken(value: string): boolean {
  return /%[^%\\\r\n/ ]+%/.test(value);
}

function normalizePathKey(value: string): string {
  let trimmed = value.trim().replace(/^"+|"+$/g, "").toLowerCase();
  while (trimmed.length > 3 && (trimmed.endsWith("\\") || trimmed.endsWith("/"))) {
    trimmed = trimmed.slice(0, -1);
  }
  return trimmed;
}

function draftFromEntry(entry: EnvVarEntry): EditorDraft {
  return {
    isNew: false,
    scope: entry.scope,
    originalName: entry.name,
    name: entry.name,
    kind: entry.kind,
    listMode: entry.isList,
    rawValue: entry.rawValue,
    listRows: entry.isList ? splitListRows(entry.rawValue) : [entry.rawValue],
  };
}

function blankDraft(scope: EnvScope): EditorDraft {
  return {
    isNew: true,
    scope,
    originalName: null,
    name: "",
    kind: "string",
    listMode: false,
    rawValue: "",
    listRows: [""],
  };
}

export function EnvEditor() {
  const [snapshot, setSnapshot] = useState<EnvSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [viewMode, setViewMode] = useState<ViewMode>("split");
  const [filterText, setFilterText] = useState("");
  const [filterKind, setFilterKind] = useState<FilterKind>("all");
  const [collapsedScopes, setCollapsedScopes] = useState<Set<EnvScope>>(() => new Set());
  const [draft, setDraft] = useState<EditorDraft | null>(null);
  const [focusRow, setFocusRow] = useState<FocusRow | null>(null);
  const [undoStack, setUndoStack] = useState<UndoAction[]>([]);
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [pendingImport, setPendingImport] = useState<PendingImport | null>(null);
  const [showPresets, setShowPresets] = useState(false);
  const [rowSort, setRowSort] = useState<RowSort | null>(null);
  const {
    width: listWidth,
    dragging: listDragging,
    handleProps: listResizeHandle,
  } = useResizableWidth({ storageKey: "ce-desktop-tools.env-list-width", defaultWidth: 416, min: 280, max: 760 });

  // Effective PATH & where lookup
  const [whereQuery, setWhereQuery] = useState("");
  const [whereMatches, setWhereMatches] = useState<WhereMatch[]>([]);
  const [whereSearched, setWhereSearched] = useState(false);
  const [searchingWhere, setSearchingWhere] = useState(false);

  const { armed, confirm } = useConfirm();
  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const next = await envEditorSnapshot();
      setSnapshot(next);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setLoading(false);
    }
  }, [report]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const entryMap = useMemo(() => {
    const map = new Map<string, EnvVarEntry>();
    if (!snapshot) {
      return map;
    }
    for (const e of snapshot.system) {
      map.set(`system:${e.name.toLowerCase()}`, e);
    }
    for (const e of snapshot.user) {
      map.set(`user:${e.name.toLowerCase()}`, e);
    }
    return map;
  }, [snapshot]);

  const expansionLookup = useMemo(
    () => new Map(Object.entries(snapshot?.expansionVars ?? {})),
    [snapshot?.expansionVars],
  );

  const expandPreview = useCallback(
    (input: string) => {
      return input.replace(/%([^%\\\r\n/]+)%/g, (whole, token: string) => {
        const hit = expansionLookup.get(token.toLowerCase());
        return hit !== undefined ? hit : whole;
      });
    },
    [expansionLookup],
  );

  const needle = filterText.trim().toLowerCase();

  const searchHits = useMemo(() => {
    const hitsByVar = new Map<string, SearchHit[]>();
    if (!needle || !snapshot) {
      return hitsByVar;
    }
    for (const entry of [...snapshot.system, ...snapshot.user]) {
      const hits: SearchHit[] = [];
      if (entry.name.toLowerCase().includes(needle)) {
        hits.push({ kind: "name", index: null, raw: entry.name, expanded: entry.name, rawMatch: true });
      }
      if (entry.isList) {
        entry.items.forEach((item, index) => {
          const rawMatch = item.raw.toLowerCase().includes(needle);
          if (rawMatch || item.expanded.toLowerCase().includes(needle)) {
            hits.push({ kind: "item", index, raw: item.raw, expanded: item.expanded, rawMatch });
          }
        });
      } else {
        const rawMatch = entry.rawValue.toLowerCase().includes(needle);
        if (rawMatch || entry.expandedValue.toLowerCase().includes(needle)) {
          hits.push({ kind: "value", index: null, raw: entry.rawValue, expanded: entry.expandedValue, rawMatch });
        }
      }
      if (hits.length > 0) {
        hitsByVar.set(varKey(entry.scope, entry.name), hits);
      }
    }
    return hitsByVar;
  }, [needle, snapshot]);

  const matchesFilters = useCallback(
    (entry: EnvVarEntry) => {
      if (filterKind === "issues" && entry.issues.length === 0) {
        return false;
      }
      if (filterKind === "list" && !entry.isList) {
        return false;
      }
      if (filterKind === "expandable" && entry.kind !== "expandString" && !entry.shouldBeExpand) {
        return false;
      }
      return !needle || searchHits.has(varKey(entry.scope, entry.name));
    },
    [filterKind, needle, searchHits],
  );

  const systemFiltered = useMemo(
    () => (snapshot?.system ?? []).filter(matchesFilters),
    [snapshot?.system, matchesFilters],
  );
  const userFiltered = useMemo(
    () => (snapshot?.user ?? []).filter(matchesFilters),
    [snapshot?.user, matchesFilters],
  );

  const searchSummary = useMemo(() => {
    if (!needle) {
      return null;
    }
    const visible = [...(viewMode !== "user" ? systemFiltered : []), ...(viewMode !== "system" ? userFiltered : [])];
    const matches = visible.reduce((sum, entry) => sum + (searchHits.get(varKey(entry.scope, entry.name))?.length ?? 0), 0);
    return { matches, variables: visible.length };
  }, [needle, searchHits, systemFiltered, userFiltered, viewMode]);

  const selectedEntry = useMemo(() => {
    if (!draft || draft.isNew) {
      return null;
    }
    const targetName = (draft.originalName ?? draft.name).toLowerCase();
    return entryMap.get(`${draft.scope}:${targetName}`) ?? null;
  }, [draft, entryMap]);

  const creatingVar = draft?.isNew === true;

  const draftValue = useMemo(() => {
    if (!draft) {
      return "";
    }
    return draft.listMode ? draft.listRows.join(";") : draft.rawValue;
  }, [draft]);

  const draftDirty = useMemo(() => {
    if (!draft) {
      return false;
    }
    if (draft.isNew) {
      return draft.name.trim() !== "";
    }
    if (!selectedEntry) {
      return true;
    }
    return (
      draft.name.trim() !== selectedEntry.name ||
      draft.kind !== selectedEntry.kind ||
      draftValue !== selectedEntry.rawValue
    );
  }, [draft, draftValue, selectedEntry]);

  const draftShouldSuggestExpand = useMemo(
    () => draft !== null && draft.kind === "string" && containsEnvToken(draftValue),
    [draft, draftValue],
  );

  const draftRows = useMemo<DraftRow[]>(() => {
    if (!draft?.listMode) {
      return [];
    }
    const expandedRows = draft.listRows.map((row) => expandPreview(row));
    const keyCounts = new Map<string, number>();
    for (const expanded of expandedRows) {
      const key = normalizePathKey(expanded);
      if (key) {
        keyCounts.set(key, (keyCounts.get(key) ?? 0) + 1);
      }
    }
    return draft.listRows.map((row, index) => {
      const trimmed = row.trim();
      const expanded = expandedRows[index];
      const issues: RowIssue[] = [];
      const diag = trimmed ? selectedEntry?.items.find((item) => item.raw === trimmed) : undefined;
      if (!trimmed) {
        issues.push("empty");
      } else {
        if (diag?.exists === false) {
          issues.push("missing");
        }
        if ((keyCounts.get(normalizePathKey(expanded)) ?? 0) > 1) {
          issues.push("duplicate");
        }
        if (containsEnvToken(expanded)) {
          issues.push("unresolvedVar");
        }
      }
      return {
        row,
        index,
        expanded,
        hasTokens: trimmed !== "" && expanded !== row,
        issues,
        exists: diag?.exists ?? null,
      };
    });
  }, [draft, expandPreview, selectedEntry]);

  const sortedDraftRows = useMemo(() => {
    if (!rowSort) {
      return draftRows;
    }
    const sign = rowSort.dir === "asc" ? 1 : -1;
    return [...draftRows].sort((a, b) => {
      if (rowSort.key === "issue") {
        const diff = issueRank(a.issues) - issueRank(b.issues);
        return diff !== 0 ? diff * sign : compareRowNames(a, b) || a.index - b.index;
      }
      if (rowSort.key === "name") {
        return compareRowNames(a, b) * sign || a.index - b.index;
      }
      return (a.index - b.index) * sign;
    });
  }, [draftRows, rowSort]);

  const reorderLocked = rowSort !== null && !(rowSort.key === "index" && rowSort.dir === "asc");

  const toggleRowSort = useCallback((key: RowSortKey) => {
    setRowSort((cur) => {
      if (!cur || cur.key !== key) {
        return { key, dir: "asc" };
      }
      return cur.dir === "asc" ? { key, dir: "desc" } : null;
    });
  }, []);

  const isDraftOf = useCallback(
    (entry: EnvVarEntry) =>
      draft !== null &&
      !draft.isNew &&
      draft.scope === entry.scope &&
      (draft.originalName ?? draft.name).toLowerCase() === entry.name.toLowerCase(),
    [draft],
  );

  const selectEntry = useCallback(
    (entry: EnvVarEntry) => {
      setFocusRow(null);
      if (!isDraftOf(entry)) {
        setDraft(draftFromEntry(entry));
      }
    },
    [isDraftOf],
  );

  const openHit = useCallback(
    (entry: EnvVarEntry, hit: SearchHit) => {
      if (!isDraftOf(entry)) {
        setDraft(draftFromEntry(entry));
      }
      setFocusRow(hit.index !== null ? { index: hit.index, nonce: Date.now() } : null);
    },
    [isDraftOf],
  );

  useEffect(() => {
    if (focusRow) {
      document
        .getElementById(`env-drawer-row-${focusRow.index}`)
        ?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  }, [focusRow]);

  const rowMatchesSearch = useCallback(
    (row: DraftRow) =>
      needle !== "" && (row.row.toLowerCase().includes(needle) || row.expanded.toLowerCase().includes(needle)),
    [needle],
  );

  const drawerMatchIndices = useMemo(
    () => sortedDraftRows.filter(rowMatchesSearch).map((row) => row.index),
    [sortedDraftRows, rowMatchesSearch],
  );

  const stepDrawerMatch = useCallback(
    (step: 1 | -1) => {
      if (drawerMatchIndices.length === 0) {
        return;
      }
      const current = focusRow ? drawerMatchIndices.indexOf(focusRow.index) : -1;
      const next =
        current === -1
          ? step === 1
            ? 0
            : drawerMatchIndices.length - 1
          : (current + step + drawerMatchIndices.length) % drawerMatchIndices.length;
      setFocusRow({ index: drawerMatchIndices[next], nonce: Date.now() });
    },
    [drawerMatchIndices, focusRow],
  );

  const startNewVar = useCallback((scope: EnvScope) => {
    setShowPresets(false);
    setFocusRow(null);
    setDraft(blankDraft(scope));
  }, []);

  const activeTab: EnvEditorTab = showPresets ? "addPath" : creatingVar ? "newVar" : "all";

  const selectTab = useCallback(
    (next: EnvEditorTab) => {
      if (next === activeTab) {
        return;
      }
      if (next === "newVar") {
        startNewVar("user");
        return;
      }
      if (creatingVar) {
        setDraft(null);
      }
      setShowPresets(next === "addPath");
    },
    [activeTab, creatingVar, startNewVar],
  );

  const toggleScopeCollapsed = useCallback((scope: EnvScope) => {
    setCollapsedScopes((prev) => {
      const next = new Set(prev);
      if (next.has(scope)) {
        next.delete(scope);
      } else {
        next.add(scope);
      }
      return next;
    });
  }, []);

  const saveDraft = useCallback(async () => {
    if (!draft) {
      return;
    }
    const trimmedName = draft.name.trim();
    if (!trimmedName) {
      report("Variable name cannot be empty.", true);
      return;
    }
    const valueToSave = draft.listMode ? draft.listRows.join(";") : draft.rawValue;
    const prevKey = `${draft.scope}:${(draft.originalName ?? trimmedName).toLowerCase()}`;
    const existingBefore = entryMap.get(prevKey);

    setSaving(true);
    try {
      const next = await envEditorSave({
        scope: draft.scope,
        name: trimmedName,
        originalName: draft.originalName,
        kind: draft.kind,
        value: valueToSave,
      });
      setSnapshot(next);

      const undoAction: UndoAction = existingBefore
        ? {
            label: `Undo edit to ${existingBefore.name}`,
            apply: () =>
              envEditorSave({
                scope: existingBefore.scope,
                name: existingBefore.name,
                originalName: trimmedName,
                kind: existingBefore.kind,
                value: existingBefore.rawValue,
              }),
          }
        : {
            label: `Undo creating ${trimmedName}`,
            apply: () => envEditorDelete(draft.scope, trimmedName),
          };
      setUndoStack((prev) => [undoAction, ...prev].slice(0, 15));

      const refreshedList = draft.scope === "system" ? next.system : next.user;
      const savedEntry = refreshedList.find((e) => e.name.toLowerCase() === trimmedName.toLowerCase());
      if (savedEntry) {
        setDraft(draftFromEntry(savedEntry));
      } else {
        setDraft(null);
      }
      report(
        `Saved ${draft.scope === "system" ? "System" : "User"} variable ${trimmedName} and broadcast WM_SETTINGCHANGE.`,
      );
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setSaving(false);
    }
  }, [draft, entryMap, report]);

  const handleDeleteDraft = useCallback(async () => {
    if (!draft || draft.isNew) {
      return;
    }
    const targetName = draft.originalName ?? draft.name;
    const existingBefore = entryMap.get(`${draft.scope}:${targetName.toLowerCase()}`);

    setSaving(true);
    try {
      const next = await envEditorDelete(draft.scope, targetName);
      setSnapshot(next);
      if (existingBefore) {
        setUndoStack((prev) => [
          {
            label: `Undo deleting ${existingBefore.name}`,
            apply: () =>
              envEditorSave({
                scope: existingBefore.scope,
                name: existingBefore.name,
                originalName: null,
                kind: existingBefore.kind,
                value: existingBefore.rawValue,
              }),
          },
          ...prev,
        ].slice(0, 15));
      }
      setDraft(null);
      report(`Deleted ${draft.scope === "system" ? "System" : "User"} variable ${targetName}.`);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setSaving(false);
    }
  }, [draft, entryMap, report]);

  const handleUndo = useCallback(async () => {
    const [top, ...rest] = undoStack;
    if (!top) {
      return;
    }
    setSaving(true);
    try {
      const next = await top.apply();
      setSnapshot(next);
      setUndoStack(rest);
      setDraft(null);
      report(top.label);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setSaving(false);
    }
  }, [report, undoStack]);

  /** An open, edited Path variable whose rows should win over the saved registry value. */
  const pendingPathDraft = useMemo(() => {
    if (!draft || !draftDirty || draft.name.trim().toLowerCase() !== "path") {
      return null;
    }
    return { scope: draft.scope, rows: draftValue.split(";") };
  }, [draft, draftDirty, draftValue]);

  const findOnPath = useCallback(
    (expanded: string): EnvScope | null => {
      const key = normalizePathKey(expanded);
      if (!key || !snapshot) {
        return null;
      }
      const inScope = (scope: EnvScope) =>
        pendingPathDraft?.scope === scope
          ? pendingPathDraft.rows.some((row) => normalizePathKey(expandPreview(row)) === key)
          : snapshot.effectivePath.some((item) => item.scope === scope && normalizePathKey(item.expanded) === key);
      if (inScope("user")) {
        return "user";
      }
      return inScope("system") ? "system" : null;
    },
    [expandPreview, pendingPathDraft, snapshot],
  );

  const appendToPath = useCallback(
    async (scope: EnvScope, dirs: string[], label: string) => {
      const scopeLabel = scope === "system" ? "System" : "User";
      if (scope === "system" && !snapshot?.isAdmin) {
        report("Editing System PATH requires administrator rights. Restart as administrator first.", true);
        return;
      }
      const pending = pendingPathDraft?.scope === scope ? pendingPathDraft : null;
      const existing = entryMap.get(`${scope}:path`);
      const currentRows = pending ? pending.rows : (existing?.items ?? []).map((item) => item.raw);
      const existingKeys = new Set(
        currentRows.flatMap((row) => [normalizePathKey(row), normalizePathKey(expandPreview(row))]),
      );
      const toAdd: string[] = [];
      for (const dir of dirs) {
        const trimmed = dir.trim();
        const keys = [normalizePathKey(trimmed), normalizePathKey(expandPreview(trimmed))];
        if (!trimmed || keys.some((key) => existingKeys.has(key))) {
          continue;
        }
        keys.forEach((key) => existingKeys.add(key));
        toAdd.push(trimmed);
      }
      if (toAdd.length === 0) {
        report(`${label} is already on ${scopeLabel} PATH${pending ? " (including your unsaved edits)" : ""}.`);
        return;
      }

      if (pending) {
        setDraft((cur) => {
          if (!cur) {
            return cur;
          }
          const kind: EnvValueKind = toAdd.some(containsEnvToken) ? "expandString" : cur.kind;
          if (cur.listMode) {
            const rows = cur.listRows.length === 1 && cur.listRows[0].trim() === "" ? [] : cur.listRows;
            return { ...cur, kind, listRows: [...rows, ...toAdd] };
          }
          const rawBase = cur.rawValue.replace(/;+$/, "");
          return { ...cur, kind, rawValue: rawBase ? `${rawBase};${toAdd.join(";")}` : toAdd.join(";") };
        });
        report(`Added ${label} to your unsaved ${scopeLabel} Path edits. Save them to apply.`);
        return;
      }

      const base = (existing?.rawValue ?? "").replace(/;+$/, "");
      const value = base ? `${base};${toAdd.join(";")}` : toAdd.join(";");
      const kind: EnvValueKind =
        !existing || existing.kind === "expandString" || toAdd.some(containsEnvToken) ? "expandString" : existing.kind;
      const name = existing?.name ?? "Path";

      setSaving(true);
      try {
        const next = await envEditorSave({ scope, name, originalName: existing?.name ?? null, kind, value });
        setSnapshot(next);
        setUndoStack((prev) =>
          [
            existing
              ? {
                  label: `Undo adding ${label} to ${scopeLabel} PATH`,
                  apply: () =>
                    envEditorSave({
                      scope,
                      name: existing.name,
                      originalName: name,
                      kind: existing.kind,
                      value: existing.rawValue,
                    }),
                }
              : {
                  label: `Undo adding ${label} to ${scopeLabel} PATH`,
                  apply: () => envEditorDelete(scope, name),
                },
            ...prev,
          ].slice(0, 15),
        );

        const savedPath = (scope === "system" ? next.system : next.user).find((e) => e.name.toLowerCase() === "path");
        setDraft((cur) =>
          cur && !cur.isNew && cur.scope === scope && cur.originalName?.toLowerCase() === "path" && savedPath
            ? draftFromEntry(savedPath)
            : cur,
        );
        report(`Added ${label} to ${scopeLabel} PATH and broadcast WM_SETTINGCHANGE.`);
      } catch (caught) {
        report(messageOf(caught), true);
      } finally {
        setSaving(false);
      }
    },
    [entryMap, expandPreview, pendingPathDraft, report, snapshot?.isAdmin],
  );

  const browseAndAppend = useCallback(
    async (scope: EnvScope) => {
      const picked = await open({
        multiple: true,
        directory: true,
        title: `Add folder(s) to ${scope === "system" ? "System" : "User"} PATH`,
      });
      if (!picked) {
        return;
      }
      const dirs = Array.isArray(picked) ? picked : [picked];
      await appendToPath(scope, dirs, dirs.length === 1 ? dirs[0] : `${dirs.length} folders`);
    },
    [appendToPath],
  );

  const reportError = useCallback((text: string) => report(text, true), [report]);

  const handleBackup = useCallback(async () => {
    const picked = await save({
      title: "Export Environment Backup",
      defaultPath: "environment-backup.json",
      filters: [
        { name: "JSON Environment Backup", extensions: ["json"] },
        { name: "Windows Registry Script (.reg)", extensions: ["reg"] },
      ],
    });
    if (!picked) {
      return;
    }
    const format = picked.toLowerCase().endsWith(".reg") ? "reg" : "json";
    try {
      await envEditorExport(picked, format);
      report(`Exported environment backup to ${picked}`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }, [report]);

  const handleChooseImport = useCallback(async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      title: "Import Environment Backup (.json)",
      filters: [{ name: "JSON Environment Backup", extensions: ["json"] }],
    });
    if (typeof picked !== "string") {
      return;
    }
    try {
      const preview = await envEditorPreviewImport(picked);
      setPendingImport({
        path: picked,
        preview,
        includeSystem: Boolean(snapshot?.isAdmin) && preview.systemAdd.length + preview.systemChange.length > 0,
        includeUser: preview.userAdd.length + preview.userChange.length > 0,
      });
      setMessage(null);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }, [report, snapshot?.isAdmin]);

  const applyPendingImport = useCallback(async () => {
    if (!pendingImport) {
      return;
    }
    setSaving(true);
    try {
      const next = await envEditorApplyImport(
        pendingImport.path,
        pendingImport.includeSystem,
        pendingImport.includeUser,
      );
      setSnapshot(next);
      setPendingImport(null);
      report("Applied imported environment variables and broadcast WM_SETTINGCHANGE.");
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setSaving(false);
    }
  }, [pendingImport, report]);

  const runWhereSearch = useCallback(async () => {
    const q = whereQuery.trim();
    if (!q) {
      setWhereMatches([]);
      setWhereSearched(false);
      return;
    }
    setSearchingWhere(true);
    try {
      setWhereMatches(await envEditorWhere(q));
      setWhereSearched(true);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setSearchingWhere(false);
    }
  }, [report, whereQuery]);

  // List row helpers for the editor
  const updateListRow = (index: number, value: string) => {
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const rows = [...cur.listRows];
      rows[index] = value;
      return { ...cur, listRows: rows };
    });
  };

  const moveListRow = (from: number, to: number) => {
    setDraft((cur) => {
      if (!cur || to < 0 || to >= cur.listRows.length || from === to) {
        return cur;
      }
      const rows = [...cur.listRows];
      const [moved] = rows.splice(from, 1);
      rows.splice(to, 0, moved);
      return { ...cur, listRows: rows };
    });
  };

  const removeListRow = (index: number) => {
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const rows = cur.listRows.filter((_, i) => i !== index);
      return { ...cur, listRows: rows.length > 0 ? rows : [""] };
    });
  };

  const addBrowseRow = async (directory: boolean) => {
    const picked = await open({
      multiple: !directory ? false : true,
      directory,
      title: directory ? "Add folder(s) to list" : "Add file path",
    });
    if (!picked) {
      return;
    }
    const items = Array.isArray(picked) ? picked : [picked];
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      if (cur.listMode) {
        const base = cur.listRows.filter((r) => r.trim() !== "");
        return { ...cur, listRows: [...base, ...items] };
      }
      return { ...cur, rawValue: items[0] ?? cur.rawValue };
    });
  };

  const removeDuplicatesInDraft = () => {
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const seen = new Set<string>();
      const next: string[] = [];
      for (const row of cur.listRows) {
        const trimmed = row.trim();
        if (!trimmed) {
          continue;
        }
        const key = normalizePathKey(expandPreview(trimmed));
        if (!key || !seen.has(key)) {
          seen.add(key);
          next.push(row);
        }
      }
      return { ...cur, listRows: next.length > 0 ? next : [""] };
    });
  };

  const removeEmptyInDraft = () => {
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const next = cur.listRows.filter((r) => r.trim() !== "");
      return { ...cur, listRows: next.length > 0 ? next : [""] };
    });
  };

  const removeMissingInDraft = () => {
    if (!selectedEntry) {
      return;
    }
    const missingKeys = new Set(
      selectedEntry.items
        .filter((item) => item.exists === false)
        .map((item) => normalizePathKey(item.raw)),
    );
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const next = cur.listRows.filter((row) => !missingKeys.has(normalizePathKey(row)));
      return { ...cur, listRows: next.length > 0 ? next : [""] };
    });
  };

  const sortDraftRows = () => {
    setDraft((cur) => {
      if (!cur) {
        return cur;
      }
      const next = [...cur.listRows]
        .filter((r) => r.trim() !== "")
        .sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
      return { ...cur, listRows: next.length > 0 ? next : [""] };
    });
  };

  const jumpToPathEdit = (scope: EnvScope) => {
    const pathEntry = entryMap.get(`${scope}:path`);
    if (pathEntry) {
      setViewMode(scope);
      setDraft(draftFromEntry(pathEntry));
    } else {
      setViewMode(scope);
      setDraft({
        isNew: true,
        scope,
        originalName: null,
        name: "Path",
        kind: "expandString",
        listMode: true,
        rawValue: "",
        listRows: [""],
      });
    }
  };

  const renderScopePane = (scope: EnvScope, entries: EnvVarEntry[], regKey: string) => {
    const isSystem = scope === "system";
    const readOnlyHint = isSystem && snapshot && !snapshot.isAdmin;
    const collapsed = collapsedScopes.has(scope);

    return (
      <div
        id={`env-pane-${scope}`}
        className={cn(
          "flex min-w-0 flex-col overflow-hidden rounded-lg border border-zinc-800 bg-zinc-900/40",
          collapsed ? "shrink-0" : "min-h-0 flex-1",
        )}
      >
        <div
          id={`env-pane-${scope}-header`}
          className={cn(
            "flex items-center justify-between gap-2 bg-zinc-900 px-2 py-1.5",
            !collapsed && "border-b border-zinc-800",
          )}
        >
          <button
            id={`env-pane-${scope}-toggle`}
            type="button"
            aria-expanded={!collapsed}
            aria-controls={`env-pane-${scope}-list`}
            onClick={() => toggleScopeCollapsed(scope)}
            className="flex min-w-0 flex-1 items-center gap-1.5 rounded px-1 py-0.5 text-left hover:bg-zinc-800/60"
          >
            {collapsed ? (
              <ChevronRight id={`env-pane-${scope}-toggle-icon`} className="size-3.5 shrink-0 text-zinc-400" aria-hidden="true" />
            ) : (
              <ChevronDown id={`env-pane-${scope}-toggle-icon`} className="size-3.5 shrink-0 text-zinc-400" aria-hidden="true" />
            )}
            <h2 id={`env-pane-${scope}-title`} className="truncate text-xs font-semibold tracking-wide text-zinc-200 uppercase">
              {isSystem ? "System Variables (HKLM)" : "User Variables (HKCU)"}
            </h2>
            <span id={`env-pane-${scope}-count`} className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] tabular-nums text-zinc-400">
              {entries.length}
            </span>
            {readOnlyHint ? (
              <span id={`env-pane-${scope}-ro`} className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-300">
                Admin to edit
              </span>
            ) : null}
          </button>
          <div id={`env-pane-${scope}-actions`} className="flex shrink-0 items-center gap-1">
            <Button
              id={`env-pane-${scope}-regedit`}
              variant="ghost"
              size="sm"
              title={`Open ${regKey} in Registry Editor`}
              onClick={() => void shellOpenRegedit(regKey).catch((c) => report(messageOf(c), true))}
            >
              <ExternalLink id={`env-pane-${scope}-regedit-icon`} className="size-3.5" aria-hidden="true" />
            </Button>
            <Button
              id={`env-pane-${scope}-add`}
              variant="outline"
              size="sm"
              onClick={() => startNewVar(scope)}
            >
              <Plus id={`env-pane-${scope}-add-icon`} className="size-3.5" aria-hidden="true" />
              Add
            </Button>
          </div>
        </div>

        <div
          id={`env-pane-${scope}-list`}
          className={cn("min-h-0 flex-1 divide-y divide-zinc-800/70 overflow-y-auto", collapsed && "hidden")}
        >
          {entries.length === 0 ? (
            <p id={`env-pane-${scope}-empty`} className="py-10 text-center text-xs text-zinc-500">
              {snapshot ? "No variables match the current filter." : "Loading environment variables..."}
            </p>
          ) : (
            entries.map((entry) => {
              const key = varKey(entry.scope, entry.name);
              const rowId = `env-var-${domKey(entry.scope, entry.name)}`;
              const isSelected = isDraftOf(entry);
              const hits = searchHits.get(key) ?? [];
              const valueHits = hits.filter((hit) => hit.kind !== "name");

              return (
                <div
                  id={rowId}
                  key={key}
                  className={cn(
                    "flex flex-col transition-colors",
                    isSelected ? "bg-sky-500/10" : "hover:bg-zinc-900/70",
                  )}
                >
                  <div
                    id={`${rowId}-main`}
                    onClick={() => selectEntry(entry)}
                    className="flex cursor-pointer items-start gap-2 px-3 py-2"
                  >
                    <span
                      id={`${rowId}-dot`}
                      className={cn(
                        "mt-1.5 size-2 shrink-0 rounded-full",
                        entry.singleExists === false || entry.issues.includes("missing")
                          ? "bg-red-400"
                          : entry.issues.length > 0
                            ? "bg-amber-400"
                            : entry.singleExists === true || entry.isList
                              ? "bg-emerald-400"
                              : "bg-zinc-600",
                      )}
                    />

                    <div id={`${rowId}-content`} className="min-w-0 flex-1">
                      <div id={`${rowId}-top`} className="flex flex-wrap items-center gap-1.5">
                        <span id={`${rowId}-name`} className="font-mono text-xs font-semibold text-zinc-100">
                          <HighlightedText id={`${rowId}-name-text`} text={entry.name} needle={needle} />
                        </span>
                        {entry.kind === "expandString" ? (
                          <span
                            id={`${rowId}-kind`}
                            className="rounded bg-zinc-800 px-1 py-0.5 font-mono text-[10px] text-zinc-400"
                            title="Stored as REG_EXPAND_SZ"
                          >
                            EXPAND_SZ
                          </span>
                        ) : null}
                        {entry.overridesSystem ? (
                          <span
                            id={`${rowId}-overrides`}
                            className="rounded bg-violet-500/15 px-1.5 py-0.5 text-[10px] text-violet-300"
                            title="Same variable name exists in System scope; User value takes precedence."
                          >
                            Overrides System
                          </span>
                        ) : null}
                        {entry.shadowedByUser ? (
                          <span
                            id={`${rowId}-shadowed`}
                            className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-400"
                            title="Overridden by a User variable of the same name."
                          >
                            Shadowed by User
                          </span>
                        ) : null}
                        {entry.issues.map((issue) => (
                          <span
                            id={`${rowId}-issue-${issue}`}
                            key={issue}
                            title={ISSUE_META[issue].title}
                            className={cn("rounded px-1.5 py-0.5 text-[10px]", ISSUE_META[issue].className)}
                          >
                            {ISSUE_META[issue].label}
                          </span>
                        ))}
                      </div>
                      {valueHits.length === 0 ? (
                        <p
                          id={`${rowId}-val`}
                          className="mt-0.5 truncate font-mono text-xs text-zinc-400"
                          title={entry.expandedValue}
                        >
                          {entry.isList
                            ? `${entry.items.length} ${entry.items.length === 1 ? "entry" : "entries"} · ${entry.rawValue}`
                            : entry.rawValue || "(empty)"}
                        </p>
                      ) : null}
                    </div>
                  </div>

                  {valueHits.length > 0 ? (
                    <ul id={`${rowId}-hits`} className="mb-2 ml-7 mr-2 flex flex-col gap-0.5 border-l border-zinc-800 pl-2">
                      {valueHits.slice(0, MAX_INLINE_HITS).map((hit, hitIdx) => {
                        const hitId = `${rowId}-hit-${hitIdx}`;
                        const shown = hit.rawMatch ? hit.raw : hit.expanded;
                        return (
                          <li id={hitId} key={`${hit.kind}-${hit.index ?? "v"}`}>
                            <button
                              id={`${hitId}-btn`}
                              type="button"
                              onClick={() => openHit(entry, hit)}
                              title={hit.expanded !== hit.raw ? `Expanded: ${hit.expanded}` : hit.raw}
                              className="flex w-full items-center gap-2 rounded px-1.5 py-0.5 text-left text-xs hover:bg-zinc-800/70"
                            >
                              <span
                                id={`${hitId}-where`}
                                className="w-9 shrink-0 text-right text-[10px] tabular-nums text-zinc-500"
                              >
                                {hit.kind === "item" && hit.index !== null ? `#${hit.index + 1}` : "Value"}
                              </span>
                              <span id={`${hitId}-text`} className="min-w-0 flex-1 truncate font-mono text-zinc-300">
                                {hit.rawMatch ? null : (
                                  <span id={`${hitId}-arrow`} className="text-zinc-500">
                                    →{" "}
                                  </span>
                                )}
                                <HighlightedText id={`${hitId}-hl`} text={shown || "(empty)"} needle={needle} />
                              </span>
                            </button>
                          </li>
                        );
                      })}
                      {valueHits.length > MAX_INLINE_HITS ? (
                        <li id={`${rowId}-hits-more`}>
                          <button
                            id={`${rowId}-hits-more-btn`}
                            type="button"
                            onClick={() => openHit(entry, valueHits[MAX_INLINE_HITS])}
                            className="px-1.5 py-0.5 text-[11px] text-sky-400 hover:text-sky-300"
                          >
                            +{valueHits.length - MAX_INLINE_HITS} more matches
                          </button>
                        </li>
                      ) : null}
                    </ul>
                  ) : null}
                </div>
              );
            })
          )}
        </div>
      </div>
    );
  };

  return (
    <section id="env-editor-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="env-editor-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="env-editor-header-row" className="flex justify-between gap-3">
          <div id="env-editor-heading" className="min-w-0">
            <div id="env-editor-title-row" className="flex items-center gap-2">
              <h1 id="env-editor-title" className="text-base font-semibold text-zinc-100">
                Environment Editor
              </h1>
              {snapshot && snapshot.issueCount > 0 ? (
                <button
                  id="env-editor-issue-pill"
                  type="button"
                  onClick={() => setFilterKind((cur) => (cur === "issues" ? "all" : "issues"))}
                  className="rounded-full bg-amber-500/15 px-2 py-0.5 text-xs font-medium text-amber-300 hover:bg-amber-500/25"
                >
                  {snapshot.issueCount} {snapshot.issueCount === 1 ? "issue" : "issues"}
                </button>
              ) : null}
            </div>
            <p id="env-editor-summary" className="mt-1 text-sm text-zinc-400">
              Inspect and edit System & User environment variables, reorder PATH entries, fix broken paths, and resolve
              commands via `where`.
            </p>
          </div>

          <Button
            id="env-editor-refresh"
            variant="outline"
            size="sm"
            className="shrink-0"
            disabled={loading}
            onClick={() => void refresh()}
          >
            <RefreshCw
              id="env-editor-refresh-icon"
              className={cn("size-3.5", loading && "animate-spin")}
              aria-hidden="true"
            />
            Refresh
          </Button>
        </div>

        <div id="env-editor-toolbar" className="flex flex-wrap items-center justify-between gap-2">
          <nav id="env-editor-tabs" role="tablist" aria-label="Environment Editor views" className="flex gap-1">
            {TABS.map((entry) => {
              const Icon = entry.icon;
              return (
                <button
                  id={`env-editor-tab-${entry.id}`}
                  key={entry.id}
                  type="button"
                  role="tab"
                  aria-selected={activeTab === entry.id}
                  onClick={() => selectTab(entry.id)}
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm",
                    activeTab === entry.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:bg-zinc-800",
                  )}
                >
                  <Icon id={`env-editor-tab-${entry.id}-icon`} className="size-3.5" aria-hidden="true" />
                  <span id={`env-editor-tab-${entry.id}-label`}>{entry.label}</span>
                </button>
              );
            })}
          </nav>

          <div id="env-editor-header-actions" className="flex shrink-0 flex-wrap items-center gap-1.5">
            <Button
              id="env-editor-undo"
              variant="outline"
              size="sm"
              disabled={undoStack.length === 0 || saving}
              title={undoStack[0]?.label ?? "Nothing to undo"}
              onClick={() => void handleUndo()}
            >
              <Undo2 id="env-editor-undo-icon" className="size-3.5" aria-hidden="true" />
              Undo{undoStack.length > 0 ? ` (${undoStack.length})` : ""}
            </Button>
            <Button id="env-editor-backup" variant="outline" size="sm" onClick={() => void handleBackup()}>
              <Download id="env-editor-backup-icon" className="size-3.5" aria-hidden="true" />
              Backup
            </Button>
            <Button id="env-editor-import" variant="outline" size="sm" onClick={() => void handleChooseImport()}>
              <Upload id="env-editor-import-icon" className="size-3.5" aria-hidden="true" />
              Import
            </Button>
          </div>
        </div>
      </header>

      {message ? (
        <p
          id="env-editor-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}

      {snapshot && !snapshot.isAdmin ? (
        <div
          id="env-editor-admin"
          className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <ShieldAlert id="env-editor-admin-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="env-editor-admin-text" className="flex-1">
            User variables can be edited anytime. Editing System (HKLM) variables requires administrator rights.
          </span>
          <Button
            id="env-editor-admin-restart"
            variant="outline"
            size="sm"
            onClick={() => void storageRelaunchAdmin().catch((c) => report(messageOf(c), true))}
          >
            Restart as administrator
          </Button>
        </div>
      ) : null}

      {showPresets && draft && draftDirty ? (
        <div
          id="env-editor-unsaved-banner"
          className="flex flex-wrap items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <AlertTriangle id="env-editor-unsaved-banner-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="env-editor-unsaved-banner-text" className="flex-1">
            {draft.scope === "system" ? "System" : "User"} variable {draft.name.trim() || "(unnamed)"} has unsaved
            changes. Nothing is written to the registry until you save.
            {pendingPathDraft ? " The statuses and Add buttons below use your unsaved Path edits." : ""}
          </span>
          <Button id="env-editor-unsaved-review" variant="ghost" size="sm" onClick={() => setShowPresets(false)}>
            Review
          </Button>
          <Button
            id="env-editor-unsaved-discard"
            variant="outline"
            size="sm"
            disabled={saving}
            onClick={() => setDraft(selectedEntry ? draftFromEntry(selectedEntry) : null)}
          >
            Discard
          </Button>
          <Button id="env-editor-unsaved-save" variant="primary" size="sm" disabled={saving} onClick={() => void saveDraft()}>
            {saving ? "Saving..." : "Save"}
          </Button>
        </div>
      ) : null}

      {showPresets ? (
        <PathPresetPanel
          snapshot={snapshot}
          saving={saving}
          findOnPath={findOnPath}
          onAdd={(scope, dir, label) => void appendToPath(scope, [dir], label)}
          onBrowse={(scope) => void browseAndAppend(scope)}
          onClose={() => setShowPresets(false)}
          onError={reportError}
        />
      ) : null}

      {pendingImport ? (
        <div
          id="env-editor-import-banner"
          className="flex flex-wrap items-center gap-3 border-b border-sky-900/60 bg-sky-950/30 px-4 py-2.5 text-xs text-sky-100"
        >
          <span id="env-editor-import-summary" className="flex-1">
            Import preview: User ({pendingImport.preview.userAdd.length} new, {pendingImport.preview.userChange.length}{" "}
            changed) · System ({pendingImport.preview.systemAdd.length} new, {pendingImport.preview.systemChange.length}{" "}
            changed).
          </span>
          <label id="env-editor-import-user-label" className="flex items-center gap-1.5">
            <input
              id="env-editor-import-user"
              type="checkbox"
              checked={pendingImport.includeUser}
              onChange={(e) => setPendingImport({ ...pendingImport, includeUser: e.target.checked })}
            />
            Apply User
          </label>
          <label id="env-editor-import-sys-label" className="flex items-center gap-1.5">
            <input
              id="env-editor-import-sys"
              type="checkbox"
              disabled={!snapshot?.isAdmin}
              checked={pendingImport.includeSystem}
              onChange={(e) => setPendingImport({ ...pendingImport, includeSystem: e.target.checked })}
            />
            Apply System
          </label>
          <Button
            id="env-editor-import-apply"
            variant="primary"
            size="sm"
            disabled={saving || (!pendingImport.includeUser && !pendingImport.includeSystem)}
            onClick={() => void applyPendingImport()}
          >
            Apply Import
          </Button>
          <Button id="env-editor-import-cancel" variant="ghost" size="sm" onClick={() => setPendingImport(null)}>
            Cancel
          </Button>
        </div>
      ) : null}

      <div
        id="env-editor-body"
        className={cn("flex min-h-0 flex-1 flex-col gap-3 overflow-hidden px-4 py-3", showPresets && "hidden")}
      >
        <div id="env-editor-controls" className="flex flex-wrap items-center gap-2">
          <div id="env-editor-search-wrap" className="relative w-96 max-w-full">
            <Search
              id="env-editor-search-icon"
              className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              id="env-editor-search"
              value={filterText}
              placeholder="Search names, values and PATH entries"
              onChange={(event) => setFilterText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  setFilterText("");
                }
              }}
              className={cn(INPUT, "w-full pr-8 pl-8")}
            />
            {filterText ? (
              <button
                id="env-editor-search-clear"
                type="button"
                aria-label="Clear search"
                onClick={() => setFilterText("")}
                className="absolute top-1/2 right-1.5 flex size-5 -translate-y-1/2 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200"
              >
                <X id="env-editor-search-clear-icon" className="size-3.5" aria-hidden="true" />
              </button>
            ) : null}
          </div>

          {searchSummary && viewMode !== "effective" ? (
            <span id="env-editor-search-summary" className="text-xs text-zinc-400">
              {searchSummary.matches} {searchSummary.matches === 1 ? "match" : "matches"} in {searchSummary.variables}{" "}
              {searchSummary.variables === 1 ? "variable" : "variables"}
            </span>
          ) : null}

          <div id="env-editor-views" className="flex items-center rounded-md border border-zinc-800 bg-zinc-900/60 p-0.5 text-xs">
            {(
              [
                { id: "split", label: "Both" },
                { id: "user", label: "User" },
                { id: "system", label: "System" },
                { id: "effective", label: "Effective PATH" },
              ] as const
            ).map((v) => (
              <button
                id={`env-editor-view-${v.id}`}
                key={v.id}
                type="button"
                onClick={() => setViewMode(v.id)}
                className={cn(
                  "rounded px-2.5 py-1 transition-colors",
                  viewMode === v.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
                )}
              >
                {v.label}
              </button>
            ))}
          </div>

          {viewMode !== "effective" ? (
            <div id="env-editor-filters" className="ml-auto flex flex-wrap items-center gap-1">
              {(
                [
                  { id: "all", label: "All" },
                  { id: "issues", label: `Issues (${snapshot?.issueCount ?? 0})` },
                  { id: "list", label: "Lists / PATH" },
                  { id: "expandable", label: "Expandable" },
                ] as const
              ).map((f) => (
                <button
                  id={`env-editor-filter-${f.id}`}
                  key={f.id}
                  type="button"
                  onClick={() => setFilterKind(f.id)}
                  className={cn(
                    "rounded-md border px-2 py-1 text-xs transition-colors",
                    filterKind === f.id
                      ? "border-sky-600 bg-sky-500/15 font-medium text-sky-200"
                      : "border-zinc-800 bg-zinc-900/60 text-zinc-400 hover:border-zinc-700 hover:text-zinc-200",
                  )}
                >
                  {f.label}
                </button>
              ))}
            </div>
          ) : null}
        </div>

        {viewMode === "effective" ? (
          <div
            id="env-effective-view"
            className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden"
          >
            <div
              id="env-where-card"
              className="flex flex-col gap-2.5 rounded-lg border border-zinc-800 bg-zinc-900/50 p-3"
            >
              <div id="env-where-bar" className="flex flex-wrap items-center gap-2">
                <span id="env-where-label" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                  Find in PATH (`where`)
                </span>
                <input
                  id="env-where-input"
                  value={whereQuery}
                  placeholder="Type a command like node, python, git, or code.cmd"
                  onChange={(e) => setWhereQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      void runWhereSearch();
                    }
                  }}
                  className={cn(INPUT, "min-w-64 flex-1")}
                />
                <Button
                  id="env-where-btn"
                  variant="primary"
                  size="sm"
                  disabled={searchingWhere}
                  onClick={() => void runWhereSearch()}
                >
                  <Search id="env-where-btn-icon" className="size-3.5" aria-hidden="true" />
                  Locate
                </Button>
              </div>
              {whereSearched ? (
                whereMatches.length === 0 ? (
                  <p id="env-where-empty" className="text-xs text-zinc-400">
                    No matching executable found on PATH for "{whereQuery.trim()}".
                  </p>
                ) : (
                  <ul id="env-where-results" className="flex flex-col gap-1">
                    {whereMatches.map((m, idx) => (
                      <li
                        id={`env-where-match-${idx}`}
                        key={m.path}
                        className="flex items-center justify-between gap-2 rounded bg-zinc-950 px-2.5 py-1.5 text-xs"
                      >
                        <div id={`env-where-match-${idx}-info`} className="flex min-w-0 items-center gap-2">
                          <span
                            id={`env-where-match-${idx}-rank`}
                            className={cn(
                              "rounded px-1.5 py-0.5 text-[10px] font-semibold",
                              idx === 0 ? "bg-emerald-500/20 text-emerald-300" : "bg-zinc-800 text-zinc-400",
                            )}
                          >
                            {idx === 0 ? "Active (#1)" : `#${idx + 1}`}
                          </span>
                          <span
                            id={`env-where-match-${idx}-scope`}
                            className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-300"
                          >
                            {m.scope === "system" ? "System" : "User"} · PATH #{m.priority}
                          </span>
                          <span id={`env-where-match-${idx}-path`} className="truncate font-mono text-zinc-100">
                            {m.path}
                          </span>
                        </div>
                        <Button
                          id={`env-where-match-${idx}-reveal`}
                          variant="ghost"
                          size="sm"
                          onClick={() => void revealPath(m.path).catch((c) => report(messageOf(c), true))}
                        >
                          <FolderOpen id={`env-where-match-${idx}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                          Reveal
                        </Button>
                      </li>
                    ))}
                  </ul>
                )
              ) : null}
            </div>

            <div id="env-effective-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
              <table id="env-effective-table" className="w-full table-fixed text-left text-xs">
                <thead id="env-effective-head" className="sticky top-0 bg-zinc-900 text-zinc-500">
                  <tr id="env-effective-head-row">
                    <th id="env-eff-col-idx" className="w-14 py-2 pr-3 pl-3 font-medium">
                      Order
                    </th>
                    <th id="env-eff-col-scope" className="w-24 py-2 pr-3 font-medium">
                      Scope
                    </th>
                    <th id="env-eff-col-status" className="w-28 py-2 pr-3 font-medium">
                      Status
                    </th>
                    <th id="env-eff-col-path" className="py-2 pr-3 font-medium">
                      Directory (Expanded)
                    </th>
                    <th id="env-eff-col-actions" className="w-36 py-2 pr-3 text-right font-medium">
                      Actions
                    </th>
                  </tr>
                </thead>
                <tbody id="env-effective-body" className="divide-y divide-zinc-800/70">
                  {(snapshot?.effectivePath ?? []).map((item) => (
                    <tr
                      id={`env-eff-row-${item.index}`}
                      key={`${item.index}-${item.scope}-${item.raw}`}
                      className="hover:bg-zinc-900/50"
                    >
                      <td id={`env-eff-row-${item.index}-idx`} className="py-1.5 pr-3 pl-3 tabular-nums text-zinc-500">
                        {item.index}
                      </td>
                      <td id={`env-eff-row-${item.index}-scope`} className="py-1.5 pr-3">
                        <span
                          id={`env-eff-row-${item.index}-scope-badge`}
                          className={cn(
                            "rounded px-1.5 py-0.5 text-[10px]",
                            item.scope === "system" ? "bg-zinc-800 text-zinc-300" : "bg-sky-500/15 text-sky-300",
                          )}
                        >
                          {item.scope === "system" ? "System" : "User"}
                        </span>
                      </td>
                      <td id={`env-eff-row-${item.index}-status`} className="py-1.5 pr-3">
                        {item.isEmpty ? (
                          <span id={`env-eff-row-${item.index}-empty`} className="text-amber-300">
                            Empty
                          </span>
                        ) : !item.exists ? (
                          <span id={`env-eff-row-${item.index}-missing`} className="text-red-400">
                            Missing
                          </span>
                        ) : item.isDuplicate ? (
                          <span id={`env-eff-row-${item.index}-dup`} className="text-amber-300">
                            Duplicate
                          </span>
                        ) : (
                          <span id={`env-eff-row-${item.index}-ok`} className="text-emerald-400">
                            Valid
                          </span>
                        )}
                      </td>
                      <td
                        id={`env-eff-row-${item.index}-path`}
                        className="truncate py-1.5 pr-3 font-mono text-zinc-200"
                        title={item.raw !== item.expanded ? `Raw: ${item.raw}` : item.expanded}
                      >
                        {item.expanded || "(empty)"}
                      </td>
                      <td id={`env-eff-row-${item.index}-actions`} className="py-1.5 pr-3 text-right">
                        <div id={`env-eff-row-${item.index}-btns`} className="flex items-center justify-end gap-1">
                          {item.exists ? (
                            <Button
                              id={`env-eff-row-${item.index}-reveal`}
                              variant="ghost"
                              size="sm"
                              onClick={() => void revealPath(item.expanded).catch((c) => report(messageOf(c), true))}
                            >
                              <FolderOpen id={`env-eff-row-${item.index}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                            </Button>
                          ) : null}
                          <Button
                            id={`env-eff-row-${item.index}-edit`}
                            variant="ghost"
                            size="sm"
                            onClick={() => jumpToPathEdit(item.scope)}
                          >
                            Edit
                          </Button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        ) : (
          <div
            id="env-split"
            style={{ "--env-list-width": `${listWidth}px` } as CSSProperties}
            className={cn("flex min-h-0 flex-1 flex-col gap-3 lg:flex-row lg:gap-0", listDragging && "select-none")}
          >
            <aside
              id="env-panes"
              className="flex min-h-0 flex-col gap-2 lg:w-(--env-list-width) lg:shrink-0 max-lg:max-h-[45%]"
            >
              {viewMode === "split" || viewMode === "system"
                ? renderScopePane("system", systemFiltered, snapshot?.systemRegistryKey ?? "")
                : null}
              {viewMode === "split" || viewMode === "user"
                ? renderScopePane("user", userFiltered, snapshot?.userRegistryKey ?? "")
                : null}
            </aside>

            <div
              id="env-split-resize"
              aria-label="Resize variable list"
              title="Drag to resize. Double-click to reset."
              {...listResizeHandle}
              className="group hidden w-3 shrink-0 cursor-col-resize touch-none justify-center focus-visible:outline focus-visible:outline-sky-500 lg:flex"
            >
              <span
                id="env-split-resize-grip"
                className={cn(
                  "pointer-events-none w-px transition-colors group-hover:bg-sky-500 group-focus-visible:bg-sky-500",
                  listDragging ? "bg-sky-500" : "bg-zinc-800",
                )}
              />
            </div>

            <div id="env-detail" className="flex min-h-0 min-w-0 flex-1 flex-col">
              {draft ? (
                <div
                  id="env-editor-drawer"
                  className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-hidden rounded-lg border border-zinc-700 bg-zinc-900 p-3.5"
                >
                  <div id="env-drawer-top" className="flex flex-wrap items-center justify-between gap-2">
                    <div id="env-drawer-fields" className="flex flex-wrap items-center gap-2">
                      {draft.isNew ? (
                        <div id="env-drawer-scope-group" className="flex rounded-md border border-zinc-700 bg-zinc-950 p-0.5 text-xs">
                          {(["user", "system"] as const).map((sc) => (
                            <button
                              id={`env-drawer-scope-${sc}`}
                              key={sc}
                              type="button"
                              onClick={() => setDraft({ ...draft, scope: sc })}
                              className={cn(
                                "rounded px-2 py-1",
                                draft.scope === sc ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400",
                              )}
                            >
                              {sc === "user" ? "User" : "System"}
                            </button>
                          ))}
                        </div>
                      ) : (
                        <span
                          id="env-drawer-scope-badge"
                          className={cn(
                            "rounded px-2 py-1 text-xs font-medium",
                            draft.scope === "system" ? "bg-zinc-800 text-zinc-200" : "bg-sky-500/15 text-sky-300",
                          )}
                        >
                          {draft.scope === "system" ? "System" : "User"}
                        </span>
                      )}

                      <input
                        id="env-drawer-name"
                        value={draft.name}
                        placeholder="VARIABLE_NAME"
                        onChange={(e) => {
                          const nextName = e.target.value;
                          setDraft((cur) =>
                            cur
                              ? {
                                  ...cur,
                                  name: nextName,
                                  listMode: cur.listMode || shouldUseListMode(nextName, cur.rawValue),
                                }
                              : cur,
                          );
                        }}
                        className={cn(INPUT, "w-56 font-mono font-semibold")}
                      />

                      <select
                        id="env-drawer-kind"
                        value={draft.kind}
                        aria-label="Registry value type"
                        onChange={(e) => setDraft({ ...draft, kind: e.target.value as EnvValueKind })}
                        className="h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 font-mono text-xs text-zinc-100"
                      >
                        <option id="env-drawer-kind-sz" value="string">
                          REG_SZ
                        </option>
                        <option id="env-drawer-kind-expand" value="expandString">
                          REG_EXPAND_SZ
                        </option>
                      </select>

                      <button
                        id="env-drawer-mode-toggle"
                        type="button"
                        onClick={() =>
                          setDraft((cur) =>
                            cur
                              ? cur.listMode
                                ? { ...cur, listMode: false, rawValue: cur.listRows.join(";") }
                                : { ...cur, listMode: true, listRows: splitListRows(cur.rawValue) }
                              : cur,
                          )
                        }
                        className="h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2.5 text-xs text-zinc-300 hover:bg-zinc-800"
                      >
                        {draft.listMode ? "Switch to Raw Text" : "Switch to List View"}
                      </button>
                    </div>

                    <div id="env-drawer-actions" className="flex items-center gap-1.5">
                      <Button
                        id="env-drawer-copy"
                        variant="ghost"
                        size="sm"
                        onClick={() =>
                          void navigator.clipboard
                            .writeText(draftValue)
                            .then(() => report(`Copied ${draft.name || "value"} to clipboard.`))
                            .catch((c) => report(messageOf(c), true))
                        }
                      >
                        <Copy id="env-drawer-copy-icon" className="size-3.5" aria-hidden="true" />
                        Copy
                      </Button>
                      {!draft.isNew ? (
                        <Button
                          id="env-drawer-delete"
                          variant={armed === `del-${draft.scope}-${draft.originalName}` ? "destructive" : "outline"}
                          size="sm"
                          disabled={saving}
                          onClick={() =>
                            confirm(`del-${draft.scope}-${draft.originalName}`, () => void handleDeleteDraft())
                          }
                        >
                          <Trash2 id="env-drawer-delete-icon" className="size-3.5" aria-hidden="true" />
                          {armed === `del-${draft.scope}-${draft.originalName}` ? "Confirm Delete" : "Delete"}
                        </Button>
                      ) : null}
                      {draftDirty && !saving ? (
                        <span id="env-drawer-unsaved" className="text-xs text-amber-300">
                          Unsaved changes
                        </span>
                      ) : null}
                      <Button
                        id="env-drawer-save"
                        variant="primary"
                        size="sm"
                        disabled={saving || !draftDirty}
                        title={draftDirty ? undefined : "No changes to save"}
                        onClick={() => void saveDraft()}
                      >
                        {saving ? "Saving..." : "Save"}
                      </Button>
                      <Button id="env-drawer-close" variant="ghost" size="sm" onClick={() => setDraft(null)} title="Close editor">
                        <X id="env-drawer-close-icon" className="size-4" aria-hidden="true" />
                      </Button>
                    </div>
                  </div>

                  {draftShouldSuggestExpand ? (
                    <div
                      id="env-drawer-expand-hint"
                      className="flex items-center justify-between gap-2 rounded-md border border-sky-800/60 bg-sky-950/30 px-3 py-1.5 text-xs text-sky-200"
                    >
                      <span id="env-drawer-expand-hint-text" className="flex items-center gap-1.5">
                        <AlertTriangle id="env-drawer-expand-hint-icon" className="size-3.5 shrink-0" aria-hidden="true" />
                        This value contains %VAR% references but is stored as REG_SZ. Windows only expands variables inside
                        REG_EXPAND_SZ.
                      </span>
                      <Button
                        id="env-drawer-convert-expand"
                        variant="outline"
                        size="sm"
                        onClick={() => setDraft({ ...draft, kind: "expandString" })}
                      >
                        <Sparkles id="env-drawer-convert-expand-icon" className="size-3.5" aria-hidden="true" />
                        Convert to REG_EXPAND_SZ
                      </Button>
                    </div>
                  ) : null}

                  {draft.listMode ? (
                    <div id="env-drawer-list-wrap" className="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
                      <div id="env-drawer-list-toolbar" className="flex flex-wrap items-center gap-1.5">
                        <Button id="env-drawer-add-folder" variant="outline" size="sm" onClick={() => void addBrowseRow(true)}>
                          <Plus id="env-drawer-add-folder-icon" className="size-3.5" aria-hidden="true" />
                          Add Folder
                        </Button>
                        <Button id="env-drawer-add-file" variant="outline" size="sm" onClick={() => void addBrowseRow(false)}>
                          Add File
                        </Button>
                        <Button
                          id="env-drawer-add-row"
                          variant="outline"
                          size="sm"
                          onClick={() => setDraft({ ...draft, listRows: [...draft.listRows, ""] })}
                        >
                          Add Blank Row
                        </Button>
                        {needle ? (
                          <div
                            id="env-drawer-matches"
                            className="flex items-center gap-0.5 rounded-md border border-amber-800/60 bg-amber-950/20 py-0.5 pr-0.5 pl-2 text-xs text-amber-200"
                          >
                            <span id="env-drawer-matches-count" className="pr-1 tabular-nums">
                              {drawerMatchIndices.length === 0
                                ? "No matching rows"
                                : `${focusRow && drawerMatchIndices.includes(focusRow.index) ? drawerMatchIndices.indexOf(focusRow.index) + 1 : "–"} / ${drawerMatchIndices.length} rows match`}
                            </span>
                            <Button
                              id="env-drawer-matches-prev"
                              variant="ghost"
                              size="sm"
                              title="Previous match"
                              disabled={drawerMatchIndices.length === 0}
                              onClick={() => stepDrawerMatch(-1)}
                            >
                              <ArrowUp id="env-drawer-matches-prev-icon" className="size-3" aria-hidden="true" />
                            </Button>
                            <Button
                              id="env-drawer-matches-next"
                              variant="ghost"
                              size="sm"
                              title="Next match"
                              disabled={drawerMatchIndices.length === 0}
                              onClick={() => stepDrawerMatch(1)}
                            >
                              <ArrowDown id="env-drawer-matches-next-icon" className="size-3" aria-hidden="true" />
                            </Button>
                          </div>
                        ) : null}
                        <div id="env-drawer-cleanup-btns" className="ml-auto flex flex-wrap items-center gap-1.5">
                          <Button id="env-drawer-dedup" variant="ghost" size="sm" onClick={removeDuplicatesInDraft}>
                            Remove Duplicates
                          </Button>
                          <Button id="env-drawer-clean-empty" variant="ghost" size="sm" onClick={removeEmptyInDraft}>
                            Remove Empty
                          </Button>
                          {selectedEntry?.issues.includes("missing") ? (
                            <Button
                              id="env-drawer-clean-missing"
                              variant={armed === "clean-missing" ? "destructive" : "ghost"}
                              size="sm"
                              onClick={() => confirm("clean-missing", removeMissingInDraft)}
                            >
                              {armed === "clean-missing" ? "Confirm Remove Missing" : "Remove Missing"}
                            </Button>
                          ) : null}
                          <Button id="env-drawer-sort" variant="ghost" size="sm" onClick={sortDraftRows}>
                            Sort A–Z
                          </Button>
                        </div>
                      </div>

                      {reorderLocked ? (
                        <div
                          id="env-drawer-sort-note"
                          className="flex items-center justify-between gap-2 rounded-md border border-zinc-800 bg-zinc-950/50 px-2.5 py-1 text-xs text-zinc-400"
                        >
                          <span id="env-drawer-sort-note-text">
                            Sorted view only. PATH order is unchanged. Clear the sort to drag or move rows.
                          </span>
                          <Button id="env-drawer-sort-clear" variant="ghost" size="sm" onClick={() => setRowSort(null)}>
                            Clear Sort
                          </Button>
                        </div>
                      ) : null}

                      <div id="env-drawer-rows" className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-1">
                        <div
                          id="env-drawer-rows-head"
                          className="sticky top-0 z-10 flex items-center gap-1.5 rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-[11px] font-medium tracking-wide text-zinc-500 uppercase"
                        >
                          <span id="env-drawer-rows-head-grip" className="w-3.5 shrink-0" />
                          <span id="env-drawer-rows-head-dot" className="w-2 shrink-0" />
                          {(
                            [
                              { key: "index", label: "#", className: "w-8" },
                              { key: "issue", label: "Issue", className: "w-36" },
                              { key: "name", label: "Name", className: "min-w-0 flex-1" },
                            ] as const
                          ).map((col) => {
                            const active = rowSort?.key === col.key;
                            const SortIcon = !active ? ArrowUpDown : rowSort.dir === "asc" ? ArrowUp : ArrowDown;
                            return (
                              <button
                                id={`env-drawer-rows-head-${col.key}`}
                                key={col.key}
                                type="button"
                                aria-sort={active ? (rowSort.dir === "asc" ? "ascending" : "descending") : "none"}
                                title={
                                  col.key === "issue"
                                    ? "Sort by issue, then name A–Z"
                                    : col.key === "name"
                                      ? "Sort by name"
                                      : "Sort by PATH order"
                                }
                                onClick={() => toggleRowSort(col.key)}
                                className={cn(
                                  "flex shrink-0 items-center gap-1 text-left uppercase hover:text-zinc-200",
                                  col.className,
                                  active && "text-sky-300",
                                )}
                              >
                                <span id={`env-drawer-rows-head-${col.key}-label`}>{col.label}</span>
                                <SortIcon
                                  id={`env-drawer-rows-head-${col.key}-icon`}
                                  className={cn("size-3", !active && "opacity-40")}
                                  aria-hidden="true"
                                />
                              </button>
                            );
                          })}
                        </div>

                        {sortedDraftRows.map((draftRow) => {
                          const { row, index: idx, expanded, hasTokens, issues, exists } = draftRow;
                          const isMatch = rowMatchesSearch(draftRow);
                          const isFocused = focusRow?.index === idx;
                          return (
                            <div
                              id={`env-drawer-row-${idx}`}
                              key={`${idx}-${draft.name}`}
                              draggable={!reorderLocked}
                              onDragStart={() => setDragIndex(idx)}
                              onDragOver={(event: DragEvent) => event.preventDefault()}
                              onDrop={() => {
                                if (dragIndex !== null) {
                                  moveListRow(dragIndex, idx);
                                }
                                setDragIndex(null);
                              }}
                              onDragEnd={() => setDragIndex(null)}
                              className={cn(
                                "flex flex-col gap-0.5 rounded-md border px-2 py-1 transition-colors",
                                isMatch ? "border-amber-700/60 bg-amber-950/20" : "border-zinc-800 bg-zinc-950/70",
                                isFocused && "ring-2 ring-sky-500",
                              )}
                            >
                              <div id={`env-drawer-row-${idx}-main`} className="flex items-center gap-1.5">
                                <GripVertical
                                  id={`env-drawer-row-${idx}-grip`}
                                  className={cn(
                                    "size-3.5 shrink-0 text-zinc-600",
                                    reorderLocked ? "cursor-not-allowed opacity-30" : "cursor-grab",
                                  )}
                                  aria-hidden="true"
                                />
                                <span
                                  id={`env-drawer-row-${idx}-dot`}
                                  className={cn(
                                    "size-2 shrink-0 rounded-full",
                                    issues.includes("missing")
                                      ? "bg-red-400"
                                      : issues.length > 0
                                        ? "bg-amber-400"
                                        : exists === true
                                          ? "bg-emerald-400"
                                          : "bg-zinc-600",
                                  )}
                                />
                                <span
                                  id={`env-drawer-row-${idx}-index`}
                                  className="w-8 shrink-0 text-[11px] tabular-nums text-zinc-500"
                                >
                                  {idx + 1}
                                </span>
                                <div id={`env-drawer-row-${idx}-issues`} className="flex w-36 shrink-0 flex-wrap gap-1">
                                  {issues.length === 0 ? (
                                    <span id={`env-drawer-row-${idx}-issue-none`} className="text-[10px] text-zinc-600">
                                      —
                                    </span>
                                  ) : (
                                    issues.map((issue) => (
                                      <span
                                        id={`env-drawer-row-${idx}-issue-${issue}`}
                                        key={issue}
                                        title={ROW_ISSUE_META[issue].title}
                                        className={cn("rounded px-1.5 py-0.5 text-[10px]", ROW_ISSUE_META[issue].className)}
                                      >
                                        {ROW_ISSUE_META[issue].label}
                                      </span>
                                    ))
                                  )}
                                </div>
                                <input
                                  id={`env-drawer-row-${idx}-input`}
                                  value={row}
                                  placeholder="C:\Path\To\Folder"
                                  onChange={(e) => updateListRow(idx, e.target.value)}
                                  className="h-7 min-w-0 flex-1 bg-transparent font-mono text-xs text-zinc-100 focus:outline-none"
                                />
                                <Button
                                  id={`env-drawer-row-${idx}-up`}
                                  variant="ghost"
                                  size="sm"
                                  disabled={reorderLocked || idx === 0}
                                  onClick={() => moveListRow(idx, idx - 1)}
                                  title="Move up"
                                >
                                  <ArrowUp id={`env-drawer-row-${idx}-up-icon`} className="size-3" aria-hidden="true" />
                                </Button>
                                <Button
                                  id={`env-drawer-row-${idx}-down`}
                                  variant="ghost"
                                  size="sm"
                                  disabled={reorderLocked || idx === draft.listRows.length - 1}
                                  onClick={() => moveListRow(idx, idx + 1)}
                                  title="Move down"
                                >
                                  <ArrowDown id={`env-drawer-row-${idx}-down-icon`} className="size-3" aria-hidden="true" />
                                </Button>
                                {expanded.trim() ? (
                                  <Button
                                    id={`env-drawer-row-${idx}-reveal`}
                                    variant="ghost"
                                    size="sm"
                                    title="Reveal in Explorer"
                                    onClick={() => void revealPath(expanded).catch((c) => report(messageOf(c), true))}
                                  >
                                    <FolderOpen id={`env-drawer-row-${idx}-reveal-icon`} className="size-3" aria-hidden="true" />
                                  </Button>
                                ) : null}
                                <Button
                                  id={`env-drawer-row-${idx}-remove`}
                                  variant="ghost"
                                  size="sm"
                                  title="Remove row"
                                  onClick={() => removeListRow(idx)}
                                >
                                  <Trash2 id={`env-drawer-row-${idx}-remove-icon`} className="size-3 text-zinc-400" aria-hidden="true" />
                                </Button>
                              </div>
                              {hasTokens ? (
                                <p id={`env-drawer-row-${idx}-expanded`} className="pl-7 font-mono text-[11px] text-zinc-500">
                                  → {expanded}
                                </p>
                              ) : null}
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ) : (
                    <div id="env-drawer-raw-wrap" className="flex flex-col gap-2">
                      <div id="env-drawer-raw-toolbar" className="flex items-center gap-2">
                        <Button id="env-drawer-raw-browse-dir" variant="outline" size="sm" onClick={() => void addBrowseRow(true)}>
                          Browse Folder
                        </Button>
                        <Button id="env-drawer-raw-browse-file" variant="outline" size="sm" onClick={() => void addBrowseRow(false)}>
                          Browse File
                        </Button>
                        {selectedEntry?.singleExists === true ? (
                          <span id="env-drawer-raw-exists" className="text-xs text-emerald-400">
                            Path exists on disk
                          </span>
                        ) : selectedEntry?.singleExists === false ? (
                          <span id="env-drawer-raw-missing" className="text-xs text-red-400">
                            Path does not exist on disk
                          </span>
                        ) : null}
                      </div>
                      <textarea
                        id="env-drawer-raw-input"
                        rows={3}
                        value={draft.rawValue}
                        placeholder="Variable value"
                        onChange={(e) => setDraft({ ...draft, rawValue: e.target.value })}
                        className={cn(
                          "w-full resize-y rounded-md border bg-zinc-950 px-2.5 py-2 font-mono text-xs text-zinc-100",
                          needle && draft.rawValue.toLowerCase().includes(needle) ? "border-amber-600/70" : "border-zinc-700",
                        )}
                      />
                      {containsEnvToken(draft.rawValue) ? (
                        <p id="env-drawer-raw-expanded" className="font-mono text-xs text-zinc-400">
                          Expanded: {expandPreview(draft.rawValue)}
                        </p>
                      ) : null}
                    </div>
                  )}
                </div>
              ) : (
                <div
                  id="env-detail-empty"
                  className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 rounded-lg border border-dashed border-zinc-800 bg-zinc-900/30 p-6 text-center"
                >
                  <List id="env-detail-empty-icon" className="size-6 text-zinc-600" aria-hidden="true" />
                  <p id="env-detail-empty-text" className="max-w-sm text-sm text-zinc-400">
                    {needle
                      ? "Click a match on the left to open that variable and jump straight to the matching entry."
                      : "Select a variable on the left to view and edit its value."}
                  </p>
                  <div id="env-detail-empty-actions" className="flex gap-2">
                    <Button id="env-detail-new-user" variant="outline" size="sm" onClick={() => startNewVar("user")}>
                      <Plus id="env-detail-new-user-icon" className="size-3.5" aria-hidden="true" />
                      New User Variable
                    </Button>
                    <Button
                      id="env-detail-new-system"
                      variant="outline"
                      size="sm"
                      disabled={!snapshot?.isAdmin}
                      onClick={() => startNewVar("system")}
                    >
                      <Plus id="env-detail-new-system-icon" className="size-3.5" aria-hidden="true" />
                      New System Variable
                    </Button>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
