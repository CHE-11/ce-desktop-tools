import { listen } from "@tauri-apps/api/event";
import { Monitor, RefreshCw, RotateCcw, SunDim } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { DimmerMonitor, MonitorDimSetting, ScreenDimmerFile, ScreenDimmerState } from "../../../../../types/screen-dimmer";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import {
  screenDimmerRefresh,
  screenDimmerReset,
  screenDimmerSave,
  screenDimmerState,
  screenDimmerToggle,
} from "../../../lib/screen-dimmer-client";
import { useSettingsSection } from "../../../lib/use-settings-section";
import { Button } from "../../Button";
import { HotkeyField } from "../../HotkeyField";
import { SETTING_RANGE, SettingGroup, SettingRow } from "../../SettingRow";
import { Switch } from "../../Switch";

const SLIDER_DELAY = 120;
const DEFAULT_HOTKEY = "Ctrl+Shift+Win+D";

interface Preset {
  id: string;
  label: string;
  brightness: number;
  temperature: number;
  enabled: boolean;
}

const PRESETS: readonly Preset[] = [
  { id: "day", label: "Day (100%)", brightness: 100, temperature: 6500, enabled: false },
  { id: "soft", label: "Soft (75%)", brightness: 75, temperature: 6500, enabled: true },
  { id: "dim", label: "Dim (55%)", brightness: 55, temperature: 5600, enabled: true },
  { id: "night", label: "Night (45% · 3400K)", brightness: 45, temperature: 3400, enabled: true },
  { id: "late", label: "Late Night (25% · 2400K)", brightness: 25, temperature: 2400, enabled: true },
];

function settingsOf(state: ScreenDimmerState) {
  return state.settings;
}

function domKey(value: string) {
  return value.replace(/[^a-zA-Z0-9_-]/g, "-").replace(/-+/g, "-").replace(/^-|-$/g, "").toLowerCase() || "display";
}

function previewSwatch(brightness: number, temperature: number): string {
  const dim = Math.max(0, Math.min(0.9, (100 - brightness) / 100));
  const warmth = Math.max(0, Math.min(1, (6500 - temperature) / 4500));
  const aWarm = 0.38 * warmth;
  const a = Math.min(0.9, 1 - (1 - dim) * (1 - aWarm));
  if (a <= 0.001) {
    return "rgba(0, 0, 0, 0)";
  }
  const w = (aWarm * (1 - dim)) / a;
  const r = Math.round(255 * w);
  const g = Math.round(138 * w);
  const b = Math.round(18 * w);
  return `rgba(${r}, ${g}, ${b}, ${a.toFixed(2)})`;
}

function temperatureLabel(kelvin: number): string {
  if (kelvin >= 6300) {
    return `${kelvin}K (Neutral)`;
  }
  if (kelvin >= 4500) {
    return `${kelvin}K (Soft warm)`;
  }
  if (kelvin >= 3000) {
    return `${kelvin}K (Warm)`;
  }
  return `${kelvin}K (Candlelight)`;
}

function upsertMonitor(
  current: ScreenDimmerFile,
  monitors: DimmerMonitor[],
  deviceName: string,
  patch: Partial<MonitorDimSetting>,
): MonitorDimSetting[] {
  const existingMap = new Map<string, MonitorDimSetting>();
  for (const mon of monitors) {
    existingMap.set(mon.deviceName.toLowerCase(), {
      deviceName: mon.deviceName,
      brightness: mon.brightness,
      temperature: mon.temperature,
      enabled: mon.enabled,
    });
  }
  for (const saved of current.monitors) {
    existingMap.set(saved.deviceName.toLowerCase(), { ...saved });
  }
  const key = deviceName.toLowerCase();
  const base = existingMap.get(key) ?? {
    deviceName,
    brightness: current.masterBrightness,
    temperature: current.masterTemperature,
    enabled: true,
  };
  existingMap.set(key, { ...base, ...patch });
  return [...existingMap.values()];
}

export function ScreenDimmer() {
  const { state, settings, error, setError, update, accept } = useSettingsSection({
    load: screenDimmerState,
    save: screenDimmerSave,
    settingsOf,
  });
  const [refreshing, setRefreshing] = useState(false);

  useEffect(() => {
    const sub = listen<ScreenDimmerState>("screen-dimmer-changed", (event) => {
      accept(event.payload);
    });
    return () => {
      void sub.then((stop) => stop());
    };
  }, [accept]);

  const toggleMaster = useCallback(async () => {
    try {
      setError(null);
      accept(await screenDimmerToggle());
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, [accept, setError]);

  const resetAll = useCallback(async () => {
    try {
      setError(null);
      accept(await screenDimmerReset());
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, [accept, setError]);

  const detectDisplays = useCallback(async () => {
    setRefreshing(true);
    try {
      setError(null);
      accept(await screenDimmerRefresh());
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setRefreshing(false);
    }
  }, [accept, setError]);

  const applyPreset = useCallback(
    (preset: Preset) => {
      if (!settings) {
        return;
      }
      const nextMonitors = (state?.monitors ?? []).map((mon) => ({
        deviceName: mon.deviceName,
        brightness: preset.brightness,
        temperature: preset.temperature,
        enabled: mon.enabled,
      }));
      update({
        enabled: preset.enabled,
        masterBrightness: preset.brightness,
        masterTemperature: preset.temperature,
        monitors: nextMonitors,
      });
    },
    [settings, state?.monitors, update],
  );

  const updateSingleMonitor = useCallback(
    (deviceName: string, patch: Partial<MonitorDimSetting>, delay?: number) => {
      if (!settings) {
        return;
      }
      const monitors = upsertMonitor(settings, state?.monitors ?? [], deviceName, patch);
      update({ monitors }, delay);
    },
    [settings, state?.monitors, update],
  );

  const monitors = state?.monitors ?? [];
  const ready = settings !== null;

  return (
    <section id="screen-dimmer-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="screen-dimmer-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="screen-dimmer-header-row" className="flex items-start justify-between gap-3">
          <div id="screen-dimmer-heading" className="min-w-0">
            <h1 id="screen-dimmer-title" className="text-base font-semibold text-zinc-100">
              Screen Dimmer
            </h1>
            <p id="screen-dimmer-summary" className="mt-1 text-sm text-zinc-400">
              Adjust brightness and color warmth across every monitor using lightweight click-through overlays, even beyond
              hardware minimums.
            </p>
          </div>
          <div id="screen-dimmer-header-actions" className="flex shrink-0 items-center gap-2">
            <Button
              id="screen-dimmer-reset"
              variant="outline"
              disabled={!ready}
              onClick={() => void resetAll()}
              title="Restore all monitors to 100% brightness and neutral temperature"
            >
              <RotateCcw id="screen-dimmer-reset-icon" className="size-3.5" aria-hidden="true" />
              Reset (100%)
            </Button>
            <Button
              id="screen-dimmer-toggle"
              variant={settings?.enabled ? "primary" : "outline"}
              aria-pressed={settings?.enabled ?? false}
              disabled={!ready}
              onClick={() => void toggleMaster()}
            >
              <SunDim id="screen-dimmer-toggle-icon" className="size-4" aria-hidden="true" />
              {settings?.enabled ? "Dimmer on" : "Dimmer off"}
            </Button>
          </div>
        </div>
      </header>

      <div id="screen-dimmer-body" className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-4 py-4">
        {error ? (
          <p id="screen-dimmer-error" className="rounded-md border border-red-900 bg-red-950/40 px-3 py-2 text-sm text-red-300">
            {error}
          </p>
        ) : null}

        {settings ? (
          <>
            <div id="screen-dimmer-presets" className="flex flex-wrap items-center gap-2">
              <span id="screen-dimmer-presets-label" className="text-xs font-medium tracking-wide text-zinc-500 uppercase">
                Presets
              </span>
              {PRESETS.map((preset) => {
                const active =
                  settings.enabled === preset.enabled &&
                  settings.masterBrightness === preset.brightness &&
                  settings.masterTemperature === preset.temperature;
                return (
                  <Button
                    id={`screen-dimmer-preset-${preset.id}`}
                    key={preset.id}
                    size="sm"
                    variant={active ? "secondary" : "outline"}
                    onClick={() => applyPreset(preset)}
                  >
                    {preset.label}
                  </Button>
                );
              })}
            </div>

            <div id="screen-dimmer-displays-section" className="flex flex-col gap-3">
              <div id="screen-dimmer-displays-bar" className="flex flex-wrap items-center justify-between gap-2">
                <div id="screen-dimmer-displays-title-wrap" className="flex items-center gap-2">
                  <h2 id="screen-dimmer-displays-title" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                    Displays ({monitors.length})
                  </h2>
                  {!settings.enabled ? (
                    <span
                      id="screen-dimmer-off-badge"
                      className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] text-zinc-400"
                    >
                      Dimmer is off — toggle on to apply
                    </span>
                  ) : null}
                </div>
                <div id="screen-dimmer-displays-actions" className="flex items-center gap-3">
                  <label id="screen-dimmer-sync-label" className="flex items-center gap-2 text-xs text-zinc-300">
                    <Switch
                      id="screen-dimmer-sync-switch"
                      label="Sync all monitors"
                      checked={settings.linkMonitors}
                      onChange={(linkMonitors) => update({ linkMonitors })}
                    />
                    <span id="screen-dimmer-sync-text">Sync all monitors</span>
                  </label>
                  <Button
                    id="screen-dimmer-refresh"
                    variant="outline"
                    size="sm"
                    disabled={refreshing}
                    onClick={() => void detectDisplays()}
                  >
                    <RefreshCw
                      id="screen-dimmer-refresh-icon"
                      className={cn("size-3.5", refreshing && "animate-spin")}
                      aria-hidden="true"
                    />
                    Detect displays
                  </Button>
                </div>
              </div>

              {settings.linkMonitors ? (
                <div
                  id="screen-dimmer-master-card"
                  className="flex flex-col gap-3 rounded-lg border border-zinc-800 bg-zinc-900/60 p-4"
                >
                  <div id="screen-dimmer-master-header" className="flex items-center justify-between gap-2">
                    <span id="screen-dimmer-master-title" className="text-sm font-medium text-zinc-100">
                      All monitors (synced)
                    </span>
                    <span
                      id="screen-dimmer-master-preview"
                      className="flex items-center gap-2 text-xs text-zinc-400"
                    >
                      <span
                        id="screen-dimmer-master-swatch-wrap"
                        className="relative inline-block size-5 overflow-hidden rounded border border-zinc-600 bg-white"
                        title="Simulated overlay tint over white"
                      >
                        <span
                          id="screen-dimmer-master-swatch"
                          className="absolute inset-0"
                          style={{ backgroundColor: previewSwatch(settings.masterBrightness, settings.masterTemperature) }}
                        />
                      </span>
                      {settings.masterBrightness}% · {temperatureLabel(settings.masterTemperature)}
                    </span>
                  </div>

                  <div id="screen-dimmer-master-brightness-row" className="flex items-center gap-3">
                    <label
                      id="screen-dimmer-master-brightness-label"
                      htmlFor="screen-dimmer-master-brightness-input"
                      className="w-28 shrink-0 text-xs text-zinc-300"
                    >
                      Brightness
                    </label>
                    <input
                      id="screen-dimmer-master-brightness-input"
                      type="range"
                      min={10}
                      max={100}
                      step={1}
                      value={settings.masterBrightness}
                      onChange={(event) =>
                        update({ masterBrightness: Number(event.target.value), enabled: true }, SLIDER_DELAY)
                      }
                      className={cn(SETTING_RANGE, "w-full flex-1")}
                    />
                    <span
                      id="screen-dimmer-master-brightness-value"
                      className="w-12 text-right text-xs font-medium tabular-nums text-zinc-200"
                    >
                      {settings.masterBrightness}%
                    </span>
                  </div>

                  <div id="screen-dimmer-master-temp-row" className="flex items-center gap-3">
                    <label
                      id="screen-dimmer-master-temp-label"
                      htmlFor="screen-dimmer-master-temp-input"
                      className="w-28 shrink-0 text-xs text-zinc-300"
                    >
                      Color warmth
                    </label>
                    <div id="screen-dimmer-master-temp-track" className="flex flex-1 flex-col gap-1">
                      <input
                        id="screen-dimmer-master-temp-input"
                        type="range"
                        min={2000}
                        max={6500}
                        step={100}
                        value={settings.masterTemperature}
                        onChange={(event) =>
                          update({ masterTemperature: Number(event.target.value), enabled: true }, SLIDER_DELAY)
                        }
                        className={cn(SETTING_RANGE, "w-full accent-amber-400")}
                      />
                      <div
                        id="screen-dimmer-master-temp-gradient"
                        className="h-1 w-full rounded-full"
                        style={{
                          background: "linear-gradient(90deg, #ff8a12 0%, #ffd28e 55%, #f4f4f5 100%)",
                        }}
                      />
                    </div>
                    <span
                      id="screen-dimmer-master-temp-value"
                      className="w-12 text-right text-xs font-medium tabular-nums text-zinc-200"
                    >
                      {settings.masterTemperature}K
                    </span>
                  </div>
                </div>
              ) : null}

              <div id="screen-dimmer-monitor-grid" className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                {monitors.map((mon) => {
                  const key = domKey(mon.deviceName);
                  const effBrightness = settings.linkMonitors ? settings.masterBrightness : mon.brightness;
                  const effTemp = settings.linkMonitors ? settings.masterTemperature : mon.temperature;
                  return (
                    <div
                      id={`screen-dimmer-monitor-${key}`}
                      key={mon.deviceName}
                      className={cn(
                        "flex flex-col gap-3 rounded-lg border p-3.5 transition-colors",
                        mon.enabled
                          ? "border-zinc-800 bg-zinc-900/60"
                          : "border-zinc-800/60 bg-zinc-950/60 opacity-70",
                      )}
                    >
                      <div id={`screen-dimmer-monitor-${key}-top`} className="flex items-start justify-between gap-2">
                        <div id={`screen-dimmer-monitor-${key}-info`} className="flex min-w-0 items-center gap-2.5">
                          <span
                            id={`screen-dimmer-monitor-${key}-icon-box`}
                            className="relative flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-md border border-zinc-700 bg-zinc-800"
                          >
                            <Monitor id={`screen-dimmer-monitor-${key}-icon`} className="size-4 text-zinc-200" aria-hidden="true" />
                            {settings.enabled && mon.enabled ? (
                              <span
                                id={`screen-dimmer-monitor-${key}-tint`}
                                className="pointer-events-none absolute inset-0"
                                style={{ backgroundColor: previewSwatch(effBrightness, effTemp) }}
                              />
                            ) : null}
                          </span>
                          <div id={`screen-dimmer-monitor-${key}-meta`} className="min-w-0">
                            <div id={`screen-dimmer-monitor-${key}-name-row`} className="flex items-center gap-1.5">
                              <span
                                id={`screen-dimmer-monitor-${key}-name`}
                                className="truncate text-sm font-medium text-zinc-100"
                              >
                                {mon.friendlyName}
                              </span>
                              {mon.primary ? (
                                <span
                                  id={`screen-dimmer-monitor-${key}-primary`}
                                  className="shrink-0 rounded bg-sky-500/20 px-1.5 py-0.5 text-[10px] font-medium text-sky-300"
                                >
                                  Primary
                                </span>
                              ) : null}
                            </div>
                            <p id={`screen-dimmer-monitor-${key}-dims`} className="text-xs text-zinc-500">
                              {mon.width} × {mon.height} · {mon.deviceName}
                            </p>
                          </div>
                        </div>
                        <Switch
                          id={`screen-dimmer-monitor-${key}-enabled`}
                          label={`Dim ${mon.friendlyName}`}
                          checked={mon.enabled}
                          onChange={(enabled) => updateSingleMonitor(mon.deviceName, { enabled })}
                        />
                      </div>

                      {!settings.linkMonitors ? (
                        <div id={`screen-dimmer-monitor-${key}-sliders`} className="flex flex-col gap-2 pt-1">
                          <div id={`screen-dimmer-monitor-${key}-bright-row`} className="flex items-center gap-2.5">
                            <label
                              id={`screen-dimmer-monitor-${key}-bright-label`}
                              htmlFor={`screen-dimmer-monitor-${key}-bright-input`}
                              className="w-20 shrink-0 text-xs text-zinc-400"
                            >
                              Brightness
                            </label>
                            <input
                              id={`screen-dimmer-monitor-${key}-bright-input`}
                              type="range"
                              min={10}
                              max={100}
                              step={1}
                              disabled={!mon.enabled}
                              value={mon.brightness}
                              onChange={(event) =>
                                updateSingleMonitor(
                                  mon.deviceName,
                                  { brightness: Number(event.target.value), enabled: true },
                                  SLIDER_DELAY,
                                )
                              }
                              className={cn(SETTING_RANGE, "w-full flex-1")}
                            />
                            <span
                              id={`screen-dimmer-monitor-${key}-bright-val`}
                              className="w-10 text-right text-xs tabular-nums text-zinc-300"
                            >
                              {mon.brightness}%
                            </span>
                          </div>
                          <div id={`screen-dimmer-monitor-${key}-temp-row`} className="flex items-center gap-2.5">
                            <label
                              id={`screen-dimmer-monitor-${key}-temp-label`}
                              htmlFor={`screen-dimmer-monitor-${key}-temp-input`}
                              className="w-20 shrink-0 text-xs text-zinc-400"
                            >
                              Warmth
                            </label>
                            <input
                              id={`screen-dimmer-monitor-${key}-temp-input`}
                              type="range"
                              min={2000}
                              max={6500}
                              step={100}
                              disabled={!mon.enabled}
                              value={mon.temperature}
                              onChange={(event) =>
                                updateSingleMonitor(
                                  mon.deviceName,
                                  { temperature: Number(event.target.value), enabled: true },
                                  SLIDER_DELAY,
                                )
                              }
                              className={cn(SETTING_RANGE, "w-full flex-1 accent-amber-400")}
                            />
                            <span
                              id={`screen-dimmer-monitor-${key}-temp-val`}
                              className="w-10 text-right text-xs tabular-nums text-zinc-300"
                            >
                              {mon.temperature}K
                            </span>
                          </div>
                        </div>
                      ) : (
                        <p id={`screen-dimmer-monitor-${key}-synced-note`} className="text-xs text-zinc-500">
                          {mon.enabled
                            ? `Synced at ${settings.masterBrightness}% brightness · ${settings.masterTemperature}K`
                            : "Excluded from dimming"}
                        </p>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>

            <SettingGroup id="screen-dimmer-options" title="Options">
              <SettingRow
                id="screen-dimmer-hotkey-enable-row"
                title="Global toggle shortcut"
                description="Turn screen dimming on or off from any app."
              >
                <Switch
                  id="screen-dimmer-hotkey-enabled"
                  label="Enable Screen Dimmer shortcut"
                  checked={settings.hotkeyEnabled}
                  onChange={(hotkeyEnabled) => update({ hotkeyEnabled })}
                />
              </SettingRow>
              <SettingRow id="screen-dimmer-hotkey-row" title="Shortcut" nested>
                <HotkeyField
                  id="screen-dimmer-hotkey-field"
                  value={settings.hotkey}
                  disabled={!settings.hotkeyEnabled}
                  onChange={(hotkey) => update({ hotkey })}
                />
                <Button
                  id="screen-dimmer-hotkey-default"
                  variant="ghost"
                  size="sm"
                  disabled={!settings.hotkeyEnabled || settings.hotkey === DEFAULT_HOTKEY}
                  onClick={() => update({ hotkey: DEFAULT_HOTKEY })}
                >
                  Use {DEFAULT_HOTKEY}
                </Button>
              </SettingRow>
              <SettingRow
                id="screen-dimmer-taskbar-row"
                title="Dim the Windows taskbar too"
                description="Cover the full display area instead of stopping above the taskbar."
              >
                <Switch
                  id="screen-dimmer-taskbar-switch"
                  label="Dim the Windows taskbar too"
                  checked={settings.dimTaskbar}
                  onChange={(dimTaskbar) => update({ dimTaskbar })}
                />
              </SettingRow>
              <SettingRow
                id="screen-dimmer-capture-row"
                title="Keep screenshots and screen recordings at full brightness"
                description="Excludes the dim overlay from Windows capture APIs while keeping your display dimmed."
              >
                <Switch
                  id="screen-dimmer-capture-switch"
                  label="Keep screenshots and screen recordings at full brightness"
                  checked={settings.excludeFromCapture}
                  onChange={(excludeFromCapture) => update({ excludeFromCapture })}
                />
              </SettingRow>
            </SettingGroup>

            <p id="screen-dimmer-safety-note" className="text-xs text-zinc-500">
              Minimum brightness is capped at 10% so monitors can never be dimmed completely black. Closing ce-desktop-tools
              automatically removes all dim overlays.
            </p>
          </>
        ) : null}
      </div>
    </section>
  );
}
