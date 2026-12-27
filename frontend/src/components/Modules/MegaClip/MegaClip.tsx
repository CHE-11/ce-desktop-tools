import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import type { MegaClipState } from "../../../../../types/megaclip";
import { cn } from "../../../lib/cn";
import { megaclipClear, megaclipRemove, megaclipSave, megaclipSelect, megaclipState } from "../../../lib/megaclip-client";
import { messageOf } from "../../../lib/message";
import { useSettingsSection } from "../../../lib/use-settings-section";
import { Button } from "../../Button";
import { Kbd } from "../../Kbd";
import { SETTING_RANGE, SettingGroup, SettingRow } from "../../SettingRow";
import { Switch } from "../../Switch";

const SLIDER_DELAY = 300;

const SHORTCUTS = [
  { id: "copy", keys: ["Ctrl", "Alt", "C"], title: "Copy and store", description: "Copies the selected text and adds it to the end of the snippets." },
  { id: "paste", keys: ["Ctrl", "Alt", "V"], title: "Paste next", description: "Pastes the next snippet as plain text, then moves to the one after it." },
  { id: "advance", keys: ["Alt", "Caps Lock"], title: "Skip to the next snippet", description: "Changes which snippet pastes next without pasting." },
  { id: "clear", keys: ["Caps Lock", "C"], title: "Clear snippets", description: "Removes every stored snippet. Caps Lock on its own still turns capitals on and off." },
] as const;

function settingsOf(state: MegaClipState) {
  return state.settings;
}

export function MegaClip() {
  const { state, settings, error, setError, update, accept } = useSettingsSection({
    load: megaclipState,
    save: megaclipSave,
    settingsOf,
  });

  useEffect(() => {
    const subscription = listen<MegaClipState>("megaclip-changed", (event) => {
      accept(event.payload);
    });
    return () => {
      void subscription.then((stop) => stop());
    };
  }, [accept]);

  async function run(action: () => Promise<MegaClipState>) {
    try {
      accept(await action());
      setError(null);
    } catch (caught) {
      setError(messageOf(caught));
    }
  }

  const ready = settings !== null;
  const off = !settings?.enabled;
  const snippets = state?.snippets ?? [];

  return (
    <section id="megaclip-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="megaclip-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="megaclip-header-row" className="flex items-start justify-between gap-3">
          <div id="megaclip-heading" className="min-w-0">
            <h1 id="megaclip-title" className="text-base font-semibold text-zinc-100">
              MegaClip
            </h1>
            <p id="megaclip-summary" className="mt-1 text-sm text-zinc-400">
              Collect text from any app, then paste it back one snippet at a time. Snippets stay in memory and are gone when the app closes.
            </p>
          </div>
          <div id="megaclip-header-actions" className="flex shrink-0 items-center gap-2">
            {state && settings?.enabled ? (
              <span
                id="megaclip-hook-status"
                className={cn(
                  "flex items-center gap-1.5 text-xs",
                  state.hookActive ? "text-emerald-300" : "text-amber-300",
                )}
                title={state.hookActive ? "The keyboard hook is listening for the shortcuts." : "The keyboard hook is not running, so the shortcuts do nothing."}
              >
                <span
                  id="megaclip-hook-dot"
                  className={cn("size-2 rounded-full", state.hookActive ? "bg-emerald-400" : "bg-amber-400")}
                />
                {state.hookActive ? "Listening" : "Not listening"}
              </span>
            ) : null}
            <Button
              id="megaclip-enabled"
              variant={settings?.enabled ? "primary" : "outline"}
              aria-pressed={settings?.enabled ?? false}
              disabled={!ready}
              onClick={() => update({ enabled: !settings?.enabled })}
            >
              {settings?.enabled ? "MegaClip on" : "MegaClip off"}
            </Button>
          </div>
        </div>
      </header>
      <div id="megaclip-body" className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-4 py-4">
        {error ? (
          <p id="megaclip-error" className="text-sm text-red-400">
            {error}
          </p>
        ) : null}
        {settings ? (
          <>
            <SettingGroup id="megaclip-shortcuts" title="Shortcuts">
              {SHORTCUTS.map((shortcut) => (
                <SettingRow
                  key={shortcut.id}
                  id={`megaclip-shortcut-${shortcut.id}`}
                  title={shortcut.title}
                  description={shortcut.description}
                >
                  <span id={`megaclip-shortcut-${shortcut.id}-keys`} className={cn("flex items-center gap-1", off && "opacity-40")}>
                    {shortcut.keys.map((key, index) => (
                      <Kbd key={key} id={`megaclip-shortcut-${shortcut.id}-key-${index}`}>
                        {key}
                      </Kbd>
                    ))}
                  </span>
                </SettingRow>
              ))}
            </SettingGroup>

            <SettingGroup id="megaclip-behavior" title="Behavior">
              <SettingRow
                id="megaclip-restore-delay"
                title="Clipboard restore delay (ms)"
                description="How long a paste keeps the snippet on the clipboard before your previous copy returns. Raise it if an app sometimes pastes the wrong text."
              >
                <input
                  id="megaclip-restore-delay-input"
                  type="range"
                  aria-label="Clipboard restore delay"
                  min={50}
                  max={1000}
                  step={10}
                  value={settings.restoreDelayMs}
                  disabled={off}
                  onChange={(event) => update({ restoreDelayMs: Number(event.target.value) }, SLIDER_DELAY)}
                  className={SETTING_RANGE}
                />
                <span id="megaclip-restore-delay-value" className="w-10 text-right text-xs tabular-nums text-zinc-300">
                  {settings.restoreDelayMs}
                </span>
              </SettingRow>
              <SettingRow
                id="megaclip-trim"
                title="Trim trailing whitespace"
                description="Remove spaces, tabs, and line breaks from the end of each new clip."
              >
                <Switch
                  id="megaclip-trim-switch"
                  label="Trim trailing whitespace"
                  checked={settings.trimTrailingWhitespace}
                  disabled={off}
                  onChange={(trimTrailingWhitespace) => update({ trimTrailingWhitespace })}
                />
              </SettingRow>
              <SettingRow id="megaclip-tips" title="Show a tip beside the cursor" description="Confirms each copy, paste, and skip.">
                <Switch
                  id="megaclip-tips-switch"
                  label="Show a tip beside the cursor"
                  checked={settings.showTips}
                  disabled={off}
                  onChange={(showTips) => update({ showTips })}
                />
              </SettingRow>
              <SettingRow id="megaclip-tip-duration" title="Tip duration (ms)" nested>
                <input
                  id="megaclip-tip-duration-input"
                  type="range"
                  aria-label="Tip duration"
                  min={200}
                  max={5000}
                  step={100}
                  value={settings.tipDurationMs}
                  disabled={off || !settings.showTips}
                  onChange={(event) => update({ tipDurationMs: Number(event.target.value) }, SLIDER_DELAY)}
                  className={SETTING_RANGE}
                />
                <span id="megaclip-tip-duration-value" className="w-10 text-right text-xs tabular-nums text-zinc-300">
                  {settings.tipDurationMs}
                </span>
              </SettingRow>
            </SettingGroup>

            <section id="megaclip-snippets" className="flex flex-col gap-2">
              <div id="megaclip-snippets-header" className="flex items-center justify-between gap-3">
                <h2 id="megaclip-snippets-title" className="text-sm font-medium text-zinc-100">
                  Snippets {snippets.length > 0 ? `(${snippets.length})` : ""}
                </h2>
                <Button
                  id="megaclip-clear"
                  variant="outline"
                  size="sm"
                  disabled={snippets.length === 0}
                  onClick={() => void run(megaclipClear)}
                >
                  Clear all
                </Button>
              </div>
              {snippets.length === 0 ? (
                <p id="megaclip-snippets-empty" className="rounded-md border border-dashed border-zinc-800 px-3 py-6 text-center text-sm text-zinc-500">
                  No snippets yet. Select text in any app and press Ctrl+Alt+C.
                </p>
              ) : (
                <ol id="megaclip-snippets-list" className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800 bg-zinc-900/40">
                  {snippets.map((text, index) => {
                    const isNext = index === state?.next;
                    return (
                      <li
                        id={`megaclip-snippet-${index}`}
                        key={`${index}-${text.slice(0, 16)}`}
                        className={cn("flex items-start gap-3 px-3 py-2", isNext && "bg-sky-500/10")}
                      >
                        <span
                          id={`megaclip-snippet-${index}-number`}
                          className={cn("w-6 shrink-0 pt-0.5 text-right text-xs tabular-nums", isNext ? "font-semibold text-sky-300" : "text-zinc-500")}
                        >
                          {index + 1}
                        </span>
                        <pre
                          id={`megaclip-snippet-${index}-text`}
                          className="min-w-0 flex-1 overflow-hidden whitespace-pre-wrap break-words font-sans text-sm text-zinc-200 line-clamp-3"
                        >
                          {text}
                        </pre>
                        <div id={`megaclip-snippet-${index}-actions`} className="flex shrink-0 items-center gap-1">
                          {isNext ? (
                            <span id={`megaclip-snippet-${index}-next`} className="px-2 text-xs font-medium text-sky-300">
                              Next
                            </span>
                          ) : (
                            <Button
                              id={`megaclip-snippet-${index}-select`}
                              variant="ghost"
                              size="sm"
                              onClick={() => void run(() => megaclipSelect(index))}
                            >
                              Make next
                            </Button>
                          )}
                          <Button
                            id={`megaclip-snippet-${index}-remove`}
                            variant="ghost"
                            size="sm"
                            onClick={() => void run(() => megaclipRemove(index))}
                          >
                            Remove
                          </Button>
                        </div>
                      </li>
                    );
                  })}
                </ol>
              )}
            </section>
          </>
        ) : null}
      </div>
    </section>
  );
}
