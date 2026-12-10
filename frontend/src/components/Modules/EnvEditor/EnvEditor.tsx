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
  FolderOpen,
  GripVertical,
  KeyRound,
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
import { useCallback, useEffect, useMemo, useState, type DragEvent } from "react";
import type {
  EnvEntryIssue,
  EnvPathItem,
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
  const [expandedVars, setExpandedVars] = useState<Set<string>>(() => new Set(["system:PATH", "user:PATH"]));
  const [draft, setDraft] = useState<EditorDraft | null>(null);
  const [undoStack, setUndoStack] = useState<UndoAction[]>([]);
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [pendingImport, setPendingImport] = useState<PendingImport | null>(null);
  const [showPresets, setShowPresets] = useState(false);
  const [rowSort, setRowSort] = useState<RowSort | null>(null);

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

  const expansionLookup = useMemo(() => {
    const map = new Map<string, string>();
    if (!snapshot) {
      return map;
    }
    for (const e of snapshot.system) {
      map.set(e.name.toLowerCase(), e.expandedValue);
    }
    for (const e of snapshot.user) {
      if (e.name.toLowerCase() !== "path") {
        map.set(e.name.toLowerCase(), e.expandedValue);
      }
    }
    return map;
  }, [snapshot]);

  const expandPreview = useCallback(
    (input: string) => {
      return input.replace(/%([^%\\\r\n/]+)%/g, (whole, token: string) => {
        const hit = expansionLookup.get(token.toLowerCase());
        return hit !== undefined ? hit : whole;
      });
    },
    [expansionLookup],
  );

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
      const needle = filterText.trim().toLowerCase();
      if (!needle) {
        return true;
      }
      return (
        entry.name.toLowerCase().includes(needle) ||
        entry.rawValue.toLowerCase().includes(needle) ||
        entry.expandedValue.toLowerCase().includes(needle)
      );
    },
    [filterKind, filterText],
  );

  const systemFiltered = useMemo(
    () => (snapshot?.system ?? []).filter(matchesFilters),
    [snapshot?.system, matchesFilters],
  );
  const userFiltered = useMemo(
    () => (snapshot?.user ?? []).filter(matchesFilters),
    [snapshot?.user, matchesFilters],
  );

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

  const selectEntry = useCallback((entry: EnvVarEntry) => {
    setDraft(draftFromEntry(entry));
  }, []);

  const startNewVar = useCallback((scope: EnvScope) => {
    setShowPresets(false);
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

  const toggleExpandTree = useCallback((key: string) => {
    setExpandedVars((prev) => {
      const next = new Set(prev);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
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

  const findOnPath = useCallback(
    (expanded: string): EnvScope | null => {
      const key = normalizePathKey(expanded);
      if (!key || !snapshot) {
        return null;
      }
      const inScope = (scope: EnvScope) =>
        snapshot.effectivePath.some((item) => item.scope === scope && normalizePathKey(item.expanded) === key);
      if (inScope("user")) {
        return "user";
      }
      return inScope("system") ? "system" : null;
    },
    [snapshot],
  );

  const appendToUserPath = useCallback(
    async (dirs: string[], label: string) => {
      const existing = entryMap.get("user:path");
      const existingKeys = new Set(
        (existing?.items ?? []).flatMap((item) => [normalizePathKey(item.raw), normalizePathKey(item.expanded)]),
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
        report(`${label} is already on User PATH.`);
        return;
      }

      const base = (existing?.rawValue ?? "").replace(/;+$/, "");
      const value = base ? `${base};${toAdd.join(";")}` : toAdd.join(";");
      const kind: EnvValueKind =
        !existing || existing.kind === "expandString" || toAdd.some(containsEnvToken) ? "expandString" : existing.kind;
      const name = existing?.name ?? "Path";

      setSaving(true);
      try {
        const next = await envEditorSave({ scope: "user", name, originalName: existing?.name ?? null, kind, value });
        setSnapshot(next);
        setUndoStack((prev) =>
          [
            existing
              ? {
                  label: `Undo adding ${label} to User PATH`,
                  apply: () =>
                    envEditorSave({
                      scope: "user",
                      name: existing.name,
                      originalName: name,
                      kind: existing.kind,
                      value: existing.rawValue,
                    }),
                }
              : {
                  label: `Undo adding ${label} to User PATH`,
                  apply: () => envEditorDelete("user", name),
                },
            ...prev,
          ].slice(0, 15),
        );

        const savedPath = next.user.find((e) => e.name.toLowerCase() === "path");
        setDraft((cur) =>
          cur && !cur.isNew && cur.scope === "user" && cur.originalName?.toLowerCase() === "path" && savedPath
            ? draftFromEntry(savedPath)
            : cur,
        );
        report(`Added ${label} to User PATH and broadcast WM_SETTINGCHANGE.`);
      } catch (caught) {
        report(messageOf(caught), true);
      } finally {
        setSaving(false);
      }
    },
    [entryMap, expandPreview, report],
  );

  const browseAndAppend = useCallback(async () => {
    const picked = await open({ multiple: true, directory: true, title: "Add folder(s) to User PATH" });
    if (!picked) {
      return;
    }
    const dirs = Array.isArray(picked) ? picked : [picked];
    await appendToUserPath(dirs, dirs.length === 1 ? dirs[0] : `${dirs.length} folders`);
  }, [appendToUserPath]);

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

    return (
      <div
        id={`env-pane-${scope}`}
        className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-zinc-800 bg-zinc-900/40"
      >
        <div
          id={`env-pane-${scope}-header`}
          className="flex items-center justify-between gap-2 border-b border-zinc-800 bg-zinc-900 px-3 py-2"
        >
          <div id={`env-pane-${scope}-title-wrap`} className="flex min-w-0 items-center gap-2">
            <h2 id={`env-pane-${scope}-title`} className="text-xs font-semibold tracking-wide text-zinc-200 uppercase">
              {isSystem ? "System Variables (HKLM)" : "User Variables (HKCU)"}
            </h2>
            <span id={`env-pane-${scope}-count`} className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] tabular-nums text-zinc-400">
              {entries.length}
            </span>
            {readOnlyHint ? (
              <span id={`env-pane-${scope}-ro`} className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-300">
                Admin to edit
              </span>
            ) : null}
          </div>
          <div id={`env-pane-${scope}-actions`} className="flex shrink-0 items-center gap-1">
            <Button
              id={`env-pane-${scope}-regedit`}
              variant="ghost"
              size="sm"
              title={`Open ${regKey} in Registry Editor`}
              onClick={() => void shellOpenRegedit(regKey).catch((c) => report(messageOf(c), true))}
            >
              <KeyRound id={`env-pane-${scope}-regedit-icon`} className="size-3.5" aria-hidden="true" />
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

        <div id={`env-pane-${scope}-list`} className="min-h-0 flex-1 divide-y divide-zinc-800/70 overflow-y-auto">
          {entries.length === 0 ? (
            <p id={`env-pane-${scope}-empty`} className="py-10 text-center text-xs text-zinc-500">
              {snapshot ? "No variables match the current filter." : "Loading environment variables..."}
            </p>
          ) : (
            entries.map((entry) => {
              const key = `${entry.scope}:${entry.name}`;
              const rowId = `env-var-${domKey(entry.scope, entry.name)}`;
              const isSelected =
                draft &&
                !draft.isNew &&
                draft.scope === entry.scope &&
                (draft.originalName ?? draft.name).toLowerCase() === entry.name.toLowerCase();
              const isExpanded = entry.isList && expandedVars.has(key);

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
                    {entry.isList ? (
                      <button
                        id={`${rowId}-expand`}
                        type="button"
                        aria-label={isExpanded ? `Collapse ${entry.name}` : `Expand ${entry.name}`}
                        onClick={(event) => {
                          event.stopPropagation();
                          toggleExpandTree(key);
                        }}
                        className="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                      >
                        {isExpanded ? (
                          <ChevronDown id={`${rowId}-expand-icon`} className="size-3.5" aria-hidden="true" />
                        ) : (
                          <ChevronRight id={`${rowId}-expand-icon`} className="size-3.5" aria-hidden="true" />
                        )}
                      </button>
                    ) : (
                      <span
                        id={`${rowId}-dot`}
                        className={cn(
                          "mt-1.5 size-2 shrink-0 rounded-full",
                          entry.singleExists === false
                            ? "bg-red-400"
                            : entry.issues.length > 0
                              ? "bg-amber-400"
                              : entry.singleExists === true
                                ? "bg-emerald-400"
                                : "bg-zinc-600",
                        )}
                      />
                    )}

                    <div id={`${rowId}-content`} className="min-w-0 flex-1">
                      <div id={`${rowId}-top`} className="flex flex-wrap items-center gap-1.5">
                        <span id={`${rowId}-name`} className="font-mono text-xs font-semibold text-zinc-100">
                          {entry.name}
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
                      <p
                        id={`${rowId}-val`}
                        className="mt-0.5 truncate font-mono text-xs text-zinc-400"
                        title={entry.expandedValue}
                      >
                        {entry.isList
                          ? `${entry.items.length} ${entry.items.length === 1 ? "entry" : "entries"} · ${entry.rawValue}`
                          : entry.rawValue || "(empty)"}
                      </p>
                    </div>
                  </div>

                  {isExpanded ? (
                    <ul id={`${rowId}-tree`} className="mb-2 ml-8 mr-3 flex flex-col gap-1 border-l border-zinc-800 pl-2.5">
                      {entry.items.map((item: EnvPathItem, idx: number) => (
                        <li
                          id={`${rowId}-item-${idx}`}
                          key={`${idx}-${item.raw}`}
                          onClick={() => selectEntry(entry)}
                          className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-0.5 text-xs hover:bg-zinc-800/60"
                        >
                          <span
                            id={`${rowId}-item-${idx}-dot`}
                            className={cn(
                              "size-1.5 shrink-0 rounded-full",
                              item.isEmpty || item.isDuplicate
                                ? "bg-amber-400"
                                : item.exists === false
                                  ? "bg-red-400"
                                  : item.exists === true
                                    ? "bg-emerald-400"
                                    : "bg-zinc-600",
                            )}
                          />
                          <span
                            id={`${rowId}-item-${idx}-text`}
                            className={cn(
                              "min-w-0 flex-1 truncate font-mono",
                              item.exists === false ? "text-red-300" : "text-zinc-300",
                            )}
                            title={item.expanded !== item.raw ? `Expanded: ${item.expanded}` : item.raw}
                          >
                            {item.isEmpty ? "(empty entry)" : item.raw}
                          </span>
                          {item.isDuplicate ? (
                            <span id={`${rowId}-item-${idx}-dup`} className="rounded bg-amber-500/15 px-1 text-[10px] text-amber-300">
                              Dup
                            </span>
                          ) : null}
                          {item.exists === false ? (
                            <span id={`${rowId}-item-${idx}-miss`} className="rounded bg-red-500/15 px-1 text-[10px] text-red-300">
                              Missing
                            </span>
                          ) : null}
                        </li>
                      ))}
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

      {showPresets ? (
        <PathPresetPanel
          snapshot={snapshot}
          saving={saving}
          findOnPath={findOnPath}
          onAdd={(dir, label) => void appendToUserPath([dir], label)}
          onBrowse={() => void browseAndAppend()}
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
        <div id="env-editor-controls" className={cn("flex flex-wrap items-center gap-2", draft && "hidden")}>
          <div id="env-editor-search-wrap" className="relative w-72">
            <Search
              id="env-editor-search-icon"
              className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              id="env-editor-search"
              value={filterText}
              placeholder="Filter variables or values"
              onChange={(event) => setFilterText(event.target.value)}
              className={cn(INPUT, "w-full pl-8")}
            />
          </div>

          <div id="env-editor-views" className="flex items-center rounded-md border border-zinc-800 bg-zinc-900/60 p-0.5 text-xs">
            {(
              [
                { id: "split", label: "Split" },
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
            className={cn("flex min-h-0 flex-1 flex-col gap-3 overflow-hidden", draft && "hidden")}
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
          <div id="env-panes" className={cn("flex min-h-0 flex-1 flex-col gap-3 lg:flex-row", draft && "hidden")}>
            {viewMode === "split" || viewMode === "system"
              ? renderScopePane("system", systemFiltered, snapshot?.systemRegistryKey ?? "")
              : null}
            {viewMode === "split" || viewMode === "user"
              ? renderScopePane("user", userFiltered, snapshot?.userRegistryKey ?? "")
              : null}
          </div>
        )}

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

                  {sortedDraftRows.map(({ row, index: idx, expanded, hasTokens, issues, exists }) => {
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
                        className="flex flex-col gap-0.5 rounded-md border border-zinc-800 bg-zinc-950/70 px-2 py-1"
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
                  className="w-full resize-y rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-2 font-mono text-xs text-zinc-100"
                />
                {containsEnvToken(draft.rawValue) ? (
                  <p id="env-drawer-raw-expanded" className="font-mono text-xs text-zinc-400">
                    Expanded: {expandPreview(draft.rawValue)}
                  </p>
                ) : null}
              </div>
            )}
          </div>
        ) : null}
      </div>
    </section>
  );
}
