import type { VirtualDesktopsEdge, VirtualDesktopsState } from "../../../../../types/virtual-desktops";
import { useSettingsSection } from "../../../lib/use-settings-section";
import { virtualDesktopsSave, virtualDesktopsState } from "../../../lib/virtual-desktops-client";
import { Button } from "../../Button";
import { HotkeyField } from "../../HotkeyField";
import { SETTING_RANGE, SETTING_SELECT, SettingGroup, SettingRow } from "../../SettingRow";
import { Switch } from "../../Switch";

const DEFAULT_PREVIOUS = "Ctrl+Shift+Win+Left";
const DEFAULT_NEXT = "Ctrl+Shift+Win+Right";
const SLIDER_DELAY = 300;

function settingsOf(state: VirtualDesktopsState) {
  return state.settings;
}

export function VirtualDesktops() {
  const { state, settings, error, update } = useSettingsSection({
    load: virtualDesktopsState,
    save: virtualDesktopsSave,
    settingsOf,
  });

  const off = !settings?.enabled;
  const scrollOff = off || (!settings?.taskbarScroll && !settings?.winScroll);
  const moveOff = off || !settings?.moveWindow;
  const dragOff = off || !settings?.dragMenu;
  const sideways = settings?.dragEdge === "top" || settings?.dragEdge === "bottom";
  const up = settings?.reverseScroll ? "next" : "previous";
  const down = settings?.reverseScroll ? "previous" : "next";

  return (
    <section id="virtual-desktops-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="virtual-desktops-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="virtual-desktops-header-row" className="flex items-start justify-between gap-3">
          <div id="virtual-desktops-heading" className="min-w-0">
            <h1 id="virtual-desktops-title" className="text-base font-semibold text-zinc-100">
              Virtual Desktops
            </h1>
            <p id="virtual-desktops-summary" className="mt-1 text-sm text-zinc-400">
              Scroll to switch desktops, and move windows between them with a shortcut or by dragging.
            </p>
          </div>
          <Button
            id="virtual-desktops-enabled"
            variant={settings?.enabled ? "primary" : "outline"}
            className="shrink-0"
            aria-pressed={settings?.enabled ?? false}
            disabled={!settings}
            onClick={() => update({ enabled: !settings?.enabled })}
          >
            {settings?.enabled ? "Virtual Desktops on" : "Virtual Desktops off"}
          </Button>
        </div>
      </header>
      <div id="virtual-desktops-body" className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-4 py-4">
        {error ? (
          <p id="virtual-desktops-error" className="text-sm text-red-400">
            {error}
          </p>
        ) : null}
        {state?.desktopCount === 1 ? (
          <p id="virtual-desktops-single-note" className="text-sm text-amber-300">
            You have one desktop, so there is nowhere to switch to yet. Press Ctrl+Win+D to add another.
          </p>
        ) : null}
        {settings ? (
          <>
            <SettingGroup id="virtual-desktops-scroll" title="Scroll to switch">
              <SettingRow
                id="virtual-desktops-taskbar-scroll"
                title="Mouse wheel on a taskbar"
                description={`Up goes to the ${up} desktop, down to the ${down} one. This replaces scrolling on the volume icon.`}
              >
                <Switch
                  id="virtual-desktops-taskbar-scroll-switch"
                  label="Switch desktops with the mouse wheel on a taskbar"
                  checked={settings.taskbarScroll}
                  disabled={off}
                  onChange={(taskbarScroll) => update({ taskbarScroll })}
                />
              </SettingRow>
              <SettingRow
                id="virtual-desktops-win-scroll"
                title="Win + mouse wheel anywhere"
                description={`Up goes to the ${up} desktop, down to the ${down} one.`}
              >
                <Switch
                  id="virtual-desktops-win-scroll-switch"
                  label="Switch desktops with Win and the mouse wheel"
                  checked={settings.winScroll}
                  disabled={off}
                  onChange={(winScroll) => update({ winScroll })}
                />
              </SettingRow>
              <SettingRow
                id="virtual-desktops-reverse"
                title="Reverse scroll"
                description="Swaps the direction of both wheel shortcuts."
              >
                <Switch
                  id="virtual-desktops-reverse-switch"
                  label="Reverse scroll"
                  checked={settings.reverseScroll}
                  disabled={scrollOff}
                  onChange={(reverseScroll) => update({ reverseScroll })}
                />
              </SettingRow>
            </SettingGroup>

            <SettingGroup id="virtual-desktops-move" title="Move the current window">
              <SettingRow
                id="virtual-desktops-move-enabled"
                title="Move windows with the keyboard"
                description="The window changes desktop and you stay on this one."
              >
                <Switch
                  id="virtual-desktops-move-switch"
                  label="Move windows with the keyboard"
                  checked={settings.moveWindow}
                  disabled={off}
                  onChange={(moveWindow) => update({ moveWindow })}
                />
              </SettingRow>
              <SettingRow id="virtual-desktops-move-previous" title="To the previous desktop" nested>
                <HotkeyField
                  id="virtual-desktops-move-previous-field"
                  value={settings.movePreviousHotkey}
                  disabled={moveOff}
                  className="min-w-44"
                  onChange={(movePreviousHotkey) => update({ movePreviousHotkey })}
                />
                <Button
                  id="virtual-desktops-move-previous-default"
                  variant="ghost"
                  size="sm"
                  disabled={moveOff || settings.movePreviousHotkey === DEFAULT_PREVIOUS}
                  onClick={() => update({ movePreviousHotkey: DEFAULT_PREVIOUS })}
                >
                  Use default
                </Button>
              </SettingRow>
              <SettingRow id="virtual-desktops-move-next" title="To the next desktop" nested>
                <HotkeyField
                  id="virtual-desktops-move-next-field"
                  value={settings.moveNextHotkey}
                  disabled={moveOff}
                  className="min-w-44"
                  onChange={(moveNextHotkey) => update({ moveNextHotkey })}
                />
                <Button
                  id="virtual-desktops-move-next-default"
                  variant="ghost"
                  size="sm"
                  disabled={moveOff || settings.moveNextHotkey === DEFAULT_NEXT}
                  onClick={() => update({ moveNextHotkey: DEFAULT_NEXT })}
                >
                  Use default
                </Button>
              </SettingRow>
            </SettingGroup>

            <SettingGroup id="virtual-desktops-drag" title="Drag to another desktop">
              <SettingRow
                id="virtual-desktops-drag-enabled"
                title="Show a menu of desktops while dragging a window"
                description="Hold the window at the spot below until the menu opens, then drop it on a desktop or on New desktop."
              >
                <Switch
                  id="virtual-desktops-drag-switch"
                  label="Show a menu of desktops while dragging a window"
                  checked={settings.dragMenu}
                  disabled={off}
                  onChange={(dragMenu) => update({ dragMenu })}
                />
              </SettingRow>
              <SettingRow
                id="virtual-desktops-drag-edge"
                title="Screen edge"
                description={
                  settings.dragEdge === "top"
                    ? "Windows opens its own snap menu at the top center, so pick a position away from the middle."
                    : undefined
                }
                nested
              >
                <select
                  id="virtual-desktops-drag-edge-select"
                  aria-label="Screen edge"
                  value={settings.dragEdge}
                  disabled={dragOff}
                  onChange={(event) => update({ dragEdge: event.target.value as VirtualDesktopsEdge })}
                  className={SETTING_SELECT}
                >
                  <option id="virtual-desktops-drag-edge-right" value="right">
                    Right
                  </option>
                  <option id="virtual-desktops-drag-edge-left" value="left">
                    Left
                  </option>
                  <option id="virtual-desktops-drag-edge-top" value="top">
                    Top
                  </option>
                  <option id="virtual-desktops-drag-edge-bottom" value="bottom">
                    Bottom
                  </option>
                </select>
              </SettingRow>
              <SettingRow
                id="virtual-desktops-drag-position"
                title="Position along the edge"
                description={sideways ? "0% is the left end, 100% is the right end." : "0% is the top, 100% is the bottom."}
                nested
              >
                <input
                  id="virtual-desktops-drag-position-input"
                  type="range"
                  aria-label="Position along the edge"
                  min={0}
                  max={100}
                  step={5}
                  value={settings.dragPosition}
                  disabled={dragOff}
                  onChange={(event) => update({ dragPosition: Number(event.target.value) }, SLIDER_DELAY)}
                  className={SETTING_RANGE}
                />
                <span id="virtual-desktops-drag-position-value" className="w-10 text-right text-xs tabular-nums text-zinc-300">
                  {settings.dragPosition}%
                </span>
              </SettingRow>
            </SettingGroup>
            {state?.moveError ? (
              <p id="virtual-desktops-move-error" className="text-sm text-red-400">
                Moving windows is not available. {state.moveError}
              </p>
            ) : null}
          </>
        ) : null}
      </div>
    </section>
  );
}
