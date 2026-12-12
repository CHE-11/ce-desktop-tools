import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ClipboardCopy,
  Columns2,
  Copy,
  Eraser,
  FolderOpen,
  Minus,
  Plus,
  Rows2,
  ScrollText,
  Shield,
  SquareChevronRight,
  SquareSplitHorizontal,
  SquareTerminal,
  Ungroup,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import type { TerminalScript, TerminalScriptExtension, TerminalSettings } from "../../../../../types/app";
import type { ShellInfo, ShellKind, TerminalSession } from "../../../../../types/terminal";
import { cn } from "../../../lib/cn";
import { baseName, messageOf, pickedFolderPath } from "../../../lib/message";
import {
  terminalKill,
  terminalIsFolder,
  terminalList,
  terminalSettings,
  terminalSettingsSave,
  terminalShells,
  terminalPrepareScript,
  terminalSpawn,
  terminalWrite,
  waitForTerminalOutput,
} from "../../../lib/terminal-client";
import { Button } from "../../Button";
import { changeDirectory, quotePath, PasteMode, pasteChunks, isMultiline, normalizePaste, scriptInvocation } from "./paste";
import { PasteDialog } from "./PasteDialog";
import { ScriptsPanel } from "./ScriptsPanel";
import { TerminalViewHandle, TerminalView } from "./TerminalView";


const DEFAULT_SETTINGS: TerminalSettings = {
  defaultShell: "powershell",
  copyOnSelect: false,
  confirmMultilinePaste: true,
  fontSize: 14,
  showScripts: false,
  scripts: [],
};

const LINE_DELAY_MS = 60;

type Tab = TerminalSession & { exited: boolean };

type SplitDirection = "row" | "column";

/** Tabs that are shown together. Two panes means the group is split. */
type TabGroup = { id: string; panes: string[]; direction: SplitDirection; ratio: number };

/** Every tab belongs to one group, in tab bar order. The active group is the one on screen. */
type Layout = { groups: TabGroup[]; active: string | null; focus: number };

const EMPTY_LAYOUT: Layout = { groups: [], active: null, focus: 0 };
const MIN_SPLIT = 0.15;
const MAX_SPLIT = 0.85;

let groupCount = 0;

function newGroup(panes: string[]): TabGroup {
  groupCount += 1;
  return { id: `group-${groupCount}`, panes, direction: "row", ratio: 0.5 };
}

function groupOf(layout: Layout, id: string) {
  return layout.groups.find((group) => group.panes.includes(id));
}

function activeGroupOf(layout: Layout) {
  return layout.groups.find((group) => group.id === layout.active);
}

/** Add a tab in its own group at the end of the bar and show it. */
function addTab(layout: Layout, id: string): Layout {
  const group = newGroup([id]);
  return { groups: [...layout.groups, group], active: group.id, focus: 0 };
}

/** Show the group the tab belongs to and focus the tab inside it. */
function showTab(layout: Layout, id: string): Layout {
  const group = groupOf(layout, id);
  if (!group) {
    return layout;
  }
  const focus = group.panes.indexOf(id);
  return group.id === layout.active && focus === layout.focus ? layout : { ...layout, active: group.id, focus };
}

function detach(groups: TabGroup[], id: string): TabGroup[] {
  return groups
    .map((group) => (group.panes.includes(id) ? { ...group, panes: group.panes.filter((pane) => pane !== id) } : group))
    .filter((group) => group.panes.length > 0);
}

/** Put the tab beside the anchor tab. A tab already beside the anchor moves out to its own group. */
function splitWith(layout: Layout, anchorId: string, id: string): Layout {
  if (anchorId === id) {
    return showTab(layout, id);
  }
  let groups = detach(layout.groups, id);
  const anchor = groups.find((group) => group.panes.includes(anchorId));
  if (!anchor) {
    return addTab(layout, id);
  }
  const displaced = anchor.panes.find((pane) => pane !== anchorId);
  const panes = [anchorId, id];
  groups = groups.flatMap((group) =>
    group.id === anchor.id ? [{ ...group, panes }, ...(displaced ? [newGroup([displaced])] : [])] : [group],
  );
  return { groups, active: anchor.id, focus: 1 };
}

/** Break a split into one group per terminal, keeping the focused one on screen. */
function splitOut(layout: Layout, groupId: string): Layout {
  const group = layout.groups.find((item) => item.id === groupId);
  if (!group || group.panes.length < 2) {
    return layout;
  }
  const solos = group.panes.map((pane) => newGroup([pane]));
  const groups = layout.groups.flatMap((item) => (item.id === groupId ? solos : [item]));
  if (layout.active !== groupId) {
    return { ...layout, groups };
  }
  return { groups, active: solos[layout.focus]?.id ?? solos[0].id, focus: 0 };
}

/** Drop a closed tab. A split collapses to the pane that is left; an empty group shows its neighbor. */
function withoutTab(layout: Layout, id: string): Layout {
  const index = layout.groups.findIndex((group) => group.panes.includes(id));
  if (index < 0) {
    return layout;
  }
  const groups = detach(layout.groups, id);
  if (groups.some((group) => group.id === layout.active)) {
    return { groups, active: layout.active, focus: layout.active === layout.groups[index].id ? 0 : layout.focus };
  }
  const next = groups[Math.min(Math.max(0, index - 1), groups.length - 1)];
  return { groups, active: next?.id ?? null, focus: 0 };
}

function updateGroup(layout: Layout, groupId: string | null, change: Partial<TabGroup>): Layout {
  return { ...layout, groups: layout.groups.map((group) => (group.id === groupId ? { ...group, ...change } : group)) };
}

/** Swap a restarted terminal into the same tab and split position. */
function replaceTab(layout: Layout, oldId: string, newId: string): Layout {
  return {
    ...layout,
    groups: layout.groups.map((group) => ({
      ...group,
      panes: group.panes.map((pane) => (pane === oldId ? newId : pane)),
    })),
  };
}

function shellMatchesExtension(shell: ShellKind, extension: TerminalScriptExtension) {
  if (extension === "cmd" || extension === "bat") {
    return shell === "cmd";
  }
  return shell === "powershell" || shell === "pwsh";
}

function shellForExtension(extension: TerminalScriptExtension, preferred: ShellKind): ShellKind {
  if (extension === "cmd" || extension === "bat") {
    return "cmd";
  }
  return preferred === "pwsh" ? "pwsh" : "powershell";
}

type Props = {
  active: boolean;
};

function sleep(ms: number) {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

export function TerminalTool({ active }: Props) {
  const [shells, setShells] = useState<ShellInfo[]>([]);
  const [settings, setSettings] = useState<TerminalSettings>(DEFAULT_SETTINGS);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [layout, setLayout] = useState<Layout>(EMPTY_LAYOUT);
  const resizeArea = useRef<DOMRect | null>(null);
  const [newShell, setNewShell] = useState<ShellKind>("powershell");
  const [shellMenuOpen, setShellMenuOpen] = useState(false);
  const shellMenuRef = useRef<HTMLDivElement>(null);
  const [cwd, setCwd] = useState<string | null>(null);
  const [restartingAdmin, setRestartingAdmin] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [paste, setPaste] = useState<{ text: string; tabId: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const views = useRef(new Map<string, TerminalViewHandle>());
  const noticeTimer = useRef<number | undefined>(undefined);
  const started = useRef(false);
  const dropTabs = useRef<Tab[]>([]);
  const [dragOverId, setDragOverId] = useState<string | null>(null);

  const flash = useCallback((message: string) => {
    setNotice(message);
    window.clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), 2000);
  }, []);

  useEffect(() => () => window.clearTimeout(noticeTimer.current), []);

  useEffect(() => {
    if (!shellMenuOpen) {
      return;
    }
    const onPointerDown = (event: PointerEvent) => {
      if (!shellMenuRef.current?.contains(event.target as Node)) {
        setShellMenuOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setShellMenuOpen(false);
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [shellMenuOpen]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    const tabAt = (position: { x: number; y: number }) => {
      const x = position.x / window.devicePixelRatio;
      const y = position.y / window.devicePixelRatio;
      return (
        dropTabs.current.find((tab) => {
          const area = document.getElementById(`terminal-view-${tab.id}`)?.getBoundingClientRect();
          return !!area && area.width > 0 && x >= area.left && x <= area.right && y >= area.top && y <= area.bottom;
        }) ?? null
      );
    };
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "leave") {
          setDragOverId(null);
          return;
        }
        const tab = tabAt(payload.position);
        if (payload.type !== "drop") {
          setDragOverId(tab?.id ?? null);
          return;
        }
        setDragOverId(null);
        const paths = payload.paths.map((path) => path.trim()).filter(Boolean);
        if (!tab || paths.length === 0) {
          return;
        }
        void (async () => {
          try {
            if (paths.length === 1 && (await terminalIsFolder(paths[0]))) {
              await terminalWrite(tab.id, changeDirectory(paths[0], tab.shell));
            } else {
              await terminalWrite(tab.id, paths.map((path) => quotePath(path, tab.shell)).join(" "));
            }
            views.current.get(tab.id)?.focus();
          } catch (caught) {
            setError(messageOf(caught));
          }
        })();
      })
      .then((stop) => {
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const openTab = useCallback(
    async (shell: ShellKind, folder: string | null, admin: boolean, splitFrom: string | null = null): Promise<Tab | null> => {
      try {
        const result = await terminalSpawn(shell, folder, 120, 30, admin);
        setError(null);
        if (result.kind === "externalWindow") {
          flash("Opened an elevated shell in a new window.");
          return null;
        }
        const tab = { ...result.session, exited: false };
        setTabs((current) => [...current, tab]);
        setLayout((current) => (splitFrom ? splitWith(current, splitFrom, tab.id) : addTab(current, tab.id)));
        return tab;
      } catch (caught) {
        setError(messageOf(caught));
        return null;
      }
    },
    [flash],
  );

  useEffect(() => {
    if (!active || started.current) {
      return;
    }
    started.current = true;
    void (async () => {
      try {
        const [available, saved, existing] = await Promise.all([terminalShells(), terminalSettings(), terminalList()]);
        setShells(available);
        setSettings(saved);
        const preferred = available.some((shell) => shell.id === saved.defaultShell)
          ? saved.defaultShell
          : (available[0]?.id ?? "cmd");
        setNewShell(preferred);
        if (existing.length > 0) {
          setTabs(existing.map((session) => ({ ...session, exited: false })));
          const groups = existing.map((session) => newGroup([session.id]));
          setLayout({ groups, active: groups[0].id, focus: 0 });
        } else {
          await openTab(preferred, null, false);
        }
      } catch (caught) {
        setError(messageOf(caught));
      }
    })();
  }, [active, openTab]);

  async function updateSettings(change: Partial<TerminalSettings>) {
    const next = { ...settings, ...change };
    setSettings(next);
    try {
      setSettings(await terminalSettingsSave(next));
    } catch (caught) {
      setError(messageOf(caught));
    }
  }

  function zoom(delta: number) {
    const fontSize = delta === 0 ? DEFAULT_SETTINGS.fontSize : Math.min(32, Math.max(8, settings.fontSize + delta));
    if (fontSize !== settings.fontSize) {
      void updateSettings({ fontSize });
    }
  }

  function closeTab(id: string) {
    void terminalKill(id).catch(() => undefined);
    views.current.delete(id);
    setTabs((list) => list.filter((tab) => tab.id !== id));
    setLayout((current) => withoutTab(current, id));
  }

  function splitTab(id: string) {
    const anchor = tabs.find((tab) => tab.id === id);
    void openTab(anchor?.shell ?? preferredShell, cwd, false, id);
  }

  async function restartAsAdmin() {
    if (restartingAdmin) {
      return;
    }
    setRestartingAdmin(true);
    setError(null);
    try {
      const snapshot = tabs;
      if (snapshot.length === 0) {
        await openTab(preferredShell, cwd, true);
        return;
      }
      let openedExternal = false;
      let restarted = 0;
      for (const tab of snapshot) {
        const result = await terminalSpawn(tab.shell, tab.cwd || cwd, 120, 30, true);
        if (result.kind === "externalWindow") {
          openedExternal = true;
          closeTab(tab.id);
          continue;
        }
        const next: Tab = { ...result.session, title: tab.title, exited: false };
        setTabs((list) => list.map((item) => (item.id === tab.id ? next : item)));
        setLayout((current) => replaceTab(current, tab.id, next.id));
        views.current.delete(tab.id);
        void terminalKill(tab.id).catch(() => undefined);
        restarted += 1;
      }
      if (openedExternal) {
        flash(snapshot.length === 1 ? "Opened an elevated shell in a new window." : "Opened elevated shells in new windows.");
      } else if (restarted > 0) {
        flash(restarted === 1 ? "Restarted the terminal as administrator." : "Restarted terminals as administrator.");
      }
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setRestartingAdmin(false);
    }
  }

  function setSplitRatio(ratio: number) {
    setLayout((current) => updateGroup(current, current.active, { ratio }));
  }

  function startResize(event: ReactPointerEvent<HTMLDivElement>) {
    const area = event.currentTarget.parentElement?.getBoundingClientRect();
    if (!area || event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    resizeArea.current = area;
  }

  function resize(event: ReactPointerEvent<HTMLDivElement>) {
    const area = resizeArea.current;
    if (!area) {
      return;
    }
    const ratio =
      splitDirection === "row" ? (event.clientX - area.left) / area.width : (event.clientY - area.top) / area.height;
    setSplitRatio(Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, ratio)));
  }

  function stopResize() {
    resizeArea.current = null;
    currentView()?.focus();
  }

  function resizeWithKeys(event: ReactKeyboardEvent<HTMLDivElement>) {
    const back = splitDirection === "row" ? "ArrowLeft" : "ArrowUp";
    const forward = splitDirection === "row" ? "ArrowRight" : "ArrowDown";
    if (event.key !== back && event.key !== forward) {
      return;
    }
    event.preventDefault();
    const step = event.key === forward ? 0.05 : -0.05;
    setSplitRatio(Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, splitRatio + step)));
  }

  async function chooseCwd() {
    const picked = await open({ multiple: false, directory: true, title: "Start new terminals in this folder" });
    const path = pickedFolderPath(picked);
    if (path) {
      setCwd(path);
    }
  }

  async function sendPaste(tab: Tab, text: string, mode: PasteMode) {
    try {
      const chunks = pasteChunks(text, mode, tab.shell);
      for (const [index, chunk] of chunks.entries()) {
        await terminalWrite(tab.id, chunk);
        if (index < chunks.length - 1) {
          await sleep(LINE_DELAY_MS);
        }
      }
    } catch (caught) {
      setError(messageOf(caught));
    }
    views.current.get(tab.id)?.focus();
  }

  function handlePaste(tab: Tab, raw: string) {
    if (tab.exited) {
      return;
    }
    if (!isMultiline(raw)) {
      const single = normalizePaste(raw, false).replace(/\n+$/, "");
      void terminalWrite(tab.id, single).catch((caught) => setError(messageOf(caught)));
      return;
    }
    if (settings.confirmMultilinePaste) {
      setPaste({ text: raw, tabId: tab.id });
      return;
    }
    void sendPaste(tab, normalizePaste(raw, false), "lines");
  }

  function saveScripts(scripts: TerminalScript[]) {
    void updateSettings({ scripts });
  }

  const activeGroup = activeGroupOf(layout);
  const visiblePanes = activeGroup?.panes ?? [];
  const activeId = visiblePanes[layout.focus] ?? null;
  const split = visiblePanes.length === 2;
  const splitDirection = activeGroup?.direction ?? "row";
  const splitRatio = activeGroup?.ratio ?? 0.5;
  const current = tabs.find((tab) => tab.id === activeId) ?? null;
  dropTabs.current = active ? tabs.filter((tab) => visiblePanes.includes(tab.id) && !tab.exited) : [];
  const tabsById = new Map(tabs.map((tab) => [tab.id, tab]));
  const currentView = () => (current ? views.current.get(current.id) : undefined);
  const pasteTab = paste ? tabs.find((tab) => tab.id === paste.tabId) : undefined;

  function runPrepared(tab: Tab, path: string, extension: TerminalScriptExtension) {
    setLayout((layout) => showTab(layout, tab.id));
    void terminalWrite(tab.id, scriptInvocation(path, extension, tab.shell))
      .catch((caught) => setError(messageOf(caught)))
      .finally(() => views.current.get(tab.id)?.focus());
  }

  function runScript(body: string, extension: TerminalScriptExtension) {
    const text = normalizePaste(body, false);
    if (!text.trim()) {
      return;
    }
    const match =
      current && !current.exited && shellMatchesExtension(current.shell, extension)
        ? current
        : (tabs.find((tab) => !tab.exited && shellMatchesExtension(tab.shell, extension)) ?? null);
    void (async () => {
      let path: string;
      try {
        path = await terminalPrepareScript(text, extension);
      } catch (caught) {
        setError(messageOf(caught));
        return;
      }
      if (match) {
        runPrepared(match, path, extension);
        return;
      }
      const shell = shellForExtension(extension, settings.defaultShell);
      const tab = await openTab(shell, cwd, false);
      if (!tab) {
        return;
      }
      // PowerShell is slow to show a prompt; writing earlier drops the script.
      await waitForTerminalOutput(tab.id, shell === "cmd" ? 1500 : 4000);
      await sleep(LINE_DELAY_MS);
      runPrepared(tab, path, extension);
    })();
  }

  const preferredShell: ShellKind = shells.some((shell) => shell.id === settings.defaultShell) ? settings.defaultShell : newShell;

  function renderTab(tab: Tab, inSplit: boolean) {
    return (
      <div
        id={`terminal-tab-${tab.id}`}
        key={tab.id}
        role="tab"
        aria-selected={tab.id === activeId}
        className={cn(
          "group relative flex h-8 w-28 min-w-20 shrink items-center gap-1 rounded-t-lg border border-b-0 pr-1.5 pl-2.5 text-xs transition-colors",
          tab.id === activeId
            ? "z-10 border-zinc-700 bg-zinc-950 text-zinc-100"
            : cn(
                "border-transparent hover:bg-zinc-800/50 hover:text-zinc-200",
                "after:absolute after:top-2 after:right-0 after:h-4 after:w-px after:bg-zinc-700 hover:after:opacity-0",
                visiblePanes.includes(tab.id) ? "text-zinc-200" : "text-zinc-400",
              ),
        )}
      >
        {renamingId === tab.id ? (
          <input
            id={`terminal-tab-${tab.id}-rename`}
            className="h-6 w-32 rounded border border-zinc-700 bg-zinc-950 px-1 text-xs text-zinc-100"
            defaultValue={tab.title}
            autoFocus
            onBlur={(event) => {
              const title = event.target.value.trim() || tab.title;
              setTabs((list) => list.map((item) => (item.id === tab.id ? { ...item, title } : item)));
              setRenamingId(null);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.currentTarget.blur();
              } else if (event.key === "Escape") {
                setRenamingId(null);
              }
            }}
          />
        ) : (
          <button
            id={`terminal-tab-${tab.id}-select`}
            type="button"
            className={cn("flex h-7 min-w-0 flex-1 items-center gap-1.5", tab.exited && "text-zinc-500 line-through")}
            title={`${tab.title} - ${tab.cwd}\nDouble-click to rename. Right-click to split it beside the current terminal.`}
            onClick={() => setLayout((current) => showTab(current, tab.id))}
            onContextMenu={(event) => {
              event.preventDefault();
              setLayout((current) => {
                const anchor = activeGroupOf(current)?.panes[current.focus];
                return anchor ? splitWith(current, anchor, tab.id) : showTab(current, tab.id);
              });
            }}
            onDoubleClick={() => setRenamingId(tab.id)}
          >
            {tab.admin ? (
              <Shield id={`terminal-tab-${tab.id}-admin`} className="size-3.5 shrink-0 text-amber-400" aria-hidden="true" />
            ) : tab.shell !== "cmd" ? (
              <SquareChevronRight id={`terminal-tab-${tab.id}-icon`} className="size-3.5 shrink-0 text-sky-400" aria-hidden="true" />
            ) : (
              <SquareTerminal id={`terminal-tab-${tab.id}-icon`} className="size-3.5 shrink-0" aria-hidden="true" />
            )}
            <span id={`terminal-tab-${tab.id}-title`} className="truncate">
              {tab.title}
            </span>
          </button>
        )}
        {inSplit ? null : (
          <button
            id={`terminal-tab-${tab.id}-split`}
            type="button"
            aria-label={`Split ${tab.title}`}
            title="Open a new terminal beside this one"
            className={cn(
              "shrink-0 rounded-full p-1 text-zinc-500 opacity-0 transition-opacity group-hover:opacity-100 hover:bg-zinc-700 hover:text-zinc-100 focus-visible:opacity-100",
              tab.id === activeId && "opacity-100",
            )}
            onClick={() => splitTab(tab.id)}
          >
            <SquareSplitHorizontal id={`terminal-tab-${tab.id}-split-icon`} className="size-3" aria-hidden="true" />
          </button>
        )}
        <button
          id={`terminal-tab-${tab.id}-close`}
          type="button"
          aria-label={`Close ${tab.title}`}
          className="shrink-0 rounded-full p-1 text-zinc-500 hover:bg-zinc-700 hover:text-zinc-100"
          onClick={() => closeTab(tab.id)}
        >
          <X id={`terminal-tab-${tab.id}-close-icon`} className="size-3" aria-hidden="true" />
        </button>
      </div>
    );
  }

  return (
    <section id="terminal-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header
        id="terminal-tabs-bar"
        className="relative flex items-end gap-1 bg-black/25 px-2 [&_button]:text-[11px] after:absolute after:inset-x-0 after:bottom-0 after:h-px after:bg-zinc-700"
      >
        <nav id="terminal-tabs" role="tablist" aria-label="Terminals" className="flex min-w-0 items-end gap-px overflow-x-auto pt-2">
          {layout.groups.map((group) => {
            const groupTabs = group.panes.flatMap((id) => tabsById.get(id) ?? []);
            if (groupTabs.length < 2) {
              return groupTabs.map((tab) => renderTab(tab, false));
            }
            const stacked = group.direction === "column";
            return (
              <div
                id={`terminal-${group.id}`}
                key={group.id}
                role="group"
                aria-label={`Split: ${groupTabs.map((tab) => tab.title).join(" and ")}`}
                className={cn(
                  "relative flex shrink-0 items-end gap-px",
                  "before:absolute before:inset-x-1 before:-top-1.5 before:h-[3px] before:rounded-full",
                  group.id === layout.active ? "before:bg-sky-500" : "before:bg-sky-500/40",
                )}
              >
                {groupTabs.map((tab) => renderTab(tab, true))}
                <div id={`terminal-${group.id}-actions`} className="flex h-8 items-center gap-0.5 px-1">
                  <button
                    id={`terminal-${group.id}-split-out`}
                    type="button"
                    aria-label="Split out terminals"
                    title="Split out terminals into separate tabs"
                    className="rounded-full p-1 text-zinc-500 hover:bg-zinc-700 hover:text-zinc-100"
                    onClick={() => setLayout((current) => splitOut(current, group.id))}
                  >
                    <Ungroup id={`terminal-${group.id}-split-out-icon`} className="size-3.5" aria-hidden="true" />
                  </button>
                  <button
                    id={`terminal-${group.id}-direction`}
                    type="button"
                    aria-label={stacked ? "Place panes side by side" : "Stack panes"}
                    title={stacked ? "Place panes side by side" : "Stack panes top and bottom"}
                    className="rounded-full p-1 text-zinc-500 hover:bg-zinc-700 hover:text-zinc-100"
                    onClick={() =>
                      setLayout((current) => updateGroup(current, group.id, { direction: stacked ? "row" : "column" }))
                    }
                  >
                    {stacked ? (
                      <Columns2 id={`terminal-${group.id}-direction-icon`} className="size-3.5" aria-hidden="true" />
                    ) : (
                      <Rows2 id={`terminal-${group.id}-direction-icon`} className="size-3.5" aria-hidden="true" />
                    )}
                  </button>
                  <button
                    id={`terminal-${group.id}-close`}
                    type="button"
                    aria-label="Close both terminals"
                    title="Close both terminals"
                    className="rounded-full p-1 text-zinc-500 hover:bg-zinc-700 hover:text-zinc-100"
                    onClick={() => groupTabs.forEach((tab) => closeTab(tab.id))}
                  >
                    <X id={`terminal-${group.id}-close-icon`} className="size-3.5" aria-hidden="true" />
                  </button>
                </div>
              </div>
            );
          })}
        </nav>
        <div id="terminal-new" className="flex h-8 shrink-0 items-center">
          <button
            id="terminal-new-tab"
            type="button"
            aria-label="New tab"
            title="New tab"
            className="flex size-7 items-center justify-center rounded-md text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100"
            onClick={() => void openTab(preferredShell, cwd, false)}
          >
            <Plus id="terminal-new-tab-icon" className="size-4" aria-hidden="true" />
          </button>
          <div id="terminal-new-shell-menu-wrap" ref={shellMenuRef} className="relative">
            <button
              id="terminal-new-shell"
              type="button"
              aria-label="Choose a shell"
              aria-haspopup="menu"
              aria-expanded={shellMenuOpen}
              title="Open Command Prompt, PowerShell, or another shell"
              className="flex size-7 items-center justify-center rounded-md text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100"
              onClick={() => setShellMenuOpen((open) => !open)}
            >
              <ChevronDown id="terminal-new-shell-icon" className="size-3.5" aria-hidden="true" />
            </button>
            {shellMenuOpen ? (
              <div
                id="terminal-new-shell-menu"
                role="menu"
                aria-label="Shells"
                className="absolute left-0 top-full z-20 mt-1 min-w-44 rounded-md border border-zinc-700 bg-zinc-900 py-1 shadow-lg"
              >
                {shells.map((shell) => (
                  <button
                    id={`terminal-new-shell-${shell.id}`}
                    key={shell.id}
                    type="button"
                    role="menuitem"
                    className="flex w-full items-center px-3 py-1.5 text-left text-xs text-zinc-100 hover:bg-zinc-800"
                    onClick={() => {
                      setShellMenuOpen(false);
                      void openTab(shell.id, cwd, false);
                    }}
                  >
                    {shell.label}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        </div>
        <button
          id="terminal-restart-admin"
          type="button"
          disabled={restartingAdmin}
          aria-label="Restart as admin"
          title="Restart terminals as administrator. If this app is not elevated, Windows opens a separate elevated console after UAC."
          className="mb-0.5 ml-auto flex h-7 shrink-0 items-center gap-1 rounded-md px-2 text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100 disabled:cursor-not-allowed disabled:opacity-40"
          onClick={() => void restartAsAdmin()}
        >
          <Shield id="terminal-restart-admin-icon" className="size-3.5 text-amber-400" aria-hidden="true" />
          Restart as admin
        </button>
      </header>

      <div id="terminal-toolbar" className="flex flex-wrap items-center gap-1 border-b border-zinc-800 px-2 py-1 [&_button]:text-[11px] [&_label]:text-[11px]">
        <Button
          id="terminal-new-cwd"
          variant="ghost"
          size="xs"
          title={cwd ? `New tabs start in ${cwd}. Right-click to reset.` : "Choose the starting folder for new tabs"}
          onClick={() => void chooseCwd()}
          onContextMenu={(event) => {
            event.preventDefault();
            setCwd(null);
          }}
        >
          <FolderOpen id="terminal-new-cwd-icon" className="size-3.5" aria-hidden="true" />
          <span id="terminal-new-cwd-label" className="max-w-28 truncate">
            {cwd ? baseName(cwd) : "Home"}
          </span>
        </Button>
        <Button
          id="terminal-copy-last"
          variant="ghost"
          size="xs"
          disabled={!current}
          title="Copy what the last command printed"
          onClick={() =>
            void currentView()?.copyLastOutput().then((copied) => {
              if (!copied) {
                flash("Couldn't find the last command's output.");
              }
            })
          }
        >
          <ClipboardCopy id="terminal-copy-last-icon" className="size-3.5" aria-hidden="true" />
          Copy last output
        </Button>
        <Button id="terminal-copy-all" variant="ghost" size="xs" disabled={!current} onClick={() => void currentView()?.copyAll()}>
          <Copy id="terminal-copy-all-icon" className="size-3.5" aria-hidden="true" />
          Copy all
        </Button>
        <Button id="terminal-clear" variant="ghost" size="xs" disabled={!current} onClick={() => currentView()?.clear()}>
          <Eraser id="terminal-clear-icon" className="size-3.5" aria-hidden="true" />
          Clear
        </Button>
        <span id="terminal-toolbar-divider" className="mx-1 h-4 w-px bg-zinc-800" />
        <Button id="terminal-zoom-out" variant="ghost" size="xs" aria-label="Smaller text" title="Smaller text (Ctrl+-)" onClick={() => zoom(-1)}>
          <Minus id="terminal-zoom-out-icon" className="size-3.5" aria-hidden="true" />
        </Button>
        <span id="terminal-font-size" className="w-8 text-center text-xs text-zinc-400">
          {settings.fontSize}px
        </span>
        <Button id="terminal-zoom-in" variant="ghost" size="xs" aria-label="Larger text" title="Larger text (Ctrl+=)" onClick={() => zoom(1)}>
          <Plus id="terminal-zoom-in-icon" className="size-3.5" aria-hidden="true" />
        </Button>
        <span id="terminal-toolbar-divider-2" className="mx-1 h-4 w-px bg-zinc-800" />
        <label id="terminal-confirm-paste-label" className="ml-2 flex items-center gap-1.5 text-xs text-zinc-300">
          <input
            id="terminal-confirm-paste"
            type="checkbox"
            checked={settings.confirmMultilinePaste}
            onChange={(event) => void updateSettings({ confirmMultilinePaste: event.target.checked })}
          />
          Review multi-line paste
        </label>
        <div id="terminal-toolbar-end" className="ml-auto flex items-center gap-1">
          {notice ? (
            <span id="terminal-notice" className="text-xs text-emerald-400">
              {notice}
            </span>
          ) : null}
          <Button
            id="terminal-scripts-toggle"
            variant={settings.showScripts ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={settings.showScripts}
            title={settings.showScripts ? "Hide saved scripts" : "Show saved scripts"}
            onClick={() => void updateSettings({ showScripts: !settings.showScripts })}
          >
            <ScrollText id="terminal-scripts-toggle-icon" className="size-3.5" aria-hidden="true" />
            Scripts
          </Button>
        </div>
      </div>
      {error ? (
        <p id="terminal-error" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      <div id="terminal-body" className="flex min-h-0 flex-1">
        <div
          id="terminal-views"
          className={cn(
            "relative flex min-h-0 min-w-0 flex-1 overflow-hidden",
            split && splitDirection === "row" ? "flex-row" : "flex-col",
          )}
        >
          {tabs.map((tab) => {
            const pane = visiblePanes.indexOf(tab.id);
            return (
              <TerminalView
                key={tab.id}
                ref={(handle) => {
                  if (handle) {
                    views.current.set(tab.id, handle);
                  }
                }}
                session={tab}
                visible={active && pane >= 0}
                active={active && tab.id === activeId}
                highlighted={split && tab.id === activeId}
                dropHint={dragOverId === tab.id}
                style={split && pane >= 0 ? { order: pane * 2, flex: `${pane === 0 ? splitRatio : 1 - splitRatio} 1 0%` } : undefined}
                settings={settings}
                onFocus={() =>
                  setLayout((current) => (activeGroupOf(current)?.panes.includes(tab.id) ? showTab(current, tab.id) : current))
                }
                onPaste={(text) => handlePaste(tab, text)}
                onExit={() => setTabs((list) => list.map((item) => (item.id === tab.id ? { ...item, exited: true } : item)))}
                onZoom={zoom}
                onCopied={flash}
              />
            );
          })}
          {split ? (
            <div
              id="terminal-split-divider"
              role="separator"
              tabIndex={0}
              aria-label="Resize terminal panes"
              aria-orientation={splitDirection === "row" ? "vertical" : "horizontal"}
              aria-valuemin={MIN_SPLIT * 100}
              aria-valuemax={MAX_SPLIT * 100}
              aria-valuenow={Math.round(splitRatio * 100)}
              title="Drag to resize. Double-click to make the panes equal."
              style={{ order: 1 }}
              className={cn(
                "shrink-0 touch-none bg-zinc-800 transition-colors hover:bg-sky-600 focus-visible:bg-sky-600 focus-visible:outline-none",
                splitDirection === "row" ? "w-1 cursor-col-resize" : "h-1 cursor-row-resize",
              )}
              onPointerDown={startResize}
              onPointerMove={resize}
              onPointerUp={stopResize}
              onPointerCancel={stopResize}
              onDoubleClick={() => setSplitRatio(0.5)}
              onKeyDown={resizeWithKeys}
            />
          ) : null}
          {tabs.length === 0 ? (
            <div id="terminal-empty" className="flex flex-1 flex-col items-center justify-center gap-3 text-sm text-zinc-500">
              <p id="terminal-empty-copy">No terminals are open.</p>
              <Button id="terminal-empty-new" variant="primary" onClick={() => void openTab(preferredShell, cwd, false)}>
                <Plus id="terminal-empty-new-icon" className="size-3.5" aria-hidden="true" />
                New terminal
              </Button>
            </div>
          ) : null}
        </div>
        {settings.showScripts ? (
          <ScriptsPanel scripts={settings.scripts} onSave={saveScripts} onRun={runScript} />
        ) : null}
      </div>
      {paste && pasteTab ? (
        <PasteDialog
          text={paste.text}
          shell={pasteTab.shell}
          onCancel={() => {
            setPaste(null);
            views.current.get(pasteTab.id)?.focus();
          }}
          onRun={(text, mode) => {
            setPaste(null);
            void sendPaste(pasteTab, text, mode);
          }}
        />
      ) : null}
    </section>
  );
}
