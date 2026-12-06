import { open as pickProgram } from "@tauri-apps/plugin-dialog";
import { AppWindow, ChevronDown, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { DesktopApp } from "../../../../../types/desktop-apps";
import { desktopApps } from "../../../lib/desktop-apps-client";
import { cn } from "../../../lib/cn";
import { messageOf, pickedFolderPath } from "../../../lib/message";
import { processIcons } from "../../../lib/processes-client";

type ProgramOption = {
  name: string;
  path: string;
  icon: string | null;
  publisher: string | null;
};

type ProgramPickerProps = {
  id: string;
  program: string;
  onChange: (program: string) => void;
  onError: (message: string) => void;
  /** Offers "Any program" as the empty choice. */
  allowAny?: boolean;
};

const PROGRAM_EXTENSIONS = [".exe", ".bat", ".cmd", ".com"];

function isProgramPath(path: string) {
  const lower = path.toLowerCase();
  return PROGRAM_EXTENSIONS.some((extension) => lower.endsWith(extension));
}

function fileName(path: string) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function programOptions(apps: DesktopApp[]) {
  const byPath = new Map<string, ProgramOption>();
  for (const app of apps) {
    const path = app.location?.trim() ?? "";
    if (!isProgramPath(path)) {
      continue;
    }
    const key = path.toLowerCase();
    const existing = byPath.get(key);
    if (!existing) {
      byPath.set(key, { name: app.name, path, icon: app.icon, publisher: app.publisher });
      continue;
    }
    if (!existing.icon && app.icon) {
      existing.icon = app.icon;
    }
  }
  return [...byPath.values()].sort((left, right) =>
    left.name.localeCompare(right.name, undefined, { sensitivity: "base" }),
  );
}

function ProgramGlyph({ id, src }: { id: string; src: string | null }) {
  if (!src) {
    return <AppWindow id={id} className="size-4 shrink-0 text-zinc-500" aria-hidden="true" />;
  }
  return <img id={id} src={src} alt="" className="size-4 shrink-0 object-contain" />;
}

export function ProgramPicker({ id, program, onChange, onError, allowAny = true }: ProgramPickerProps) {
  const [apps, setApps] = useState<DesktopApp[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [extraIcons, setExtraIcons] = useState<Map<string, string>>(() => new Map());
  const [place, setPlace] = useState({ top: 0, left: 0, width: 300 });
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let cancelled = false;
    void desktopApps()
      .then((next) => {
        if (!cancelled) {
          setApps(next);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setApps([]);
          setLoadError(messageOf(caught));
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const options = useMemo(() => programOptions(apps ?? []), [apps]);
  const needle = query.trim().toLowerCase();
  const shown = useMemo(() => {
    if (!needle) {
      return options;
    }
    return options.filter((option) =>
      [option.name, option.publisher, option.path].filter(Boolean).join(" ").toLowerCase().includes(needle),
    );
  }, [options, needle]);

  const selected = options.find((option) => option.path.toLowerCase() === program.trim().toLowerCase());
  const customIcon = extraIcons.get(program.trim().toLowerCase()) ?? null;
  const selectedIcon = selected?.icon ?? customIcon;
  const selectedLabel = program.trim()
    ? (selected?.name ?? fileName(program))
    : allowAny
      ? "Any program"
      : "Choose a program";

  useEffect(() => {
    const path = program.trim();
    const key = path.toLowerCase();
    if (!path || selected?.icon || extraIcons.has(key)) {
      return;
    }
    let cancelled = false;
    void processIcons([path])
      .then((found) => {
        const icon = found.find((entry) => entry.icon)?.icon;
        if (!cancelled && icon) {
          setExtraIcons((current) => {
            const next = new Map(current);
            next.set(key, icon);
            return next;
          });
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [program, selected?.icon, extraIcons]);

  useEffect(() => {
    if (!open) {
      return;
    }
    searchRef.current?.focus();
    function onPointer(event: PointerEvent) {
      const target = event.target;
      if (!(target instanceof Node)) {
        return;
      }
      if (buttonRef.current?.contains(target) || menuRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    }
    function onKey(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setOpen(false);
      }
    }
    function onScroll(event: Event) {
      const target = event.target;
      if (target instanceof Node && menuRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    }
    window.addEventListener("pointerdown", onPointer);
    window.addEventListener("keydown", onKey);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open]);

  function toggle() {
    if (open) {
      setOpen(false);
      return;
    }
    const rect = buttonRef.current?.getBoundingClientRect();
    if (!rect) {
      return;
    }
    const width = Math.max(rect.width, 300);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const menuHeight = 320;
    const below = rect.bottom + 4;
    const top = below + menuHeight > window.innerHeight - 8 ? Math.max(8, rect.top - 4 - menuHeight) : below;
    setPlace({ top, left, width });
    setQuery("");
    setOpen(true);
  }

  function choose(path: string) {
    onChange(path);
    setOpen(false);
  }

  async function browse() {
    try {
      const picked = await pickProgram({
        multiple: false,
        directory: false,
        title: "Choose the program this rule applies to",
        filters: [{ name: "Programs", extensions: ["exe", "bat", "cmd", "com"] }],
      });
      const path = pickedFolderPath(picked);
      if (path) {
        choose(path);
      }
    } catch (caught) {
      onError(messageOf(caught));
    }
  }

  return (
    <div id={`${id}-picker`} className="relative">
      <button
        id={id}
        ref={buttonRef}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-controls={`${id}-list`}
        aria-haspopup="listbox"
        onClick={toggle}
        className="flex h-8 w-full items-center gap-2 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-left text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400"
      >
        <ProgramGlyph id={`${id}-selected-icon`} src={program.trim() ? selectedIcon : null} />
        <span id={`${id}-selected-label`} className="min-w-0 flex-1 truncate" title={program || "Any program"}>
          {selectedLabel}
        </span>
        <ChevronDown id={`${id}-chevron`} className="size-3.5 shrink-0 text-zinc-500" aria-hidden="true" />
      </button>
      {open ? (
        <div
          id={`${id}-menu`}
          ref={menuRef}
          style={{ top: place.top, left: place.left, width: place.width }}
          className="fixed z-30 flex flex-col overflow-hidden rounded-md border border-zinc-700 bg-zinc-950 shadow-lg"
        >
          <label id={`${id}-search-label`} htmlFor={`${id}-search`} className="sr-only">
            Search programs
          </label>
          <input
            id={`${id}-search`}
            ref={searchRef}
            value={query}
            placeholder="Search programs"
            onChange={(event) => setQuery(event.target.value)}
            className="m-2 h-8 shrink-0 rounded-md border border-zinc-700 bg-zinc-900 px-2 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400"
          />
          <div
            id={`${id}-list`}
            role="listbox"
            aria-label="Programs"
            className="max-h-72 min-h-0 overflow-y-auto overscroll-contain"
          >
            {needle || !allowAny ? null : (
              <button
                id={`${id}-any`}
                type="button"
                role="option"
                aria-selected={program.trim() === ""}
                onClick={() => choose("")}
                className={cn(
                  "flex w-full items-center gap-2 px-2 py-1.5 text-left text-sm",
                  program.trim() === "" ? "bg-zinc-800 text-zinc-100" : "text-zinc-300 hover:bg-zinc-900",
                )}
              >
                <AppWindow id={`${id}-any-icon`} className="size-4 shrink-0 text-zinc-500" aria-hidden="true" />
                <span id={`${id}-any-label`} className="min-w-0 flex-1">
                  <span id={`${id}-any-name`} className="block truncate">
                    Any program
                  </span>
                  <span id={`${id}-any-detail`} className="block truncate text-xs text-zinc-500">
                    The rule applies to every program
                  </span>
                </span>
              </button>
            )}
            {apps === null ? (
              <p id={`${id}-loading`} className="px-2 py-2 text-sm text-zinc-500">
                Reading programs…
              </p>
            ) : loadError ? (
              <p id={`${id}-error`} className="px-2 py-2 text-sm text-red-300">
                {loadError}
              </p>
            ) : shown.length === 0 ? (
              <p id={`${id}-empty`} className="px-2 py-2 text-sm text-zinc-500">
                {options.length === 0 ? "No programs were found." : "No programs match."}
              </p>
            ) : (
              shown.map((option, index) => {
                const key = `${index}-${option.path.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60)}`;
                const active = option.path.toLowerCase() === program.trim().toLowerCase();
                return (
                  <button
                    id={`${id}-option-${key}`}
                    key={option.path}
                    type="button"
                    role="option"
                    aria-selected={active}
                    title={option.path}
                    onClick={() => choose(option.path)}
                    className={cn(
                      "flex w-full items-center gap-2 px-2 py-1.5 text-left text-sm",
                      active ? "bg-zinc-800 text-zinc-100" : "text-zinc-300 hover:bg-zinc-900",
                    )}
                  >
                    <ProgramGlyph id={`${id}-option-${key}-icon`} src={option.icon} />
                    <span id={`${id}-option-${key}-copy`} className="min-w-0 flex-1">
                      <span id={`${id}-option-${key}-name`} className="block truncate">
                        {option.name}
                      </span>
                      <span id={`${id}-option-${key}-path`} className="block truncate text-xs text-zinc-500">
                        {option.publisher ? `${option.publisher} · ${option.path}` : option.path}
                      </span>
                    </span>
                  </button>
                );
              })
            )}
          </div>
          <button
            id={`${id}-browse`}
            type="button"
            onClick={() => void browse()}
            className="flex shrink-0 items-center gap-2 border-t border-zinc-800 px-2 py-2 text-left text-sm text-zinc-200 hover:bg-zinc-900"
          >
            <FolderOpen id={`${id}-browse-icon`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
            <span id={`${id}-browse-label`}>Browse for a program</span>
          </button>
        </div>
      ) : null}
    </div>
  );
}
