import { ArrowDown, ArrowUp, ChevronLeft, Play, Plus, Save, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import type { TerminalScript, TerminalScriptExtension } from "../../../../../types/app";
import { cn } from "../../../lib/cn";
import { Button } from "../../Button";
import { ScriptEditor } from "./ScriptEditor";

const SCRIPTS_WIDTH_KEY = "ce-desktop-tools.terminal.scripts-width";
const DEFAULT_WIDTH = 288;
const MIN_WIDTH = 200;
const MAX_WIDTH = 640;
const KEYBOARD_STEP = 16;

const EXTENSIONS: { id: TerminalScriptExtension; label: string; shell: string }[] = [
  { id: "ps1", label: ".ps1", shell: "PowerShell" },
  { id: "cmd", label: ".cmd", shell: "Command Prompt" },
  { id: "bat", label: ".bat", shell: "Command Prompt" },
];

const SELECT = "h-7 shrink-0 rounded-md border border-zinc-700 bg-zinc-950 px-1.5 text-xs";

const EXTENSION_BADGE: Record<TerminalScriptExtension, string> = {
  ps1: "bg-sky-500/20 text-sky-300",
  cmd: "bg-amber-500/20 text-amber-300",
  bat: "bg-orange-500/20 text-orange-300",
};

const EXTENSION_TEXT: Record<TerminalScriptExtension, string> = {
  ps1: "text-sky-300",
  cmd: "text-amber-300",
  bat: "text-orange-300",
};

type ScriptSortKey = "extension" | "name";
type ScriptSortDir = "asc" | "desc";

type Props = {
  scripts: TerminalScript[];
  onSave: (scripts: TerminalScript[]) => void;
  onRun: (body: string, extension: TerminalScriptExtension) => void;
};

function newScript(): TerminalScript {
  return {
    id: `script-${crypto.randomUUID().slice(0, 8)}`,
    name: "New script",
    extension: "ps1",
    body: "",
  };
}

function clampWidth(value: number) {
  return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)));
}

function readScriptsWidth() {
  try {
    const raw = localStorage.getItem(SCRIPTS_WIDTH_KEY);
    if (!raw) {
      return DEFAULT_WIDTH;
    }
    const parsed = Number(raw);
    return Number.isFinite(parsed) ? clampWidth(parsed) : DEFAULT_WIDTH;
  } catch {
    return DEFAULT_WIDTH;
  }
}

function writeScriptsWidth(width: number) {
  try {
    localStorage.setItem(SCRIPTS_WIDTH_KEY, String(width));
  } catch {
    // The resized width still applies for this session.
  }
}

function scriptName(script: TerminalScript) {
  return script.name.trim() || "Untitled";
}

function compareScripts(a: TerminalScript, b: TerminalScript, key: ScriptSortKey, dir: ScriptSortDir) {
  const byName = scriptName(a).localeCompare(scriptName(b), undefined, { sensitivity: "base" });
  const byExtension = a.extension.localeCompare(b.extension);
  const primary = key === "name" ? byName : byExtension;
  const secondary = key === "name" ? byExtension : byName;
  const order = primary || secondary;
  return dir === "asc" ? order : -order;
}

function draftOf(
  selected: TerminalScript | null,
  name: string,
  extension: TerminalScriptExtension,
  body: string,
): TerminalScript {
  return {
    ...(selected ?? newScript()),
    name: name.trim() || "Untitled",
    extension,
    body,
  };
}

export function ScriptsPanel({ scripts, onSave, onRun }: Props) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [extension, setExtension] = useState<TerminalScriptExtension>("ps1");
  const [body, setBody] = useState("");
  const [dirty, setDirty] = useState(false);
  const [search, setSearch] = useState("");
  const [sortKey, setSortKey] = useState<ScriptSortKey>("name");
  const [sortDir, setSortDir] = useState<ScriptSortDir>("asc");
  const [width, setWidth] = useState(readScriptsWidth);
  const widthRef = useRef(width);
  const drag = useRef<{ pointerId: number; startX: number; startWidth: number } | null>(null);

  const selected = editingId ? (scripts.find((script) => script.id === editingId) ?? null) : null;
  const editing = editingId !== null;
  const sorted = useMemo(
    () => [...scripts].sort((a, b) => compareScripts(a, b, sortKey, sortDir)),
    [scripts, sortKey, sortDir],
  );
  const query = search.trim().toLowerCase();
  const visibleScripts = query
    ? sorted.filter((script) => `${scriptName(script)}.${script.extension}`.toLowerCase().includes(query))
    : sorted;

  const toggleSort = (key: ScriptSortKey) => {
    if (sortKey === key) {
      setSortDir((dir) => (dir === "asc" ? "desc" : "asc"));
      return;
    }
    setSortKey(key);
    setSortDir("asc");
  };

  useEffect(() => {
    if (!editingId) {
      return;
    }
    const script = scripts.find((entry) => entry.id === editingId);
    if (!script) {
      setEditingId(null);
      setDirty(false);
      return;
    }
    if (dirty) {
      return;
    }
    setName(script.name);
    setExtension(script.extension);
    setBody(script.body);
  }, [editingId, scripts, dirty]);

  const applyWidth = useCallback((next: number) => {
    const clamped = clampWidth(next);
    widthRef.current = clamped;
    setWidth(clamped);
    return clamped;
  }, []);

  const onPointerDown = useCallback((event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: widthRef.current,
    };
  }, []);

  const onPointerMove = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      const active = drag.current;
      if (!active || active.pointerId !== event.pointerId) {
        return;
      }
      applyWidth(active.startWidth + active.startX - event.clientX);
    },
    [applyWidth],
  );

  const endDrag = useCallback((event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current;
    if (!active || active.pointerId !== event.pointerId) {
      return;
    }
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    writeScriptsWidth(widthRef.current);
  }, []);

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLDivElement>) => {
      const next =
        event.key === "ArrowLeft"
          ? widthRef.current + KEYBOARD_STEP
          : event.key === "ArrowRight"
            ? widthRef.current - KEYBOARD_STEP
            : event.key === "Home"
              ? MIN_WIDTH
              : event.key === "End"
                ? MAX_WIDTH
                : null;
      if (next === null) {
        return;
      }
      event.preventDefault();
      writeScriptsWidth(applyWidth(next));
    },
    [applyWidth],
  );

  const onDoubleClick = useCallback(() => {
    writeScriptsWidth(applyWidth(DEFAULT_WIDTH));
  }, [applyWidth]);

  function flushDraft(): TerminalScript[] {
    if (!dirty || !selected) {
      return scripts;
    }
    return scripts.map((script) =>
      script.id === selected.id ? draftOf(selected, name, extension, body) : script,
    );
  }

  function openEditor(script: TerminalScript) {
    setEditingId(script.id);
    setName(script.name);
    setExtension(script.extension);
    setBody(script.body);
    setDirty(false);
  }

  function closeEditor() {
    if (selected && body.trim().length === 0) {
      if (selected.body.trim().length === 0) {
        onSave(scripts.filter((script) => script.id !== selected.id));
      }
      setEditingId(null);
      setDirty(false);
      return;
    }
    if (dirty && selected) {
      onSave(flushDraft());
    }
    setEditingId(null);
    setDirty(false);
  }

  function create() {
    const script = newScript();
    onSave([...scripts, script]);
    openEditor(script);
  }

  function remove(id: string) {
    const source = dirty && selected && selected.id !== id ? flushDraft() : scripts;
    const remaining = source.filter((script) => script.id !== id);
    onSave(remaining);
    if (editingId === id) {
      setEditingId(null);
      setDirty(false);
    }
  }

  const extensionMeta = EXTENSIONS.find((entry) => entry.id === extension) ?? EXTENSIONS[0];

  return (
    <div id="terminal-scripts-shell" style={{ width }} className="relative flex shrink-0">
      <div
        id="terminal-scripts-resize"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize scripts panel"
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={MAX_WIDTH}
        aria-valuenow={width}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onKeyDown={onKeyDown}
        onDoubleClick={onDoubleClick}
        className="group absolute inset-y-0 -left-1.5 z-10 w-3 cursor-col-resize touch-none focus-visible:outline focus-visible:outline-sky-500"
      >
        <span
          id="terminal-scripts-resize-grip"
          className="pointer-events-none absolute inset-y-0 left-1.5 w-px bg-transparent group-hover:bg-sky-500 group-focus-visible:bg-sky-500"
        />
      </div>
      <aside
        id="terminal-scripts"
        className="flex min-h-0 min-w-0 flex-1 flex-col border-l border-zinc-800 bg-zinc-950"
        aria-label="Saved scripts"
      >
        {editing ? (
          <>
            <div id="terminal-scripts-editor-header" className="flex items-center gap-1 border-b border-zinc-800 px-2 py-1">
              <button
                id="terminal-scripts-back"
                type="button"
                title="Back to scripts"
                className="flex min-w-0 flex-1 items-center gap-0.5 text-xs font-medium text-zinc-300 hover:text-zinc-100"
                onClick={closeEditor}
              >
                <ChevronLeft id="terminal-scripts-back-icon" className="size-3.5 shrink-0" aria-hidden="true" />
                <span id="terminal-scripts-back-label">Scripts</span>
              </button>
            </div>
            <div id="terminal-scripts-editor" className="flex min-h-0 flex-1 flex-col gap-1.5 p-2">
              <div id="terminal-scripts-name-row" className="flex items-center gap-1">
                <select
                  id="terminal-scripts-extension"
                  className={cn(SELECT, EXTENSION_TEXT[extension])}
                  aria-label="Script file extension"
                  title={`Runs in ${extensionMeta.shell}`}
                  value={extension}
                  onChange={(event) => {
                    setExtension(event.target.value as TerminalScriptExtension);
                    setDirty(true);
                  }}
                >
                  {EXTENSIONS.map((entry) => (
                    <option id={`terminal-scripts-extension-${entry.id}`} key={entry.id} value={entry.id}>
                      {entry.label}
                    </option>
                  ))}
                </select>
                <input
                  id="terminal-scripts-name"
                  className="h-7 min-w-0 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-xs text-zinc-100 outline-none focus:border-sky-500"
                  placeholder="Name"
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value);
                    setDirty(true);
                  }}
                />
              </div>
              <ScriptEditor
                id="terminal-scripts-body"
                value={body}
                extension={extension}
                placeholder={extension === "ps1" ? "PowerShell…" : "Command Prompt…"}
                onChange={(value) => {
                  setBody(value);
                  setDirty(true);
                }}
              />
              <div id="terminal-scripts-actions" className="flex flex-wrap items-center justify-end gap-1">
                <Button id="terminal-scripts-close" variant="ghost" size="xs" title="Close editor" onClick={closeEditor}>
                  <X id="terminal-scripts-close-icon" className="size-3.5" aria-hidden="true" />
                  Close
                </Button>
                <Button
                  id="terminal-scripts-run"
                  variant="primary"
                  size="xs"
                  className="ml-auto"
                  disabled={body.trim().length === 0}
                  title={`Run in ${extensionMeta.shell}`}
                  onClick={() => onRun(body, extension)}
                >
                  <Play id="terminal-scripts-run-icon" className="size-3.5" aria-hidden="true" />
                  Run
                </Button>
                <Button
                  id="terminal-scripts-save"
                  variant="secondary"
                  size="xs"
                  disabled={body.trim().length === 0}
                  onClick={closeEditor}
                >
                  <Save id="terminal-scripts-save-icon" className="size-3.5" aria-hidden="true" />
                  Save and Close
                </Button>
              </div>
            </div>
          </>
        ) : (
          <>
            <div id="terminal-scripts-header" className="flex items-center gap-1 border-b border-zinc-800 px-2 py-1">
              <h2 id="terminal-scripts-title" className="flex-1 text-xs font-medium text-zinc-300">
                Scripts
              </h2>
              <Button id="terminal-scripts-new" variant="ghost" size="xs" title="New script" onClick={create}>
                <Plus id="terminal-scripts-new-icon" className="size-3.5" aria-hidden="true" />
              </Button>
            </div>
            <input
              id="terminal-scripts-search"
              type="search"
              aria-label="Search scripts by name or extension"
              placeholder="Search scripts…"
              className="mx-2 mt-2 mb-1 h-7 min-w-0 shrink-0 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-xs text-zinc-100 outline-none focus:border-sky-500"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
            <div id="terminal-scripts-columns" className="flex items-center gap-0.5 border-b border-zinc-800 py-0.5 pl-3 pr-1.5">
              <div id="terminal-scripts-columns-fields" className="flex min-w-0 flex-1 items-center gap-1.5">
                <ScriptSortHeader
                  id="terminal-scripts-sort-extension"
                  label="Ext"
                  column="extension"
                  active={sortKey}
                  dir={sortDir}
                  onSort={toggleSort}
                  className="w-14 shrink-0"
                />
                <ScriptSortHeader
                  id="terminal-scripts-sort-name"
                  label="Name"
                  column="name"
                  active={sortKey}
                  dir={sortDir}
                  onSort={toggleSort}
                  className="min-w-0 flex-1"
                />
              </div>
              <span id="terminal-scripts-columns-actions" className="w-[2.625rem] shrink-0" aria-hidden="true" />
            </div>
            <ul id="terminal-scripts-list" className="min-h-0 flex-1 overflow-y-auto py-1">
              {visibleScripts.length === 0 ? (
                <li id="terminal-scripts-empty" className="px-3 py-6 text-center text-xs text-zinc-500">
                  {scripts.length === 0 ? "No scripts yet" : "No matching scripts"}
                </li>
              ) : (
                visibleScripts.map((script) => (
                  <li id={`terminal-script-item-${script.id}`} key={script.id} className="px-1">
                    <div
                      id={`terminal-script-row-${script.id}`}
                      className="group flex cursor-pointer items-center gap-0.5 rounded-md pl-2 pr-0.5 text-zinc-300 hover:bg-zinc-800/80"
                      onClick={() => openEditor(script)}
                    >
                      <button
                        id={`terminal-script-label-${script.id}`}
                        type="button"
                        title="Edit"
                        aria-label={`Edit ${script.name || "Untitled"}`}
                        className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 py-1.5 text-left text-xs"
                        onClick={() => openEditor(script)}
                      >
                        <span
                          id={`terminal-script-ext-${script.id}`}
                          title={EXTENSIONS.find((entry) => entry.id === script.extension)?.shell}
                          className={cn(
                            "w-14 shrink-0 rounded px-1 text-center font-mono text-[10px] leading-4",
                            EXTENSION_BADGE[script.extension],
                          )}
                        >
                          .{script.extension}
                        </span>
                        <span id={`terminal-script-name-${script.id}`} className="min-w-0 flex-1 truncate">
                          {scriptName(script)}
                        </span>
                      </button>
                      <span
                        id={`terminal-script-run-wrap-${script.id}`}
                        className="inline-flex"
                        onClick={(event) => event.stopPropagation()}
                      >
                        <button
                          id={`terminal-script-run-${script.id}`}
                          type="button"
                          aria-label={`Run ${script.name || "Untitled"}`}
                          title="Run"
                          disabled={script.body.trim().length === 0}
                          className={cn(
                            "rounded p-1 text-zinc-500 opacity-0 hover:bg-zinc-700 hover:text-sky-300 group-hover:opacity-100 focus-visible:opacity-100",
                            "disabled:cursor-not-allowed disabled:opacity-0 disabled:group-hover:opacity-40",
                          )}
                          onClick={() => onRun(script.body, script.extension)}
                        >
                          <Play id={`terminal-script-run-icon-${script.id}`} className="size-3" aria-hidden="true" />
                        </button>
                      </span>
                      <span
                        id={`terminal-script-delete-wrap-${script.id}`}
                        className="inline-flex"
                        onClick={(event) => event.stopPropagation()}
                      >
                        <button
                          id={`terminal-script-delete-${script.id}`}
                          type="button"
                          aria-label={`Delete ${script.name || "Untitled"}`}
                          title="Delete"
                          className="rounded p-1 text-zinc-500 opacity-0 hover:bg-zinc-700 hover:text-red-300 group-hover:opacity-100 focus-visible:opacity-100"
                          onClick={() => remove(script.id)}
                        >
                          <Trash2 id={`terminal-script-delete-icon-${script.id}`} className="size-3" aria-hidden="true" />
                        </button>
                      </span>
                    </div>
                  </li>
                ))
              )}
            </ul>
          </>
        )}
      </aside>
    </div>
  );
}

function ScriptSortHeader({
  id,
  label,
  column,
  active,
  dir,
  onSort,
  className,
}: {
  id: string;
  label: string;
  column: ScriptSortKey;
  active: ScriptSortKey;
  dir: ScriptSortDir;
  onSort: (key: ScriptSortKey) => void;
  className?: string;
}) {
  const selected = active === column;
  return (
    <button
      id={id}
      type="button"
      aria-sort={selected ? (dir === "asc" ? "ascending" : "descending") : "none"}
      title={`Sort by ${label.toLowerCase()}`}
      className={cn(
        "flex items-center gap-0.5 text-[11px] font-medium text-zinc-500 hover:text-zinc-200",
        selected && "text-zinc-200",
        className,
      )}
      onClick={() => onSort(column)}
    >
      <span id={`${id}-label`}>{label}</span>
      {selected && dir === "desc" ? (
        <ArrowDown id={`${id}-icon`} className="size-3 shrink-0" aria-hidden="true" />
      ) : (
        <ArrowUp id={`${id}-icon`} className={cn("size-3 shrink-0", !selected && "invisible")} aria-hidden="true" />
      )}
    </button>
  );
}
