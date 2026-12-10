import { X } from "lucide-react";
import { useEffect, useRef } from "react";
import type { AiToolId, AiUsageSettings as Settings } from "../../../../../types/ai-usage";
import { Button } from "../../Button";
import { Switch } from "../../Switch";
import { AI_TOOLS } from "./ai-usage-format";

const REFRESH_CHOICES = [1, 2, 5, 10, 15, 30, 60];

type AiUsageSettingsProps = {
  settings: Settings;
  saving: boolean;
  onChange: (next: Settings) => void;
  onClose: () => void;
};

export function AiUsageSettings({ settings, saving, onChange, onClose }: AiUsageSettingsProps) {
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    const onPointer = (event: PointerEvent) => {
      const target = event.target as Node;
      const opener = document.getElementById("ai-usage-settings-button");
      if (panel.current && !panel.current.contains(target) && !opener?.contains(target)) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
    };
  }, [onClose]);

  const hidden = new Set(settings.hiddenTools);
  const setShown = (tool: AiToolId, shown: boolean) => {
    const next = shown ? settings.hiddenTools.filter((id) => id !== tool) : [...settings.hiddenTools, tool];
    onChange({ ...settings, hiddenTools: next });
  };

  return (
    <div
      id="ai-usage-settings"
      ref={panel}
      role="dialog"
      aria-label="AI Usage settings"
      className="absolute top-full right-0 z-20 mt-2 flex w-80 flex-col gap-3 rounded-lg border border-zinc-700 bg-zinc-900 p-3 shadow-xl"
    >
      <header id="ai-usage-settings-header" className="flex items-center gap-2">
        <h2 id="ai-usage-settings-title" className="text-sm font-semibold text-zinc-100">
          AI Usage settings
        </h2>
        {saving ? (
          <span id="ai-usage-settings-saving" className="text-xs text-zinc-500">
            Saving…
          </span>
        ) : null}
        <Button id="ai-usage-settings-close" variant="ghost" size="xs" className="ml-auto" onClick={onClose} aria-label="Close">
          <X id="ai-usage-settings-close-icon" className="size-3.5" aria-hidden="true" />
        </Button>
      </header>

      <div id="ai-usage-settings-live" className="flex flex-col gap-1">
        <div id="ai-usage-settings-live-row" className="flex items-center gap-2">
          <span id="ai-usage-settings-live-label" className="text-sm text-zinc-200">
            Live limits
          </span>
          <span id="ai-usage-settings-live-switch" className="ml-auto">
            <Switch
              id="ai-usage-settings-live-toggle"
              checked={settings.liveLimits}
              label="Live limits"
              onChange={(liveLimits) => onChange({ ...settings, liveLimits })}
            />
          </span>
        </div>
        <p id="ai-usage-settings-live-help" className="text-xs text-zinc-400">
          Asks Anthropic, Cursor, GitHub, and Google for plan limits with the sign-in each tool already saved, and loads
          Cursor usage from your account. Codex limits come from its logs either way. Off keeps this module offline.
        </p>
      </div>

      <label id="ai-usage-settings-refresh" className="flex items-center gap-2 text-sm text-zinc-200">
        <span id="ai-usage-settings-refresh-label">Check limits every</span>
        <select
          id="ai-usage-settings-refresh-select"
          value={settings.refreshMinutes}
          disabled={!settings.liveLimits}
          onChange={(event) => onChange({ ...settings, refreshMinutes: Number(event.target.value) })}
          className="ml-auto h-7 rounded-md border border-zinc-700 bg-zinc-950 px-1.5 text-xs text-zinc-100 outline-none focus:border-sky-400 disabled:opacity-40"
        >
          {REFRESH_CHOICES.map((minutes) => (
            <option id={`ai-usage-settings-refresh-${minutes}`} key={minutes} value={minutes}>
              {minutes} {minutes === 1 ? "minute" : "minutes"}
            </option>
          ))}
        </select>
      </label>

      <div id="ai-usage-settings-tools" className="flex flex-col gap-1.5">
        <span id="ai-usage-settings-tools-label" className="text-xs font-medium tracking-wide text-zinc-500 uppercase">
          Tools
        </span>
        {AI_TOOLS.map((tool) => (
          <div id={`ai-usage-settings-tool-${tool.id}`} key={tool.id} className="flex items-center gap-2 text-sm text-zinc-200">
            <span
              id={`ai-usage-settings-tool-${tool.id}-dot`}
              className="size-2 rounded-full"
              style={{ backgroundColor: tool.color }}
              aria-hidden="true"
            />
            <span id={`ai-usage-settings-tool-${tool.id}-label`}>{tool.label}</span>
            <span id={`ai-usage-settings-tool-${tool.id}-switch`} className="ml-auto">
              <Switch
                id={`ai-usage-settings-tool-${tool.id}-toggle`}
                checked={!hidden.has(tool.id)}
                label={`Show ${tool.label}`}
                onChange={(shown) => setShown(tool.id, shown)}
              />
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
