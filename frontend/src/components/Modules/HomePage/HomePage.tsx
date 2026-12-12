import { Lock, Search, Unlock, X } from "lucide-react";
import { useEffect, useMemo, useState, type KeyboardEvent } from "react";
import { Button } from "../../Button";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { TOOL_ICONS } from "../../../lib/tool-icons";
import { TOOLS, type ToolId } from "../../../lib/tools";

type ModuleId = Exclude<ToolId, "home">;

type Category = {
  id: string;
  label: string;
  summary: string;
  accent: string;
  modules: readonly ModuleId[];
};

const CATEGORIES: readonly Category[] = [
  {
    id: "typing",
    label: "Typing",
    summary: "Expand triggers and fix text as you type in any app.",
    accent: "bg-sky-500/15 text-sky-300 ring-sky-500/30",
    modules: ["expansion", "misspell", "date", "ascii", "app-shortcuts", "calculator"],
  },
  {
    id: "clipboard",
    label: "Clipboard",
    summary: "Keep, clean, and reuse what you copy.",
    accent: "bg-violet-500/15 text-violet-300 ring-violet-500/30",
    modules: ["clipboard", "clip-cleaner", "megaclip", "pantherbar"],
  },
  {
    id: "files",
    label: "Files & folders",
    summary: "Find, rename, sort, and open files the way you want.",
    accent: "bg-amber-500/15 text-amber-300 ring-amber-500/30",
    modules: ["deep-search", "file-tools", "rename", "folder-rules", "file-associations", "add-to-desktop", "symlink-creator"],
  },
  {
    id: "system",
    label: "System",
    summary: "See what runs on this computer and free up space.",
    accent: "bg-emerald-500/15 text-emerald-300 ring-emerald-500/30",
    modules: ["launcher", "terminal", "processes", "sound-mixer", "startup-apps", "system-optimizer", "shell-menu-view", "shellex-view", "env-editor", "permissions", "storage", "recycle-bin", "bleachbit"],
  },
  {
    id: "network",
    label: "Network",
    summary: "Connections, firewall rules, and nearby devices.",
    accent: "bg-cyan-500/15 text-cyan-300 ring-cyan-500/30",
    modules: ["network-explorer", "network-firewall", "network-devices"],
  },
  {
    id: "screen",
    label: "Screen & capture",
    summary: "Measure, pick colors, record, and present.",
    accent: "bg-rose-500/15 text-rose-300 ring-rose-500/30",
    modules: ["always-on-top", "screen-dimmer", "screen-ruler", "color-picker", "record", "steps-recorder", "present"],
  },
  {
    id: "ai",
    label: "AI",
    summary: "Token usage, costs, and plan limits for your AI coding tools.",
    accent: "bg-fuchsia-500/15 text-fuchsia-300 ring-fuchsia-500/30",
    modules: ["ai-usage"],
  },
];

const DESCRIPTIONS: Record<ModuleId, string> = {
  expansion: "Type a short trigger in any app and it becomes the full snippet. Snippets are encrypted with your PIN.",
  misspell: "Fixes missing apostrophes and common typos as you type, such as dont and teh.",
  date: "Type a date trigger and today's date or time is filled in, in the format you choose.",
  ascii: "Type a trigger to insert a symbol, such as ¼ or ©. Add your own.",
  "app-shortcuts": "Your own keyboard shortcuts, for every program or just one.",
  calculator: "Calculate and convert units, with a tape you can refer back to.",
  clipboard: "A history of everything you copy, stored in the encrypted vault.",
  "clip-cleaner": "Rules that rewrite each new copy before it is saved.",
  megaclip: "Collect text from any app, then paste it back one piece at a time.",
  pantherbar: "A small bar of actions that appears when you select text.",
  "deep-search": "Search every drive for files and folders, with ignore rules.",
  "file-tools": "The CE File Tools web app, inside this window. Drop files onto it.",
  rename: "Rename many files at once, with a live preview before you save.",
  "folder-rules": "Move, copy, rename, or recycle files as they land in a watched folder.",
  "file-associations": "Choose which program opens a file type, with your own arguments.",
  "add-to-desktop": "Put a desktop shortcut for any Start menu or Store app.",
  launcher: "A hotkey search bar for apps, tools, math, and closing processes.",
  terminal: "A terminal built into the app.",
  processes: "Close a stuck program, or find what is using a port or holding a file open.",
  "sound-mixer": "Change the volume and mute state of playback devices, recording devices, and each app.",
  "startup-apps": "Everything Windows starts at sign-in or boot, including tasks and services.",
  "system-optimizer": "Check for process leaks, memory pressure, handle bloat, driver errors, and software that slows the computer.",
  permissions: "See which apps use your location, microphone, camera, and more, and block any app from them.",
  storage: "See what fills each drive, then clear junk, build output, and duplicates.",
  "recycle-bin": "Browse, restore, or shred what is in the Recycle Bin on every drive.",
  bleachbit: "Shred files so recovery tools find nothing.",
  "network-explorer": "Live outbound connections for every process.",
  "network-firewall": "View and edit the Windows Firewall rules on this computer.",
  "network-devices": "Wi-Fi networks, Bluetooth devices, and computers on this network.",
  "always-on-top": "Pin any window above the others with a shortcut.",
  "screen-ruler": "Measure pixels anywhere on your screen.",
  "color-picker": "Click anywhere on screen to copy that color.",
  record: "Record a screen, window, or region with your voice and camera.",
  "steps-recorder": "Record clicks and typing as numbered steps with screenshots.",
  present: "Point, spotlight, zoom, and draw on screen while you share it.",
  "screen-dimmer": "Dim brightness and warm the color temperature across all monitors with click-through overlays.",
  "shell-menu-view": "View, disable, or make static Windows Explorer right-click menu items Shift-only.",
  "shellex-view": "Inspect COM Shell Extensions (context menus, icon overlays, previews) and block buggy DLLs.",
  "symlink-creator": "Create symbolic links, directory junctions, and hard links, and inspect or clean up existing links.",
  "env-editor": "Edit System and User environment variables, reorder and clean PATH entries, and locate commands via where.",
  "ai-usage": "Tokens, estimated cost, sessions, and plan limits for Claude Code, Codex, Cursor, Copilot, Gemini, OpenCode, and Grok.",
};

const TOOL_BY_ID = new Map(TOOLS.map((entry) => [entry.id, entry]));

function matches(id: ModuleId, query: string) {
  if (!query) {
    return true;
  }
  const label = TOOL_BY_ID.get(id)?.label ?? id;
  return `${label} ${DESCRIPTIONS[id]}`.toLowerCase().includes(query);
}

type HomePageProps = {
  locked: boolean;
  needsPin: boolean;
  busy: boolean;
  focusNonce: number;
  settingsFolder: string;
  lockSeconds: number | null;
  onSelect: (id: ToolId) => void;
  onOpenSettings: () => void;
  onCreatePin: (pin: string) => Promise<void>;
  onUnlock: (pin: string) => Promise<void>;
  onLock: () => void | Promise<void>;
};

type VaultSectionProps = Omit<HomePageProps, "onSelect">;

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

function VaultSection({
  locked,
  needsPin,
  busy,
  focusNonce,
  settingsFolder,
  lockSeconds,
  onOpenSettings,
  onCreatePin,
  onUnlock,
  onLock,
}: VaultSectionProps) {
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const minutes = useLockMinutes(locked, lockSeconds);
  const hasFolder = settingsFolder.length > 0;
  const showPin = hasFolder && (locked || needsPin);

  useEffect(() => {
    setPin("");
    setConfirm("");
    setError(null);
  }, [focusNonce, locked, needsPin]);

  const submit = async () => {
    if (pin.length < 4 || pin.length > 64 || /[\u0000-\u001f]/.test(pin)) {
      setError("Use a PIN of 4 to 64 characters.");
      return;
    }
    if (needsPin && pin !== confirm) {
      setError("Those PINs do not match.");
      return;
    }
    setError(null);
    try {
      if (needsPin) {
        await onCreatePin(pin);
      } else {
        await onUnlock(pin);
      }
      setPin("");
      setConfirm("");
    } catch (caught) {
      setError(messageOf(caught));
    }
  };

  const title = !hasFolder ? "Settings folder needed" : needsPin ? "Create a vault PIN" : locked ? "Vault locked" : "Vault unlocked";
  const copy = !hasFolder
    ? "Choose a settings folder. The vault is saved there with your snippets and clipboard history."
    : needsPin
      ? "Choose a PIN of 4 to 64 characters. Text expansion and clipboard history use this same PIN."
      : locked
        ? "Enter the PIN to unlock snippets and clipboard history."
        : minutes != null
          ? `Snippets and clipboard history are available. The vault locks itself in ${minutes} ${minutes === 1 ? "minute" : "minutes"}.`
          : "Snippets and clipboard history are available. Lock the vault to hide them.";

  return (
    <section id="home-section-vault" aria-labelledby="home-section-vault-title">
      <div id="home-section-vault-heading" className="mb-2 flex items-baseline gap-2">
        <h2 id="home-section-vault-title" className="text-xs font-semibold tracking-wide text-zinc-300 uppercase">
          Vault
        </h2>
        <p id="home-section-vault-summary" className="truncate text-xs text-zinc-500">
          Lock or unlock snippets and clipboard history.
        </p>
      </div>
      <div id="home-vault" className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-zinc-800 bg-zinc-900/60 p-3">
        <div id="home-vault-status" className="flex min-w-0 items-start gap-3">
          <span
            id="home-vault-icon-tile"
            className="flex size-9 shrink-0 items-center justify-center rounded-md bg-amber-500/15 text-amber-300 ring-1 ring-amber-500/30 ring-inset"
          >
            {showPin || !hasFolder ? (
              <Lock id="home-vault-icon" className="size-4.5" aria-hidden="true" />
            ) : (
              <Unlock id="home-vault-icon" className="size-4.5" aria-hidden="true" />
            )}
          </span>
          <span id="home-vault-text" className="flex min-w-0 flex-col gap-1">
            <span id="home-vault-title" className="text-sm font-medium text-zinc-100">
              {title}
            </span>
            <span id="home-vault-copy" className="text-xs leading-5 text-zinc-400">
              {copy}
            </span>
          </span>
        </div>
        {!hasFolder ? (
          <Button id="home-vault-folder" variant="primary" size="sm" disabled={busy} onClick={onOpenSettings}>
            <span id="home-vault-folder-label">Choose settings folder</span>
          </Button>
        ) : showPin ? (
          <form
            id="home-vault-form"
            className="flex w-full min-w-0 flex-col gap-2 sm:w-auto sm:min-w-72"
            onSubmit={(event) => {
              event.preventDefault();
              void submit();
            }}
          >
            <div id="home-vault-fields" className="flex flex-wrap items-center gap-2">
              <input
                id="home-vault-pin"
                value={pin}
                onChange={(event) => setPin(event.target.value.slice(0, 64))}
                type="password"
                autoComplete="off"
                spellCheck={false}
                disabled={busy}
                placeholder="PIN"
                aria-label="PIN"
                className="h-8 min-w-36 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-3 text-sm tracking-widest text-zinc-100 outline-none placeholder:tracking-normal placeholder:text-zinc-500 focus:border-sky-500 disabled:opacity-50"
              />
              {needsPin ? (
                <input
                  id="home-vault-pin-confirm"
                  value={confirm}
                  onChange={(event) => setConfirm(event.target.value.slice(0, 64))}
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  disabled={busy}
                  placeholder="Confirm PIN"
                  aria-label="Confirm PIN"
                  className="h-8 min-w-36 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-3 text-sm tracking-widest text-zinc-100 outline-none placeholder:tracking-normal placeholder:text-zinc-500 focus:border-sky-500 disabled:opacity-50"
                />
              ) : null}
              <Button id="home-vault-submit" variant="primary" size="sm" type="submit" disabled={busy}>
                <span id="home-vault-submit-label">{busy ? "Checking…" : needsPin ? "Create PIN" : "Unlock"}</span>
              </Button>
            </div>
            {error ? (
              <p id="home-vault-error" className="text-xs text-red-400">
                {error}
              </p>
            ) : null}
          </form>
        ) : (
          <Button id="home-vault-lock" variant="outline" size="sm" disabled={busy} title="Lock the vault" onClick={() => void onLock()}>
            <Lock id="home-vault-lock-icon" className="size-3.5" aria-hidden="true" />
            <span id="home-vault-lock-label">{busy ? "Locking…" : "Lock"}</span>
          </Button>
        )}
      </div>
    </section>
  );
}

type ModuleCardProps = {
  id: ModuleId;
  accent: string;
  locked: boolean;
  onSelect: (id: ToolId) => void;
};

function ModuleCard({ id, accent, locked, onSelect }: ModuleCardProps) {
  const entry = TOOL_BY_ID.get(id);
  const Icon = TOOL_ICONS[id];
  const label = entry?.label ?? id;

  return (
    <li id={`home-module-${id}-item`} className="flex">
      <button
        id={`home-module-${id}`}
        type="button"
        onClick={() => onSelect(id)}
        className="group flex w-full items-start gap-3 rounded-lg border border-zinc-800 bg-zinc-900/60 p-3 text-left transition-colors hover:border-zinc-700 hover:bg-zinc-900 focus-visible:outline focus-visible:outline-sky-500"
      >
        <span
          id={`home-module-${id}-icon-tile`}
          className={cn("flex size-9 shrink-0 items-center justify-center rounded-md ring-1 ring-inset", accent)}
        >
          <Icon id={`home-module-${id}-icon`} className="size-4.5" aria-hidden="true" />
        </span>
        <span id={`home-module-${id}-text`} className="flex min-w-0 flex-1 flex-col gap-1">
          <span id={`home-module-${id}-title-row`} className="flex items-center gap-1.5">
            <span id={`home-module-${id}-label`} className="truncate text-sm font-medium text-zinc-100 group-hover:text-white">
              {label}
            </span>
            {entry?.lockable ? (
              locked ? (
                <Lock id={`home-module-${id}-lock`} className="size-3.5 shrink-0 text-amber-300" aria-label="Locked" />
              ) : (
                <Unlock id={`home-module-${id}-lock`} className="size-3.5 shrink-0 text-zinc-500" aria-label="Unlocked" />
              )
            ) : null}
          </span>
          <span id={`home-module-${id}-description`} className="line-clamp-2 text-xs leading-5 text-zinc-400">
            {DESCRIPTIONS[id]}
          </span>
        </span>
      </button>
    </li>
  );
}

export function HomePage({
  locked,
  needsPin,
  busy,
  focusNonce,
  settingsFolder,
  lockSeconds,
  onSelect,
  onOpenSettings,
  onCreatePin,
  onUnlock,
  onLock,
}: HomePageProps) {
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();

  const sections = useMemo(
    () =>
      CATEGORIES.map((category) => ({
        ...category,
        modules: category.modules.filter((id) => matches(id, needle)),
      })).filter((category) => category.modules.length > 0),
    [needle],
  );

  const total = CATEGORIES.reduce((count, category) => count + category.modules.length, 0);
  const shown = sections.reduce((count, category) => count + category.modules.length, 0);

  const onSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      const first = sections[0]?.modules[0];
      if (first) {
        event.preventDefault();
        onSelect(first);
      }
    } else if (event.key === "Escape" && query) {
      event.preventDefault();
      setQuery("");
    }
  };

  return (
    <section id="home-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="home-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="home-header-row" className="flex flex-wrap items-start justify-between gap-3">
          <div id="home-heading" className="min-w-0">
            <h1 id="home-title" className="text-base font-semibold text-zinc-100">
              All tools
            </h1>
            <p id="home-summary" className="mt-1 text-sm text-zinc-400">
              {total} tools for typing, files, the system, the network, and your screen. Pick one to open it.
            </p>
          </div>
          <div id="home-search" className="relative w-full max-w-xs">
            <Search
              id="home-search-icon"
              className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              id="home-search-input"
              type="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={onSearchKeyDown}
              placeholder="Find a tool"
              aria-label="Find a tool"
              autoFocus
              className="h-8 w-full rounded-md border border-zinc-800 bg-zinc-900 pr-8 pl-8 text-sm text-zinc-100 placeholder:text-zinc-500 focus:border-sky-600 focus:outline-none [&::-webkit-search-cancel-button]:hidden"
            />
            {query ? (
              <button
                id="home-search-clear"
                type="button"
                title="Clear"
                onClick={() => setQuery("")}
                className="absolute top-1/2 right-1.5 flex size-5 -translate-y-1/2 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200"
              >
                <X id="home-search-clear-icon" className="size-3.5" aria-hidden="true" />
              </button>
            ) : null}
          </div>
        </div>
      </header>

      <div id="home-body" className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
        <div id="home-sections" className="flex flex-col gap-6">
          <VaultSection
            locked={locked}
            needsPin={needsPin}
            busy={busy}
            focusNonce={focusNonce}
            settingsFolder={settingsFolder}
            lockSeconds={lockSeconds}
            onOpenSettings={onOpenSettings}
            onCreatePin={onCreatePin}
            onUnlock={onUnlock}
            onLock={onLock}
          />
          {sections.length === 0 ? (
            <div id="home-empty" className="flex flex-col items-center justify-center gap-1 py-16 text-center">
              <p id="home-empty-title" className="text-sm text-zinc-300">
                No tool matches "{query.trim()}".
              </p>
              <p id="home-empty-hint" className="text-xs text-zinc-500">
                Try another word, or press Esc to clear the search.
              </p>
            </div>
          ) : (
            <>
              {needle ? (
                <p id="home-match-count" className="text-xs text-zinc-500">
                  {shown === 1 ? "1 tool matches. Enter opens it." : `${shown} tools match. Enter opens the first one.`}
                </p>
              ) : null}
              {sections.map((category) => (
                <section id={`home-section-${category.id}`} key={category.id} aria-labelledby={`home-section-${category.id}-title`}>
                  <div id={`home-section-${category.id}-heading`} className="mb-2 flex items-baseline gap-2">
                    <h2 id={`home-section-${category.id}-title`} className="text-xs font-semibold tracking-wide text-zinc-300 uppercase">
                      {category.label}
                    </h2>
                    <p id={`home-section-${category.id}-summary`} className="truncate text-xs text-zinc-500">
                      {category.summary}
                    </p>
                  </div>
                  <ul id={`home-section-${category.id}-grid`} className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2">
                    {category.modules.map((id) => (
                      <ModuleCard key={id} id={id} accent={category.accent} locked={locked} onSelect={onSelect} />
                    ))}
                  </ul>
                </section>
              ))}
            </>
          )}
        </div>
      </div>
    </section>
  );
}
