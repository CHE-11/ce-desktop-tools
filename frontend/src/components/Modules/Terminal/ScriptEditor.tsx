import { useCallback, useLayoutEffect, useMemo, useRef, type CSSProperties, type ReactNode } from "react";
import type { TerminalScriptExtension } from "../../../../../types/app";
import { cn } from "../../../lib/cn";
import { highlightScript, type ScriptTokenKind } from "./script-highlight";
import { toggleScriptComment } from "./script-comment";

const TOKEN_CLASS: Record<ScriptTokenKind, string> = {
  text: "text-zinc-100",
  comment: "text-zinc-500",
  string: "text-emerald-300",
  keyword: "text-violet-300",
  command: "text-sky-400",
  variable: "text-sky-300",
  number: "text-amber-300",
  parameter: "text-amber-200",
  type: "text-amber-200",
  label: "text-amber-300",
  operator: "text-zinc-300",
  escape: "text-amber-200",
};

const PAD = "calc(var(--spacing) * 2)";
const LAYER = "outline-none";

// Inline on purpose. Unlayered `textarea { font: inherit }` and
// `* { scrollbar-gutter: auto }` beat Tailwind, so the caret would sit on
// different boxes than these glyphs. Both layers reserve one scrollbar gutter
// so wrapped lines break at the same column.
const EDITOR_STYLE: CSSProperties = {
  boxSizing: "border-box",
  margin: 0,
  border: 0,
  paddingTop: PAD,
  paddingRight: PAD,
  paddingBottom: PAD,
  paddingLeft: PAD,
  appearance: "none",
  overflowX: "hidden",
  overflowY: "auto",
  scrollbarGutter: "stable",
  fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace',
  fontSize: "0.75rem",
  fontStyle: "normal",
  fontWeight: 400,
  lineHeight: "1.25rem",
  letterSpacing: "0px",
  wordSpacing: "0px",
  fontKerning: "none",
  fontVariantLigatures: "none",
  fontFeatureSettings: '"liga" 0, "calt" 0',
  textIndent: 0,
  tabSize: 4,
  whiteSpace: "pre-wrap",
  overflowWrap: "break-word",
  wordBreak: "normal",
};

type Props = {
  id: string;
  value: string;
  extension: TerminalScriptExtension;
  placeholder: string;
  onChange: (value: string) => void;
};

export function ScriptEditor({ id, value, extension, placeholder, onChange }: Props) {
  const frameRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const layerRef = useRef<HTMLPreElement>(null);
  const tokens = useMemo(() => highlightScript(value, extension), [value, extension]);
  // Array children, plus a trailing newline. JSX indentation would be painted
  // as script text, and pre-wrap drops one final newline that the textarea keeps.
  const highlighted: ReactNode[] =
    value.length === 0
      ? [
          <span id={`${id}-placeholder`} key="placeholder" className="text-zinc-500" children={placeholder} />,
          "\n",
        ]
      : [
          ...tokens.map((token, index) => (
            <span id={`${id}-token-${index}`} key={index} className={TOKEN_CLASS[token.kind]} children={token.text} />
          )),
          "\n",
        ];

  const syncScroll = useCallback(() => {
    const area = areaRef.current;
    const layer = layerRef.current;
    if (!area || !layer) {
      return;
    }
    layer.scrollTop = area.scrollTop;
    layer.scrollLeft = area.scrollLeft;
  }, []);

  useLayoutEffect(() => {
    syncScroll();
  }, [syncScroll, tokens]);

  useLayoutEffect(() => {
    const frame = frameRef.current;
    if (!frame || typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(() => syncScroll());
    observer.observe(frame);
    return () => observer.disconnect();
  }, [syncScroll]);

  return (
    <div
      id={`${id}-frame`}
      ref={frameRef}
      className="relative min-h-0 flex-1 overflow-hidden rounded-md border border-zinc-700 bg-zinc-950 focus-within:border-sky-500"
    >
      <textarea
        id={id}
        ref={areaRef}
        className={cn(
          LAYER,
          "absolute inset-0 z-10 resize-none bg-transparent text-transparent caret-zinc-100",
          "placeholder:text-transparent selection:bg-sky-500/30 selection:text-transparent",
          "[-webkit-text-fill-color:transparent] [&::selection]:[-webkit-text-fill-color:transparent]",
        )}
        style={EDITOR_STYLE}
        placeholder={placeholder}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        wrap="soft"
        value={value}
        aria-keyshortcuts="Control+/"
        onKeyDown={(event) => {
          if (!event.ctrlKey || event.altKey || event.shiftKey || event.metaKey ||
              (event.key !== "/" && event.code !== "Slash") || event.nativeEvent.isComposing) {
            return;
          }
          event.preventDefault();
          event.stopPropagation();
          if (event.repeat) return;
          const area = event.currentTarget;
          const direction = area.selectionDirection;
          const edit = toggleScriptComment(area.value, area.selectionStart, area.selectionEnd, extension);
          area.setRangeText(edit.text, edit.start, edit.end);
          area.setSelectionRange(edit.anchor, edit.focus, direction);
          onChange(area.value);
        }}
        onChange={(event) => onChange(event.target.value)}
        onScroll={syncScroll}
      />
      <pre
        id={`${id}-highlight`}
        ref={layerRef}
        aria-hidden="true"
        className={cn(LAYER, "pointer-events-none absolute inset-0 z-0 select-none bg-transparent text-zinc-100")}
        style={EDITOR_STYLE}
        children={highlighted}
      />
    </div>
  );
}
