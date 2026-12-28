import { getCurrentWindow } from "@tauri-apps/api/window";
import { AppWindow, Eye, EyeOff, Home, Lock, Minimize, Minus, PanelLeftClose, PanelLeftOpen, Pause, Pin, Play, Settings, Square, Unlock, X } from "lucide-react";
import type { MouseEvent } from "react";
import { Button } from "./Button";

type ToolbarProps = {
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  hiddenCount: number;
  showHidden: boolean;
  onToggleHidden: () => void;
  labels: boolean;
  enabled: boolean;
  pinned: boolean;
  canLock: boolean;
  onToggleExpansion: () => void;
  onUnlock: () => void;
  onTogglePin: () => void;
  onNewWindow: () => void;
  onClose: () => void;
  onLock: () => void;
  onSettings: () => void;
  onMaximize: () => void;
  onMinimize: () => void;
  maximized: boolean;
  goToHomePage: () => void;
};

function onToolbarMouseDown(event: MouseEvent<HTMLElement>) {
  if (event.button !== 0) {
    return;
  }
  const target = event.target;
  if (!(target instanceof Element) || target.closest("button, a, input, textarea, select, [role='menu']")) {
    return;
  }
  event.preventDefault();
  void getCurrentWindow().startDragging();
}

export function Toolbar({ sidebarCollapsed, onToggleSidebar, hiddenCount, showHidden, onToggleHidden, labels, enabled, pinned, canLock, onToggleExpansion, onUnlock, onTogglePin, onNewWindow, onClose, onLock, onSettings, onMaximize, onMinimize, maximized, goToHomePage }: ToolbarProps) {
  const SidebarIcon = sidebarCollapsed ? PanelLeftOpen : PanelLeftClose;
  const sidebarLabel = sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar";
  const VisibilityIcon = showHidden ? EyeOff : Eye;
  const hiddenLabel = `${showHidden ? "Hide" : "Show"} Hidden (${hiddenCount})`;

  return (
    <header
      id="app-toolbar"
      className="grid h-12 shrink-0 cursor-default grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 border-b border-zinc-800 bg-zinc-900 px-3 select-none"
      onMouseDown={onToolbarMouseDown}
    >
      <div id="toolbar-left" className="flex min-w-0 items-center justify-start gap-2">
        <Button
          id="toolbar-sidebar-toggle"
          variant="ghost"
          size="sm"
          aria-expanded={!sidebarCollapsed}
          aria-controls="app-sidebar"
          aria-label={sidebarLabel}
          title={sidebarLabel}
          onClick={onToggleSidebar}
        >
          <SidebarIcon id="toolbar-sidebar-toggle-icon" className="size-4" aria-hidden="true" />
        </Button>
        {hiddenCount > 0 && (
          <Button
            id="toolbar-hidden-toggle"
            variant={showHidden ? "secondary" : "ghost"}
            size="sm"
            aria-pressed={showHidden}
            aria-controls="app-menu"
            aria-label={hiddenLabel}
            title={hiddenLabel}
            onClick={onToggleHidden}
          >
            <VisibilityIcon id="toolbar-hidden-icon" className="size-4" aria-hidden="true" />
            <span id="toolbar-hidden-label" className="whitespace-nowrap">{labels ? hiddenLabel : hiddenCount}</span>
          </Button>
        )}
      </div>

      <div id="toolbar-center" className="flex items-center justify-center gap-2">
        <Button id="toolbar-launcher" variant="ghost" size="sm" title="Open the launcher" onClick={() => void goToHomePage()}>
          <Home id="toolbar-launcher-icon" className="size-4" aria-hidden="true" />
        </Button>
        <Button
          id="toolbar-expansion"
          variant={enabled ? "secondary" : "outline"}
          size="sm"
          title={enabled ? "Pause expansion" : "Resume expansion"}
          aria-pressed={enabled}
          onClick={onToggleExpansion}
        >
          {enabled ? (
            <Pause id="toolbar-expansion-icon" className="size-4" aria-hidden="true" />
          ) : (
            <Play id="toolbar-expansion-icon" className="size-4" aria-hidden="true" />
          )}
          {labels ? <span id="toolbar-expansion-label">{enabled ? "Pause" : "Resume"}</span> : null}
        </Button>

        {canLock ? (
          <Button id="toolbar-lock" variant="ghost" size="sm" title="Unlock the vault" onClick={onLock}>  
            <Unlock id="toolbar-unlock-icon" className="size-4 text-emerald-400" aria-hidden="true" />
            {labels ? <span id="toolbar-unlock-label" className="text-emerald-400">Lock Vault</span> : null}
          </Button>
        ) : (
          <Button id="toolbar-lock" variant="ghost" size="sm" title="Lock the vault" onClick={onUnlock}>
            <Lock id="toolbar-lock-icon" className="size-4 text-red-400" aria-hidden="true" />
            {labels ? <span id="toolbar-lock-label" className="text-zinc-100">Unlock Vault</span> : null}
          </Button>
        )}
    
        <Button id="toolbar-settings" variant="ghost" size="sm" title="Settings" onClick={onSettings}>
          <Settings id="toolbar-settings-icon" className="size-4" aria-hidden="true" />
          {labels ? <span id="toolbar-settings-label">Settings</span> : null}
        </Button>

      </div>

      <div id="toolbar-right" className="flex min-w-0 items-center justify-end gap-2">
        {import.meta.env.DEV ? (
          <div id="tab-strip-dev-mode" className="flex shrink-0 items-center pr-2">
            <span
              id="tab-strip-dev-mode-chip"
              className="rounded-full bg-amber-500/20 px-2 py-0.5 text-[10px] font-semibold tracking-wide text-amber-300"
            >
              DEV MODE
            </span>
          </div>
        ) : null}

        <Button id="toolbar-new-window" variant="ghost" size="sm" title="Open a new window" onClick={onNewWindow}>
          <AppWindow id="toolbar-new-window-icon" className="size-4" aria-hidden="true" />
        </Button>

        <Button
          id="toolbar-pin"
          variant={pinned ? "outline" : "ghost"}
          size="sm"
          className={pinned ? "border-violet-500 bg-violet-950 text-violet-100 hover:bg-violet-900" : undefined}
          title={pinned ? "Stop keeping this window on top" : "Keep this window on top"}
          aria-pressed={pinned}
          onClick={onTogglePin}
        >
          <Pin id="toolbar-pin-icon" className={pinned ? "size-4 text-violet-300" : "size-4"} aria-hidden="true" />
        </Button>

        <Button id="toolbar-minimize" variant="ghost" size="sm" title="Minimize" onClick={onMinimize}>
          <Minus id="toolbar-minimize-icon" className="size-4" aria-hidden="true" />
        </Button>

        <Button id="toolbar-maximize" variant="ghost" size="sm" title={maximized ? "Unmaximize" : "Maximize"} onClick={onMaximize}>
          {maximized ? (
            <Minimize id="toolbar-maximize-icon-unmaximized" className="size-4" aria-hidden="true" />
          ) : (
            <Square id="toolbar-maximize-icon-maximized" className="size-4" aria-hidden="true" />
          )}
        </Button>

        <Button id="toolbar-close" variant="ghost" size="sm" title="Close" onClick={onClose}>
          <X id="toolbar-close-icon" className="size-4" aria-hidden="true" />
        </Button>
      </div>
    </header>
  );
}
