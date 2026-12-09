import { useCallback, useLayoutEffect, useMemo, useRef, type CSSProperties } from "react";
import type { TerminalScriptExtension } from "../../../../../types/app";
import { cn } from "../../../lib/cn";
import { highlightScript, type ScriptTokenKind } from "./script-highlight";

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

// Shared with the textarea so the caret stays on the colored glyphs.
const LAYER =
  "m-0 box-border overflow-x-hidden overflow-y-auto whitespace-pre-wrap break-words border-0 p-2 font-mono text-xs leading-relaxed outline-none [scrollbar-gutter:stable] [tab-size:4]";

const EDITOR_STYLE: CSSProperties = {
  fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace',
  fontVariantLigatures: "none",
  fontFeatureSettings: '"liga" 0, "calt" 0',
  tabSize: 4,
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
        onChange={(event) => onChange(event.target.value)}
        onScroll={syncScroll}
      />
      <pre
        id={`${id}-highlight`}
        ref={layerRef}
        aria-hidden="true"
        className={cn(LAYER, "pointer-events-none absolute inset-0 z-0 select-none bg-transparent text-zinc-100")}
        style={EDITOR_STYLE}
      >
        {value.length === 0 ? (
          <span id={`${id}-placeholder`} className="text-zinc-500">
            {placeholder}
          </span>
        ) : (
          tokens.map((token, index) => (
            <span id={`${id}-token-${index}`} key={index} className={TOKEN_CLASS[token.kind]}>
              {token.text}
            </span>
          ))
        )}
      </pre>
    </div>
  );
}
