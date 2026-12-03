import { useCallback, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import type { RuleProblem } from "../../../../../types/storage";
import { cn } from "../../../lib/cn";

const WIDTH_KEY = "ce-desktop-tools.deep-search.ignore-width";
const DEFAULT_WIDTH = 320;
const MIN_WIDTH = 220;
const MAX_WIDTH = 640;
const KEYBOARD_STEP = 16;

type Props = {
  text: string;
  problems: RuleProblem[];
  onChange: (text: string) => void;
};

/** Lines that do something: not blank and not a `#` note. */
export function countIgnoreLines(text: string) {
  return text.split("\n").filter((line) => {
    const trimmed = line.trim();
    return trimmed.length > 0 && !trimmed.startsWith("#");
  }).length;
}

function clampWidth(value: number) {
  return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)));
}

function readWidth() {
  try {
    const raw = localStorage.getItem(WIDTH_KEY);
    if (!raw) {
      return DEFAULT_WIDTH;
    }
    const parsed = Number(raw);
    return Number.isFinite(parsed) ? clampWidth(parsed) : DEFAULT_WIDTH;
  } catch {
    return DEFAULT_WIDTH;
  }
}

function writeWidth(width: number) {
  try {
    localStorage.setItem(WIDTH_KEY, String(width));
  } catch {
    // The resized width still applies for this session.
  }
}

export function IgnorePanel({ text, problems, onChange }: Props) {
  const [width, setWidth] = useState(readWidth);
  const widthRef = useRef(width);
  const drag = useRef<{ pointerId: number; startX: number; startWidth: number } | null>(null);

  const applyWidth = useCallback((next: number) => {
    const clamped = clampWidth(next);
    widthRef.current = clamped;
    setWidth(clamped);
    return clamped;
  }, []);

  const onPointerDown = useCallback((event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: widthRef.current,
    };
  }, []);

  const onPointerMove = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      const active = drag.current;
      if (!active || active.pointerId !== event.pointerId) {
        return;
      }
      applyWidth(active.startWidth + active.startX - event.clientX);
    },
    [applyWidth],
  );

  const endDrag = useCallback((event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current;
    if (!active || active.pointerId !== event.pointerId) {
      return;
    }
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    writeWidth(widthRef.current);
  }, []);

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLDivElement>) => {
      const next =
        event.key === "ArrowLeft"
          ? widthRef.current + KEYBOARD_STEP
          : event.key === "ArrowRight"
            ? widthRef.current - KEYBOARD_STEP
            : event.key === "Home"
              ? MIN_WIDTH
              : event.key === "End"
                ? MAX_WIDTH
                : null;
      if (next === null) {
        return;
      }
      event.preventDefault();
      writeWidth(applyWidth(next));
    },
    [applyWidth],
  );

  const onDoubleClick = useCallback(() => {
    writeWidth(applyWidth(DEFAULT_WIDTH));
  }, [applyWidth]);

  return (
    <div id="deep-search-ignore-shell" style={{ width }} className="relative flex shrink-0">
      <div
        id="deep-search-ignore-resize"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize ignore panel"
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={MAX_WIDTH}
        aria-valuenow={width}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onKeyDown={onKeyDown}
        onDoubleClick={onDoubleClick}
        className="group absolute inset-y-0 -left-1.5 z-10 w-3 cursor-col-resize touch-none focus-visible:outline focus-visible:outline-sky-500"
      >
        <span
          id="deep-search-ignore-resize-grip"
          className="pointer-events-none absolute inset-y-0 left-1.5 w-px bg-transparent group-hover:bg-sky-500 group-focus-visible:bg-sky-500"
        />
      </div>
      <aside
        id="deep-search-ignore"
        className="flex min-h-0 min-w-0 flex-1 flex-col border-l border-zinc-800 bg-zinc-950"
        aria-label="Ignore rules"
      >
        <div id="deep-search-ignore-header" className="border-b border-zinc-800 px-2 py-1.5">
          <h2 id="deep-search-ignore-title" className="text-xs font-medium text-zinc-300">
            Ignore
          </h2>
          <p id="deep-search-ignore-summary" className="mt-0.5 text-[11px] leading-4 text-zinc-500">
            One pattern per line, like a .gitignore. A line without a drive starts at each drive. A trailing / matches
            folders only. # is a note, and ! brings a path back.
          </p>
        </div>
        <div id="deep-search-ignore-editor" className="flex min-h-0 flex-1 flex-col gap-1.5 p-2">
          <label id="deep-search-ignore-text-label" htmlFor="deep-search-ignore-text" className="sr-only">
            Ignore rules
          </label>
          <textarea
            id="deep-search-ignore-text"
            value={text}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            placeholder={"# Leave these out of every search\nnode_modules/\n*.log\nC:\\Windows\\Temp\\"}
            onChange={(event) => onChange(event.target.value)}
            className={cn(
              "min-h-0 flex-1 resize-none rounded-md border bg-zinc-950 p-2 font-mono text-xs leading-relaxed text-zinc-100 outline-none focus:border-sky-500",
              problems.length > 0 ? "border-amber-700" : "border-zinc-700",
            )}
          />
          {problems.length > 0 ? (
            <ul id="deep-search-ignore-problems" className="max-h-24 overflow-auto text-[11px] leading-4 text-amber-400">
              {problems.map((problem, index) => (
                <li id={`deep-search-ignore-problem-${index}`} key={`${problem.line}-${index}`}>
                  {problem.line > 0 ? `Line ${problem.line}` : "Rules"}
                  {problem.text ? (
                    <code
                      id={`deep-search-ignore-problem-${index}-text`}
                      className="mx-1 rounded bg-zinc-800 px-1 text-zinc-200"
                    >
                      {problem.text}
                    </code>
                  ) : null}
                  {problem.message} It is ignored.
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      </aside>
    </div>
  );
}
