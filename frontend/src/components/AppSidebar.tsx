import { Eye, EyeOff, Lock, Network, PanelLeftClose, PanelLeftOpen, Unlock } from "lucide-react";
import { useCallback, useState, type MouseEvent } from "react";
import { patchAppSettings } from "../lib/app-client";
import { cn } from "../lib/cn";
import { publishHiddenModules, useHiddenModules } from "../lib/hidden-modules";
import { messageOf } from "../lib/message";
import { SidebarContextMenu, type SidebarTarget } from "./SidebarContextMenu";
import { TOOL_ICONS } from "../lib/tool-icons";
import { TOOLS, type ToolId } from "../lib/tools";
import { useLockMinutes } from "../lib/use-lock-minutes";
import { useResizableWidth } from "../lib/use-resizable-width";
import { CheckMegaRunning } from "./Actions/CheckMegaRunning";
import { ColorPickerAction } from "./Actions/ColorPicker.action";
import { RestartExplorer } from "./Actions/RestartExplorer.action";
import { ScreenRulerAction } from "./Actions/ScreenRuler.action";
import { StayAwake } from "./Actions/StayAwake.action";

const NETWORK_MENU = { id: "network", label: "Network", lockable: false } as const;
type SidebarEntry = (typeof TOOLS)[number] | typeof NETWORK_MENU;

const NETWORK_IDS: ToolId[] = ["network-explorer", "network-firewall", "network-devices"];
const MENU_CHILDREN: Partial<Record<SidebarEntry["id"], readonly ToolId[]>> = {
  expansion: ["misspell", "date", "ascii"],
  network: NETWORK_IDS,
};

const CHILD_IDS = new Set<ToolId>(Object.values(MENU_CHILDREN).flat());

const SIDEBAR_WIDTH_KEY = "ce-desktop-tools.sidebar-width";
const SIDEBAR_COLLAPSED_KEY = "ce-desktop-tools.sidebar-collapsed";
const DEFAULT_WIDTH = 224;
const MIN_WIDTH = 160;
const MAX_WIDTH = 480;
const COLLAPSED_WIDTH = 48;

const TOP_LEVEL_TOOLS = TOOLS.filter((entry) => entry.id !== "home" && !CHILD_IDS.has(entry.id));
const EXPANSION_TOOL = TOP_LEVEL_TOOLS.find((entry) => entry.id === "expansion")!;
const OTHER_TOOLS = [...TOP_LEVEL_TOOLS.filter((entry) => entry.id !== "expansion"), NETWORK_MENU].sort((a, b) =>
  a.label.localeCompare(b.label, undefined, { sensitivity: "base" }),
);

type AppSidebarProps = {
  tool: ToolId;
  locked: boolean;
  lockSeconds: number | null;
  onSelect: (id: ToolId) => void;
};

type MenuEntryProps = {
  entry: SidebarEntry;
  tool: ToolId;
  locked: boolean;
  lockMinutes: number | null;
  hidden: ReadonlySet<string>;
  reveal: boolean;
  onMenu: (event: MouseEvent<HTMLButtonElement>, entry: SidebarEntry) => void;
  collapsed: boolean;
  onSelect: (id: ToolId) => void;
};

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

function MenuEntry({ entry, tool, locked, lockMinutes, hidden, reveal, onMenu, collapsed, onSelect }: MenuEntryProps) {
  const selected = tool === entry.id;
  const Icon = entry.id === "network" ? Network : TOOL_ICONS[entry.id];
  const childIds = MENU_CHILDREN[entry.id];
  const children = childIds ? TOOLS.filter(({ id }) => childIds.includes(id) && (reveal || !hidden.has(id))) : [];
  const open = children.length > 0 && (selected || children.some(({ id }) => id === tool || hidden.has(id)));
  const target = entry.id === "network" ? (children.find(({ id }) => !hidden.has(id)) ?? children[0]).id : entry.id;
  const isHidden = entry.id === "network" ? NETWORK_IDS.every((id) => hidden.has(id)) : hidden.has(entry.id);
  const EntryIcon = isHidden ? EyeOff : Icon;
  const title = isHidden ? `${entry.label} (hidden)` : collapsed ? entry.label : undefined;

  return (
    <div id={`app-menu-${entry.id}-group`} className="flex flex-col gap-0.5">
      <button
        id={`app-menu-${entry.id}`}
        type="button"
        aria-current={selected ? "page" : undefined}
        aria-expanded={children.length > 0 ? open : undefined}
        aria-label={title}
        title={title}
        onContextMenu={(event) => onMenu(event, entry)}
        onClick={() => onSelect(target)}
        className={cn(
          "relative flex w-full items-center gap-2 rounded-md py-1 text-left text-xs",
          isHidden && "italic opacity-70",
          collapsed ? "justify-center px-0 py-1.5" : "px-2.5",
          selected
            ? "bg-zinc-800 font-medium text-zinc-100"
            : open
              ? "text-zinc-100 hover:bg-zinc-800"
              : "text-zinc-300 hover:bg-zinc-800",
        )}
      >
        <EntryIcon id={`app-menu-${entry.id}-icon`} className="size-4 shrink-0" aria-hidden="true" />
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
      {open ? (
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
            const label = entry.id === "network" ? child.label.replace(/^Network - /, "") : child.label;
            const childHidden = hidden.has(child.id);
            const ChildIcon = childHidden ? EyeOff : TOOL_ICONS[child.id];
            const childTitle = childHidden ? `${label} (hidden)` : collapsed ? label : undefined;
            return (
              <button
                id={`app-menu-${child.id}`}
                key={child.id}
                type="button"
                aria-current={childSelected ? "page" : undefined}
                aria-label={childTitle}
                title={childTitle}
                onContextMenu={(event) => onMenu(event, child)}
                onClick={() => onSelect(child.id)}
                className={cn(
                  "flex w-full items-center gap-2 rounded-md py-1 text-left text-xs",
                  childHidden && "italic opacity-70",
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
                    {label}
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
  const hiddenCount = TOOLS.filter(({ id }) => id !== "home" && hidden.has(id)).length;
  const [showHidden, setShowHidden] = useState(false);
  const reveal = showHidden && hiddenCount > 0;
  const VisibilityIcon = reveal ? EyeOff : Eye;
  const toggleLabel = `${reveal ? "Hide" : "Show"} Hidden (${hiddenCount})`;
  const showExpansion = reveal || !hidden.has(EXPANSION_TOOL.id);
  const otherTools = OTHER_TOOLS.filter(({ id }) =>
    reveal || (id === "network" ? NETWORK_IDS.some((child) => !hidden.has(child)) : !hidden.has(id)),
  );
  const [menu, setMenu] = useState<SidebarTarget | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const menuHidden = menu?.ids.every((id) => hidden.has(id)) ?? false;

  function openMenu(event: MouseEvent<HTMLButtonElement>, entry: SidebarEntry) {
    event.preventDefault();
    if (saving) return;
    setMenu({
      ids: entry.id === "network" ? NETWORK_IDS : [entry.id],
      label: entry.label,
      trigger: event.currentTarget,
      x: event.clientX,
      y: event.clientY,
    });
  }

  async function toggleVisibility() {
    if (!menu || saving) return;
    const next = new Set(hidden);
    for (const id of menu.ids) {
      if (menuHidden) next.delete(id);
      else next.add(id);
    }
    closeMenu();
    menu.trigger.focus({ preventScroll: true });
    setSaving(true);
    setError(null);
    try {
      await patchAppSettings({ hiddenModules: [...next] });
      publishHiddenModules([...next]);
      if (!TOOLS.some(({ id }) => id !== "home" && next.has(id))) setShowHidden(false);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setSaving(false);
    }
  }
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
                reveal={reveal}
                onMenu={openMenu}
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
                reveal={reveal}
                onMenu={openMenu}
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
          {hiddenCount > 0 && (
            <button
              id="app-sidebar-hidden-toggle"
              type="button"
              aria-pressed={reveal}
              aria-controls="app-menu"
              aria-label={toggleLabel}
              title={toggleLabel}
              onClick={() => setShowHidden(!reveal)}
              className={cn(
                "flex items-center rounded-md py-1 text-xs text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100",
                collapsed ? "justify-center gap-0.5" : "gap-2 px-2.5",
              )}
            >
              <VisibilityIcon id="app-sidebar-hidden-icon" className="size-4 shrink-0" aria-hidden="true" />
              {collapsed ? hiddenCount : toggleLabel}
            </button>
          )}
          {error && (
            <button id="sidebar-save-failure" type="button" title={error} onClick={() => setError(null)}
              className="break-words text-xs text-red-400">
              <span id="sidebar-save-alert" role="alert">{collapsed ? "!" : error}</span>
            </button>
          )}
        </div>
      </aside>
      {menu && (
        <SidebarContextMenu target={menu} hidden={menuHidden} onToggle={toggleVisibility} onClose={closeMenu} />
      )}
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
