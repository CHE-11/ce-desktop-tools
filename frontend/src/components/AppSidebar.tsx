import { Lock, PanelLeftClose, PanelLeftOpen, Unlock } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { cn } from "../lib/cn";
import { useHiddenModules } from "../lib/hidden-modules";
import { TOOL_ICONS } from "../lib/tool-icons";
import { TOOLS, type ToolId } from "../lib/tools";
import { useResizableWidth } from "../lib/use-resizable-width";
import { CheckMegaRunning } from "./Actions/CheckMegaRunning";
import { ColorPickerAction } from "./Actions/ColorPicker.action";
import { RestartExplorer } from "./Actions/RestartExplorer.action";
import { ScreenRulerAction } from "./Actions/ScreenRuler.action";
import { StayAwake } from "./Actions/StayAwake.action";

const MENU_CHILDREN = {
  expansion: ["misspell", "date", "ascii"],
} as const satisfies Partial<Record<ToolId, readonly ToolId[]>>;

const CHILD_IDS = new Set<ToolId>(Object.values(MENU_CHILDREN).flat());

function childrenOf(parent: ToolId) {
  return MENU_CHILDREN[parent as keyof typeof MENU_CHILDREN] ?? [];
}

function groupOpen(parent: ToolId, current: ToolId, hidden: ReadonlySet<string>) {
  const children = childrenOf(parent).filter((id) => !hidden.has(id));
  return children.length > 0 && (current === parent || (children as readonly ToolId[]).includes(current));
}

const SIDEBAR_WIDTH_KEY = "ce-desktop-tools.sidebar-width";
const SIDEBAR_COLLAPSED_KEY = "ce-desktop-tools.sidebar-collapsed";
const DEFAULT_WIDTH = 224;
const MIN_WIDTH = 160;
const MAX_WIDTH = 480;
const COLLAPSED_WIDTH = 48;

const TOP_LEVEL_TOOLS = TOOLS.filter((entry) => entry.id !== "home" && !CHILD_IDS.has(entry.id));
const EXPANSION_TOOL = TOP_LEVEL_TOOLS.find((entry) => entry.id === "expansion")!;
const OTHER_TOOLS = TOP_LEVEL_TOOLS.filter((entry) => entry.id !== "expansion").sort((a, b) =>
  a.label.localeCompare(b.label, undefined, { sensitivity: "base" }),
);

type AppSidebarProps = {
  tool: ToolId;
  locked: boolean;
  lockSeconds: number | null;
  onSelect: (id: ToolId) => void;
};

type MenuEntryProps = {
  entry: (typeof TOOLS)[number];
  tool: ToolId;
  locked: boolean;
  lockMinutes: number | null;
  hidden: ReadonlySet<string>;
  collapsed: boolean;
  onSelect: (id: ToolId) => void;
};

function useLockMinutes(locked: boolean, lockSeconds: number | null) {
  const [minutes, setMinutes] = useState<number | null>(null);

  useEffect(() => {
    if (locked || lockSeconds == null) {
      setMinutes(null);
      return;
    }
    const endsAt = Date.now() + lockSeconds * 1000;
    const tick = () => {
      const left = endsAt - Date.now();
      setMinutes(left <= 0 ? 1 : Math.ceil(left / 60_000));
    };
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [locked, lockSeconds]);

  return minutes;
}

function readCollapsed() {
  try {
    return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "true";
  } catch {
    return false;
  }
}

function writeCollapsed(collapsed: boolean) {
  try {
    localStorage.setItem(SIDEBAR_COLLAPSED_KEY, String(collapsed));
  } catch {
    // The collapsed state still applies for this session.
  }
}

function MenuEntry({ entry, tool, locked, lockMinutes, hidden, collapsed, onSelect }: MenuEntryProps) {
  const selected = tool === entry.id;
  const Icon = TOOL_ICONS[entry.id];
  const open = groupOpen(entry.id, tool, hidden);
  const children = open
    ? TOOLS.filter((child) => (childrenOf(entry.id) as readonly ToolId[]).includes(child.id) && !hidden.has(child.id))
    : [];

  return (
    <div id={`app-menu-${entry.id}-group`} className="flex flex-col gap-0.5">
      <button
        id={`app-menu-${entry.id}`}
        type="button"
        aria-current={selected ? "page" : undefined}
        aria-expanded={childrenOf(entry.id).length > 0 ? open : undefined}
        aria-label={collapsed ? entry.label : undefined}
        title={collapsed ? entry.label : undefined}
        onClick={() => onSelect(entry.id)}
        className={cn(
          "relative flex w-full items-center gap-2 rounded-md py-1 text-left text-xs",
          collapsed ? "justify-center px-0 py-1.5" : "px-2.5",
          selected
            ? "bg-zinc-800 font-medium text-zinc-100"
            : open
              ? "text-zinc-100 hover:bg-zinc-800"
              : "text-zinc-300 hover:bg-zinc-800",
        )}
      >
        <Icon id={`app-menu-${entry.id}-icon`} className="size-4 shrink-0" aria-hidden="true" />
        {collapsed ? null : (
          <span id={`app-menu-${entry.id}-label`} className="min-w-0 flex-1 truncate">
            {entry.label}
          </span>
        )}
        {entry.lockable && collapsed ? (
          locked ? (
            <Lock
              id={`app-menu-${entry.id}-lock`}
              className="absolute top-0.5 right-1 size-2.5 text-amber-300"
              aria-label="Locked"
            />
          ) : null
        ) : entry.lockable ? (
          locked ? (
            <Lock
              id={`app-menu-${entry.id}-lock`}
              className="size-3.5 shrink-0 text-amber-300"
              aria-label="Locked"
            />
          ) : (
            <>
              {lockMinutes != null ? (
                <span
                  id={`app-menu-${entry.id}-lock-minutes`}
                  className="shrink-0 text-xs tabular-nums text-zinc-400"
                  title={`${lockMinutes} minutes until the vault locks`}
                >
                  {lockMinutes} min
                </span>
              ) : null}
              <Unlock
                id={`app-menu-${entry.id}-lock`}
                className="size-3.5 shrink-0 text-zinc-500"
                aria-label="Unlocked"
              />
            </>
          )
        ) : null}
      </button>
      {children.length > 0 ? (
        <div
          id={`app-menu-${entry.id}-children`}
          role="group"
          aria-label={`${entry.label} tools`}
          className={cn(
            "flex flex-col gap-0.5",
            collapsed ? "rounded-md bg-zinc-950/40 py-0.5" : "ml-4 border-l border-zinc-700 pl-1.5",
          )}
        >
          {children.map((child) => {
            const childSelected = tool === child.id;
            const ChildIcon = TOOL_ICONS[child.id];
            return (
              <button
                id={`app-menu-${child.id}`}
                key={child.id}
                type="button"
                aria-current={childSelected ? "page" : undefined}
                aria-label={collapsed ? child.label : undefined}
                title={collapsed ? child.label : undefined}
                onClick={() => onSelect(child.id)}
                className={cn(
                  "flex w-full items-center gap-2 rounded-md py-1 text-left text-xs",
                  collapsed ? "justify-center px-0" : "px-2.5",
                  childSelected
                    ? "bg-zinc-800 font-medium text-zinc-100"
                    : "text-zinc-300 hover:bg-zinc-800",
                )}
              >
                <ChildIcon
                  id={`app-menu-${child.id}-icon`}
                  className={cn("shrink-0", collapsed ? "size-3.5" : "size-4")}
                  aria-hidden="true"
                />
                {collapsed ? null : (
                  <span id={`app-menu-${child.id}-label`} className="min-w-0 flex-1 truncate">
                    {child.label}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

export function AppSidebar({ tool, locked, lockSeconds, onSelect }: AppSidebarProps) {
  const lockMinutes = useLockMinutes(locked, lockSeconds);
  const hiddenModules = useHiddenModules();
  const hidden = new Set(hiddenModules);
  const showExpansion = !hidden.has(EXPANSION_TOOL.id);
  const otherTools = OTHER_TOOLS.filter((entry) => !hidden.has(entry.id));
  const { width, handleProps } = useResizableWidth({
    storageKey: SIDEBAR_WIDTH_KEY,
    defaultWidth: DEFAULT_WIDTH,
    min: MIN_WIDTH,
    max: MAX_WIDTH,
  });
  const [collapsed, setCollapsed] = useState(readCollapsed);

  const toggleCollapsed = useCallback(() => {
    setCollapsed((cur) => {
      writeCollapsed(!cur);
      return !cur;
    });
  }, []);

  const ToggleIcon = collapsed ? PanelLeftOpen : PanelLeftClose;

  return (
    <div
      id="app-sidebar-shell"
      style={{ width: collapsed ? COLLAPSED_WIDTH : width }}
      className="relative z-10 flex shrink-0"
    >
      <aside id="app-sidebar" className="flex min-h-0 min-w-0 flex-1 flex-col justify-between border-r border-zinc-800 bg-zinc-900">
        <div id="app-sidebar-top" className="flex min-h-0 flex-col">
          <div
            id="app-sidebar-toggle-row"
            className={cn("flex shrink-0 px-2 pt-2", collapsed ? "justify-center" : "justify-end")}
          >
            <button
              id="app-sidebar-toggle"
              type="button"
              aria-expanded={!collapsed}
              aria-controls="app-sidebar"
              aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
              title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
              onClick={toggleCollapsed}
              className="flex size-7 items-center justify-center rounded-md text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
            >
              <ToggleIcon id="app-sidebar-toggle-icon" className="size-4" aria-hidden="true" />
            </button>
          </div>
          <nav
            id="app-menu"
            aria-label="Pages"
            className={cn("flex min-h-0 flex-col gap-0.5 overflow-y-auto pt-1", collapsed ? "px-1.5" : "px-2")}
          >
            {showExpansion ? (
              <MenuEntry
                entry={EXPANSION_TOOL}
                tool={tool}
                locked={locked}
                lockMinutes={lockMinutes}
                hidden={hidden}
                collapsed={collapsed}
                onSelect={onSelect}
              />
            ) : null}
            {showExpansion && otherTools.length > 0 ? (
              <div id="app-menu-divider" role="separator" className="my-1.5 border-t border-zinc-800" />
            ) : null}
            {otherTools.map((entry) => (
              <MenuEntry
                key={entry.id}
                entry={entry}
                tool={tool}
                locked={locked}
                lockMinutes={lockMinutes}
                hidden={hidden}
                collapsed={collapsed}
                onSelect={onSelect}
              />
            ))}
          </nav>
        </div>

        <div
          id="app-actions"
          aria-label="Actions"
          className={cn(
            "flex shrink-0 flex-col gap-2 border-t border-zinc-800 py-2",
            collapsed
              ? "px-1.5 [&_[id$=-error]]:hidden [&_[id$=-label]]:sr-only [&_button]:px-0"
              : "px-2",
          )}
        >
          <CheckMegaRunning />
          <StayAwake />
          <ColorPickerAction />
          <ScreenRulerAction />
          <RestartExplorer />
        </div>
      </aside>
      {collapsed ? null : (
        <div
          id="app-sidebar-resize"
          aria-label="Resize sidebar"
          {...handleProps}
          className="group absolute inset-y-0 -right-1.5 z-10 w-3 cursor-col-resize touch-none focus-visible:outline focus-visible:outline-sky-500"
        >
          <span
            id="app-sidebar-resize-grip"
            className="pointer-events-none absolute inset-y-0 left-1.5 w-px bg-transparent group-hover:bg-sky-500 group-focus-visible:bg-sky-500"
          />
        </div>
      )}
    </div>
  );
}
