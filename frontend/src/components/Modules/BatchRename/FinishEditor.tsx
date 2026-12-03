import { useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type RefObject, type UIEvent } from "react";
import { cn } from "../../../lib/cn";

const PAD_X = 12;
const PAD_Y = 8;
const LINE = 24;

type Mark = {
  line: number;
  column: number;
  anchor: number;
};

type FinishEditorProps = {
  value: string;
  disabled: boolean;
  onChange: (value: string) => void;
  onScroll: (node: HTMLDivElement) => void;
  scrollRef: RefObject<HTMLDivElement | null>;
};

export function FinishEditor({ value, disabled, onChange, onScroll, scrollRef }: FinishEditorProps) {
  const lines = value.split("\n");
  const [marks, setMarks] = useState<Mark[]>([{ line: 0, column: 0, anchor: 0 }]);
  const [focused, setFocused] = useState(false);
  const [blinkOn, setBlinkOn] = useState(true);
  const [charWidth, setCharWidth] = useState(8);
  const marksRef = useRef(marks);
  const emitted = useRef(value);
  const undoStack = useRef<{ text: string; marks: Mark[] }[]>([]);
  const redoStack = useRef<{ text: string; marks: Mark[] }[]>([]);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const measureRef = useRef<HTMLSpanElement>(null);
  const dragLine = useRef<number | null>(null);
  const middleDrag = useRef<{ pointerId: number; startLine: number; before: Mark[] } | null>(null);
  const composing = useRef(false);
  const skipInput = useRef(false);
  marksRef.current = marks;
  const shown = placeMarks(marks, lines);
  const primary = shown[shown.length - 1] ?? { line: 0, column: 0, anchor: 0 };

  useEffect(() => {
    if (!focused || disabled) {
      return;
    }
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    if (media.matches) {
      setBlinkOn(true);
      return;
    }
    const period = 1050;
    const visibleFor = period / 2;
    let timer = 0;
    const tick = () => {
      const phase = performance.now() % period;
      const on = phase < visibleFor;
      setBlinkOn((current) => (current === on ? current : on));
      const wait = on ? visibleFor - phase : period - phase;
      timer = window.setTimeout(tick, Math.max(16, wait));
    };
    tick();
    return () => window.clearTimeout(timer);
  }, [focused, disabled]);

  useEffect(() => {
    const node = measureRef.current;
    if (!node) {
      return;
    }
    const measure = () => {
      const width = node.getBoundingClientRect().width;
      if (width > 0) {
        setCharWidth(width);
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (value === emitted.current) {
      return;
    }
    emitted.current = value;
    undoStack.current = [];
    redoStack.current = [];
    setMarks([{ line: 0, column: 0, anchor: 0 }]);
  }, [value]);

  const commit = (nextLines: string[], nextMarks: Mark[]) => {
    const text = nextLines.join("\n");
    undoStack.current.push({ text: emitted.current, marks: marksRef.current });
    if (undoStack.current.length > 100) {
      undoStack.current.shift();
    }
    redoStack.current = [];
    const placed = placeMarks(nextMarks, nextLines);
    marksRef.current = placed;
    emitted.current = text;
    setMarks(placed);
    onChange(text);
    reveal(scrollRef.current, placed[placed.length - 1] ?? primary, charWidth);
  };

  const insert = (text: string) => {
    if (disabled || text.length === 0) {
      return;
    }
    const edited = mapMarks(lines, shown, (line, mark) => replaceRange(line, mark, text));
    commit(edited.lines, edited.marks);
  };

  const undo = () => {
    const previous = undoStack.current.pop();
    if (!previous) {
      return;
    }
    redoStack.current.push({ text: emitted.current, marks: marksRef.current });
    emitted.current = previous.text;
    marksRef.current = previous.marks;
    setMarks(previous.marks);
    onChange(previous.text);
  };

  const redo = () => {
    const next = redoStack.current.pop();
    if (!next) {
      return;
    }
    undoStack.current.push({ text: emitted.current, marks: marksRef.current });
    emitted.current = next.text;
    marksRef.current = next.marks;
    setMarks(next.marks);
    onChange(next.text);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      return;
    }
    const key = event.key;
    const command = event.ctrlKey || event.metaKey;
    if (command && key.toLowerCase() === "z") {
      event.preventDefault();
      if (event.shiftKey) {
        redo();
      } else {
        undo();
      }
      return;
    }
    if (command && key.toLowerCase() === "y") {
      event.preventDefault();
      redo();
      return;
    }
    if (command && key.toLowerCase() === "a") {
      event.preventDefault();
      setMarks(lines.map((line, lineIndex) => ({ line: lineIndex, column: line.length, anchor: 0 })));
      return;
    }
    if (command && (key.toLowerCase() === "c" || key.toLowerCase() === "x")) {
      event.preventDefault();
      const copied = shown.map((mark) => selectedText(lines[mark.line] ?? "", mark) || (lines[mark.line] ?? "")).join("\n");
      void navigator.clipboard.writeText(copied);
      if (key.toLowerCase() === "x") {
        const edited = mapMarks(lines, shown, (line, mark) =>
          mark.column === mark.anchor ? { line: "", mark: { ...mark, column: 0, anchor: 0 } } : replaceRange(line, mark, ""),
        );
        commit(edited.lines, edited.marks);
      }
      return;
    }
    if (key === "Escape") {
      event.preventDefault();
      setMarks([{ line: primary.line, column: primary.column, anchor: primary.column }]);
      return;
    }
    if (key === "ArrowUp" || key === "ArrowDown") {
      event.preventDefault();
      const direction = key === "ArrowUp" ? -1 : 1;
      if (event.altKey) {
        setMarks(addCursor(shown, lines, direction));
        return;
      }
      const next = shown.map((mark) => moveLine(mark, lines, direction));
      setMarks(next);
      reveal(scrollRef.current, next[next.length - 1] ?? primary, charWidth);
      return;
    }
    if (key === "ArrowLeft" || key === "ArrowRight") {
      event.preventDefault();
      const direction = key === "ArrowLeft" ? -1 : 1;
      setMarks(shown.map((mark) => moveColumn(lines[mark.line] ?? "", mark, direction, event.shiftKey, command)));
      return;
    }
    if (key === "Home" || key === "End") {
      event.preventDefault();
      setMarks(
        shown.map((mark) => {
          const column = key === "Home" ? 0 : (lines[mark.line] ?? "").length;
          return { ...mark, column, anchor: event.shiftKey ? mark.anchor : column };
        }),
      );
      return;
    }
    if (key === "Backspace" || key === "Delete") {
      event.preventDefault();
      const edited = mapMarks(lines, shown, (line, mark) => (key === "Backspace" ? erase(line, mark, -1) : erase(line, mark, 1)));
      commit(edited.lines, edited.marks);
      return;
    }
    if (key === "Enter") {
      event.preventDefault();
      const next = shown.map((mark) => {
        const line = Math.min(lines.length - 1, mark.line + 1);
        return { line, column: 0, anchor: 0 };
      });
      setMarks(dedupe(next));
      reveal(scrollRef.current, next[next.length - 1] ?? primary, charWidth);
    }
  };

  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    event.preventDefault();
    const pasted = event.clipboardData.getData("text").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
    if (!pasted) {
      return;
    }
    const parts = pasted.split("\n");
    if (parts.length === 1) {
      insert(parts[0] ?? "");
      return;
    }
    const start = Math.min(...shown.map((mark) => mark.line));
    const nextLines = lines.slice();
    parts.forEach((part, offset) => {
      const index = start + offset;
      if (index < nextLines.length) {
        nextLines[index] = part;
      }
    });
    const last = Math.min(start + parts.length - 1, nextLines.length - 1);
    commit(nextLines, [{ line: last, column: (nextLines[last] ?? "").length, anchor: (nextLines[last] ?? "").length }]);
  };

  const onInput = (node: HTMLTextAreaElement) => {
    const text = node.value.replace(/\r?\n/g, "");
    node.value = "";
    if (text) {
      insert(text);
    }
  };

  const columnAt = (event: ReactPointerEvent<HTMLDivElement>, text: string) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const column = Math.round((event.clientX - rect.left) / charWidth);
    return Math.max(0, Math.min(text.length, column));
  };

  const focusInput = () => {
    inputRef.current?.focus({ preventScroll: true });
  };

  return (
    <div
      id="rename-finish"
      ref={scrollRef}
      onScroll={(event: UIEvent<HTMLDivElement>) => onScroll(event.currentTarget)}
      className="h-full min-h-0 min-w-0 flex-1 cursor-text overflow-auto bg-zinc-950 font-mono text-sm leading-6 text-zinc-100"
    >
      <div
        id="rename-finish-sheet"
        className="relative min-w-full"
        style={{ padding: `${PAD_Y}px ${PAD_X}px` }}
        onMouseDown={(event) => {
          if (event.button === 1) {
            event.preventDefault();
          }
        }}
        onAuxClick={(event) => {
          if (event.button === 1) {
            event.preventDefault();
          }
        }}
        onPointerDown={(event) => {
          if (event.button !== 1 || disabled) {
            return;
          }
          event.preventDefault();
          event.currentTarget.setPointerCapture(event.pointerId);
          const line = lineAt(event, lines.length);
          const column = columnOnSheet(event, charWidth);
          middleDrag.current = { pointerId: event.pointerId, startLine: line, before: shown };
          setMarks(cursorsAcross(shown, lines, line, line, column));
          focusInput();
        }}
        onPointerMove={(event) => {
          const drag = middleDrag.current;
          if (!drag || drag.pointerId !== event.pointerId) {
            return;
          }
          const scroller = scrollRef.current;
          if (scroller) {
            const bounds = scroller.getBoundingClientRect();
            if (event.clientY > bounds.bottom - LINE) {
              scroller.scrollTop += LINE;
            } else if (event.clientY < bounds.top + LINE) {
              scroller.scrollTop -= LINE;
            }
          }
          const line = lineAt(event, lines.length);
          const column = columnOnSheet(event, charWidth);
          setMarks(cursorsAcross(drag.before, lines, drag.startLine, line, column));
        }}
        onPointerUp={(event) => {
          if (middleDrag.current?.pointerId === event.pointerId) {
            middleDrag.current = null;
          }
        }}
        onPointerCancel={(event) => {
          if (middleDrag.current?.pointerId === event.pointerId) {
            middleDrag.current = null;
          }
        }}
      >
        <span id="rename-finish-measure" ref={measureRef} aria-hidden="true" className="pointer-events-none absolute font-mono text-sm opacity-0">
          0
        </span>
        {lines.map((line, lineIndex) => {
          const lineMarks = shown.filter((mark) => mark.line === lineIndex);
          return (
            <div
              id={`rename-finish-line-${lineIndex}`}
              key={lineIndex}
              className="relative h-6 w-max min-w-full whitespace-pre"
              onPointerDown={(event) => {
                if (event.button !== 0 || disabled) {
                  return;
                }
                event.preventDefault();
                event.currentTarget.setPointerCapture(event.pointerId);
                dragLine.current = lineIndex;
                const column = columnAt(event, line);
                if (event.altKey) {
                  const mark = { line: lineIndex, column, anchor: column };
                  const exists = shown.some((item) => item.line === mark.line && item.column === mark.column && item.anchor === mark.anchor);
                  dragLine.current = exists ? null : lineIndex;
                  setMarks(toggleMark(shown, mark));
                  focusInput();
                  return;
                }
                if (event.shiftKey && primary.line === lineIndex) {
                  setMarks([...shown.slice(0, -1), { ...primary, column }]);
                  focusInput();
                  return;
                }
                setMarks([{ line: lineIndex, column, anchor: column }]);
                focusInput();
              }}
              onPointerMove={(event) => {
                if (dragLine.current !== lineIndex || !event.currentTarget.hasPointerCapture(event.pointerId)) {
                  return;
                }
                const column = columnAt(event, line);
                setMarks((current) => {
                  const visible = placeMarks(current, lines);
                  const latest = visible[visible.length - 1];
                  if (!latest || latest.line !== lineIndex) {
                    return current;
                  }
                  const next = visible.slice();
                  next[next.length - 1] = { ...latest, column };
                  return next;
                });
              }}
              onPointerUp={() => {
                dragLine.current = null;
              }}
            >
              <span id={`rename-finish-text-${lineIndex}`} className="relative z-10">
                {line}
              </span>
              {lineMarks.map((mark, index) => {
                const from = Math.min(mark.column, mark.anchor);
                const to = Math.max(mark.column, mark.anchor);
                return (
                  <span id={`rename-finish-mark-${lineIndex}-${index}`} key={`${mark.column}-${mark.anchor}-${index}`}>
                    {from !== to ? (
                      <span
                        id={`rename-finish-selection-${lineIndex}-${index}`}
                        className="absolute top-0 z-0 h-6 bg-sky-500/35"
                        style={{ left: from * charWidth, width: (to - from) * charWidth }}
                      />
                    ) : null}
                    {focused ? (
                      <span
                        id={`rename-finish-caret-${lineIndex}-${index}`}
                        className={cn("pointer-events-none absolute top-0 z-20 h-6 w-px bg-sky-200", disabled && "hidden")}
                        style={{ left: mark.column * charWidth, opacity: blinkOn ? 1 : 0 }}
                      />
                    ) : null}
                  </span>
                );
              })}
            </div>
          );
        })}
        <textarea
          id="rename-finish-input"
          ref={inputRef}
          wrap="off"
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
          aria-label="Finished names"
          aria-multiline="true"
          disabled={disabled}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          onCompositionStart={() => {
            composing.current = true;
          }}
          onCompositionEnd={(event) => {
            composing.current = false;
            skipInput.current = true;
            onInput(event.currentTarget);
          }}
          onInput={(event) => {
            if (composing.current) {
              return;
            }
            if (skipInput.current) {
              skipInput.current = false;
              event.currentTarget.value = "";
              return;
            }
            onInput(event.currentTarget);
          }}
          className="absolute z-30 m-0 h-6 w-px resize-none overflow-hidden border-0 bg-transparent p-0 text-transparent outline-none"
          style={{
            left: PAD_X + primary.column * charWidth,
            top: PAD_Y + primary.line * LINE,
            caretColor: "transparent",
          }}
        />
      </div>
    </div>
  );
}

function lineAt(event: ReactPointerEvent<HTMLDivElement>, count: number) {
  const rect = event.currentTarget.getBoundingClientRect();
  const index = Math.floor((event.clientY - rect.top - PAD_Y) / LINE);
  return Math.max(0, Math.min(Math.max(count - 1, 0), index));
}

function columnOnSheet(event: ReactPointerEvent<HTMLDivElement>, charWidth: number) {
  const rect = event.currentTarget.getBoundingClientRect();
  return Math.max(0, Math.round((event.clientX - rect.left - PAD_X) / charWidth));
}

function cursorsAcross(before: Mark[], lines: string[], from: number, to: number, column: number) {
  const start = Math.min(from, to);
  const end = Math.max(from, to);
  const added: Mark[] = [];
  for (let line = start; line <= end; line += 1) {
    const clamped = Math.max(0, Math.min((lines[line] ?? "").length, column));
    added.push({ line, column: clamped, anchor: clamped });
  }
  const current = added.find((mark) => mark.line === to) ?? added[added.length - 1];
  const rest = added.filter((mark) => mark !== current);
  return dedupe(current ? [...before, ...rest, current] : before);
}

function reveal(scroller: HTMLDivElement | null, mark: Mark, charWidth: number) {
  if (!scroller) {
    return;
  }
  const top = PAD_Y + mark.line * LINE;
  const bottom = top + LINE;
  if (top < scroller.scrollTop) {
    scroller.scrollTop = top;
  } else if (bottom > scroller.scrollTop + scroller.clientHeight) {
    scroller.scrollTop = bottom - scroller.clientHeight;
  }
  const left = PAD_X + mark.column * charWidth;
  const right = left + charWidth;
  if (left < scroller.scrollLeft) {
    scroller.scrollLeft = Math.max(0, left - PAD_X);
  } else if (right > scroller.scrollLeft + scroller.clientWidth) {
    scroller.scrollLeft = right - scroller.clientWidth + PAD_X;
  }
}

function placeMarks(marks: Mark[], lines: string[]) {
  const count = Math.max(lines.length, 1);
  const next = marks
    .filter((mark) => mark.line >= 0 && mark.line < count)
    .map((mark) => {
      const text = lines[mark.line] ?? "";
      return {
        line: mark.line,
        column: Math.max(0, Math.min(text.length, mark.column)),
        anchor: Math.max(0, Math.min(text.length, mark.anchor)),
      };
    });
  return dedupe(next.length > 0 ? next : [{ line: 0, column: 0, anchor: 0 }]);
}

function dedupe(marks: Mark[]) {
  const seen = new Set<string>();
  const next: Mark[] = [];
  for (let index = marks.length - 1; index >= 0; index -= 1) {
    const mark = marks[index];
    if (!mark) {
      continue;
    }
    const key = `${mark.line}:${mark.column}:${mark.anchor}`;
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    next.push(mark);
  }
  next.reverse();
  return next.length > 0 ? next : [{ line: 0, column: 0, anchor: 0 }];
}

function toggleMark(marks: Mark[], mark: Mark) {
  const existing = marks.findIndex((item) => item.line === mark.line && item.column === mark.column && item.anchor === mark.anchor);
  if (existing >= 0 && marks.length > 1) {
    return marks.filter((_, index) => index !== existing);
  }
  if (existing >= 0) {
    return marks;
  }
  return [...marks, mark];
}

function addCursor(marks: Mark[], lines: string[], direction: -1 | 1) {
  const primary = marks[marks.length - 1];
  if (!primary) {
    return marks;
  }
  const line = primary.line + direction;
  if (line < 0 || line >= lines.length) {
    return marks;
  }
  const column = Math.min(primary.column, (lines[line] ?? "").length);
  return toggleMark(marks, { line, column, anchor: column });
}

function moveLine(mark: Mark, lines: string[], direction: -1 | 1): Mark {
  const line = Math.max(0, Math.min(lines.length - 1, mark.line + direction));
  const column = Math.min(mark.column, (lines[line] ?? "").length);
  return { line, column, anchor: column };
}

function moveColumn(line: string, mark: Mark, direction: -1 | 1, shift: boolean, word: boolean): Mark {
  if (!shift && mark.column !== mark.anchor) {
    const edge = direction < 0 ? Math.min(mark.column, mark.anchor) : Math.max(mark.column, mark.anchor);
    return { ...mark, column: edge, anchor: edge };
  }
  const column = word ? wordColumn(line, mark.column, direction) : Math.max(0, Math.min(line.length, mark.column + direction));
  return { ...mark, column, anchor: shift ? mark.anchor : column };
}

function wordColumn(line: string, column: number, direction: -1 | 1) {
  if (direction < 0) {
    let index = Math.max(0, column - 1);
    while (index > 0 && line[index - 1] !== " ") {
      index -= 1;
    }
    return index;
  }
  let index = column;
  while (index < line.length && line[index] !== " ") {
    index += 1;
  }
  while (index < line.length && line[index] === " ") {
    index += 1;
  }
  return index;
}

function selectedText(line: string, mark: Mark) {
  const from = Math.min(mark.column, mark.anchor);
  const to = Math.max(mark.column, mark.anchor);
  return line.slice(from, to);
}

function replaceRange(line: string, mark: Mark, text: string) {
  const from = Math.min(mark.column, mark.anchor);
  const to = Math.max(mark.column, mark.anchor);
  const next = line.slice(0, from) + text + line.slice(to);
  const column = from + text.length;
  return { line: next, mark: { line: mark.line, column, anchor: column } };
}

function erase(line: string, mark: Mark, direction: -1 | 1) {
  if (mark.column !== mark.anchor) {
    return replaceRange(line, mark, "");
  }
  if (direction < 0) {
    if (mark.column === 0) {
      return { line, mark };
    }
    return replaceRange(line, { ...mark, anchor: mark.column - 1 }, "");
  }
  if (mark.column >= line.length) {
    return { line, mark };
  }
  return replaceRange(line, { ...mark, anchor: mark.column + 1 }, "");
}

function mapMarks(lines: string[], marks: Mark[], edit: (line: string, mark: Mark) => { line: string; mark: Mark }) {
  const nextLines = lines.slice();
  const result = marks.slice();
  const grouped = new Map<number, number[]>();
  marks.forEach((mark, index) => {
    const group = grouped.get(mark.line) ?? [];
    group.push(index);
    grouped.set(mark.line, group);
  });
  for (const [lineIndex, group] of grouped) {
    let text = nextLines[lineIndex] ?? "";
    const ordered = group.slice().sort((left, right) => {
      const leftMark = marks[left];
      const rightMark = marks[right];
      return Math.max(rightMark?.column ?? 0, rightMark?.anchor ?? 0) - Math.max(leftMark?.column ?? 0, leftMark?.anchor ?? 0);
    });
    for (const index of ordered) {
      const mark = marks[index];
      if (!mark) {
        continue;
      }
      const changed = edit(text, mark);
      text = changed.line;
      result[index] = changed.mark;
    }
    nextLines[lineIndex] = text;
  }
  return { lines: nextLines, marks: dedupe(result) };
}
