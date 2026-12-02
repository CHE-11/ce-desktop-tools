import { listen } from "@tauri-apps/api/event";
import { Bold, Copy, Eye, Italic, List, Lock, Redo2, RemoveFormatting, RotateCcw, Save, Trash2, Underline, Undo2 } from "lucide-react";
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode, type RefObject } from "react";
import type { Clip, ClipboardState } from "../../../../../types/clipboard";
import { clipboardClear, clipboardClearWindows, clipboardCopy, clipboardDelete, clipboardPlace, clipboardState, clipboardUpdate } from "../../../lib/clipboard-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { Button } from "../../Button";
import { VaultLock } from "../../VaultLock";

type ClipboardProps = {
  settingsFolder: string;
  locked: boolean;
  needsPin: boolean;
  busy: boolean;
  focusNonce: number;
  onOpenSettings: () => void;
  onCreatePin: (pin: string) => Promise<void>;
  onUnlock: (pin: string) => Promise<void>;
  onLock: () => void | Promise<void>;
};

type EditorMode = "rich" | "html" | "plain";

export function Clipboard({ settingsFolder, locked, needsPin, busy, focusNonce, onOpenSettings, onCreatePin, onUnlock, onLock }: ClipboardProps) {
  const [history, setHistory] = useState<ClipboardState>({ locked: true, clips: [], error: null });
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draftText, setDraftText] = useState("");
  const [draftHtml, setDraftHtml] = useState("");
  const [mode, setMode] = useState<EditorMode>("plain");
  const [richStamp, setRichStamp] = useState(0);
  const [listWidth, setListWidth] = useState(440);
  const [saving, setSaving] = useState(false);
  const editing = useRef(false);
  const loaded = useRef("");
  const splitRef = useRef<HTMLDivElement>(null);
  const drag = useRef<{ startX: number; startWidth: number } | null>(null);
  const richRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    void clipboardState()
      .then((next) => {
        if (!cancelled) {
          setHistory(next);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setError(messageOf(caught));
        }
      });
    const subscription = listen<ClipboardState>("clipboard-changed", (event) => {
      setHistory(event.payload);
    });
    return () => {
      cancelled = true;
      void subscription.then((stop) => stop());
    };
  }, []);

  const selected = history.clips.find((clip) => clip.id === selectedId) ?? null;
  const needle = query.trim().toLowerCase();
  const shown = needle ? history.clips.filter((clip) => clip.text.toLowerCase().includes(needle)) : history.clips;
  const dirty = selected !== null && (selected.text !== draftText || selected.html !== draftHtml);

  useEffect(() => {
    if (!selectedId) {
      return;
    }
    const clip = history.clips.find((item) => item.id === selectedId);
    if (!clip) {
      setSelectedId(null);
      setDraftText("");
      setDraftHtml("");
      loaded.current = "";
      return;
    }
    const key = clipKey(clip);
    if (editing.current || loaded.current === key) {
      return;
    }
    loaded.current = key;
    setDraftText(clip.text);
    setDraftHtml(clip.html);
    setRichStamp((stamp) => stamp + 1);
  }, [history.clips, selectedId]);

  function view(clip: Clip) {
    editing.current = false;
    loaded.current = clipKey(clip);
    setSelectedId(clip.id);
    setDraftText(clip.text);
    setDraftHtml(clip.html);
    setMode(clip.html ? "rich" : "plain");
    setRichStamp((stamp) => stamp + 1);
  }

  function readEditor(): { text: string; html: string } {
    if (mode === "rich" && richRef.current) {
      return {
        text: richRef.current.innerText.replace(/\u00a0/g, " "),
        html: richRef.current.innerHTML,
      };
    }
    if (mode === "html") {
      return { text: textFromHtml(draftHtml), html: draftHtml };
    }
    return { text: draftText, html: draftHtml };
  }

  async function save() {
    if (!selected || saving) {
      return;
    }
    const nextDraft = readEditor();
    const text = nextDraft.text.trim();
    if (!text) {
      setError("A clip needs some text.");
      return;
    }
    setSaving(true);
    try {
      const next = await clipboardUpdate(selected.id, text, mode === "plain" && nextDraft.text !== selected.text ? "" : nextDraft.html);
      editing.current = false;
      setHistory(next);
      const saved = next.clips.find((clip) => clip.id === selected.id);
      if (saved) {
        loaded.current = clipKey(saved);
        setDraftText(saved.text);
        setDraftHtml(saved.html);
        setRichStamp((stamp) => stamp + 1);
      }
      setError(null);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setSaving(false);
    }
  }

  function revert() {
    if (!selected) {
      return;
    }
    editing.current = false;
    loaded.current = clipKey(selected);
    setDraftText(selected.text);
    setDraftHtml(selected.html);
    setMode(selected.html ? "rich" : "plain");
    setRichStamp((stamp) => stamp + 1);
  }

  async function copyDraft() {
    const nextDraft = readEditor();
    try {
      await clipboardPlace(nextDraft.text, nextDraft.html);
      setError(null);
    } catch (caught) {
      setError(messageOf(caught));
    }
  }

  function onResizeDown(event: ReactPointerEvent<HTMLDivElement>) {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { startX: event.clientX, startWidth: listWidth };
  }

  function onResizeMove(event: ReactPointerEvent<HTMLDivElement>) {
    const active = drag.current;
    const parent = splitRef.current;
    if (!active || !parent) {
      return;
    }
    const bounds = parent.getBoundingClientRect();
    const next = active.startWidth + event.clientX - active.startX;
    const max = Math.max(240, bounds.width - 280);
    setListWidth(Math.min(Math.max(next, 220), max));
  }

  return (
    <section id="clipboard-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="clipboard-header" className="flex items-center justify-between gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="clipboard-heading" className="min-w-0">
          <h1 id="clipboard-title" className="text-base font-semibold text-zinc-100">
            Clipboard
          </h1>
          <p id="clipboard-file" className="mt-1 text-xs text-zinc-500">
            Recent copies, including rich text when the clipboard has it. Saved in clipboard.json.
          </p>
        </div>
        <div id="clipboard-actions" className="flex shrink-0 flex-wrap items-center justify-end gap-2">
          <Button
            id="clipboard-clear-windows"
            variant="outline"
            size="sm"
            disabled={busy}
            title="Empty the Windows clipboard"
            onClick={() => void clipboardClearWindows().catch((caught) => setError(messageOf(caught)))}
          >
            <span id="clipboard-clear-windows-label">Clear Windows Clipboard</span>
          </Button>
          <Button
            id="clipboard-clear-tools"
            variant="outline"
            size="sm"
            disabled={busy || locked || needsPin || settingsFolder.length === 0 || history.clips.length === 0}
            title="Delete every saved clip"
            onClick={() => void clipboardClear().then(setHistory).catch((caught) => setError(messageOf(caught)))}
          >
            <span id="clipboard-clear-tools-label">Clear Tools Clipboard</span>
          </Button>
          {settingsFolder.length === 0 ? (
            <Button id="clipboard-folder" variant="outline" disabled={busy} onClick={onOpenSettings}>
              <span id="clipboard-folder-label">Choose settings folder</span>
            </Button>
          ) : null}
          <VaultLock
            locked={locked}
            needsPin={needsPin}
            busy={busy}
            focusNonce={focusNonce}
            compact
            pending={locked && !needsPin}
            onCreate={onCreatePin}
            onUnlock={onUnlock}
            onLock={onLock}
          />
        </div>
      </header>
      {history.error || error ? (
        <p id="clipboard-error" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {history.error || error}
        </p>
      ) : null}
      {settingsFolder.length === 0 ? (
        <div id="clipboard-empty-folder" className="flex flex-1 flex-col items-start justify-center gap-3 px-4">
          <p id="clipboard-empty-folder-copy" className="max-w-md text-sm leading-5 text-zinc-400">
            Choose a settings folder. Clipboard history uses the same PIN as text expansion.
          </p>
          <Button id="clipboard-choose" variant="primary" disabled={busy} onClick={onOpenSettings}>
            <span id="clipboard-choose-label">Choose settings folder</span>
          </Button>
        </div>
      ) : locked || needsPin ? (
        <div id="clipboard-locked" className="flex h-full w-full flex-col items-center justify-center gap-2">
          <Lock id="clipboard-locked-icon" className="size-10 text-zinc-400" />
          <h2 id="clipboard-locked-title">Clipboard Locked</h2>
          <p id="clipboard-locked-message" className="text-sm text-zinc-400">
            Enter the PIN to unlock it.
          </p>
        </div>
      ) : (
        <div id="clipboard-split" ref={splitRef} className="flex min-h-0 flex-1">
          <div id="clipboard-list" style={{ width: listWidth }} className="flex min-h-0 shrink-0 flex-col">
            <div id="clipboard-toolbar" className="flex items-center gap-2 border-b border-zinc-800 px-3 py-2">
              <label id="clipboard-search-label" htmlFor="clipboard-search" className="sr-only">
                Search clips
              </label>
              <input
                id="clipboard-search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="Search copied text"
                autoComplete="off"
                spellCheck={false}
                className="h-7 min-w-0 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none focus:border-sky-500"
              />
              <p id="clipboard-count" className="shrink-0 text-xs text-zinc-500 tabular-nums">
                {shown.length === history.clips.length ? `${history.clips.length} clips` : `${shown.length} of ${history.clips.length}`}
              </p>
            </div>
            <div id="clipboard-scroll" className="min-h-0 flex-1 overflow-auto">
              <table id="clipboard-table" className="w-full border-collapse text-left text-sm">
                <thead id="clipboard-table-head" className="sticky top-0 z-10 bg-zinc-900">
                  <tr id="clipboard-columns">
                    <th id="clipboard-col-text" className="border-b border-zinc-800 px-3 py-2 text-xs font-medium text-zinc-400">
                      Text
                    </th>
                    <th id="clipboard-col-actions" className="w-24 border-b border-zinc-800 px-2 py-2 text-right text-xs font-medium text-zinc-400">
                      Actions
                    </th>
                  </tr>
                </thead>
                <tbody id="clipboard-body">
                  {shown.length === 0 ? (
                    <tr id="clipboard-empty">
                      <td id="clipboard-empty-cell" colSpan={2} className="px-3 py-8 text-sm text-zinc-500">
                        {history.clips.length === 0 ? "Copies will show up here." : "No clips match this search."}
                      </td>
                    </tr>
                  ) : (
                    shown.map((clip, index) => {
                      const rowId = domId(clip.id) || `row-${index}`;
                      const preview = clip.text.replace(/\s+/g, " ");
                      const active = clip.id === selectedId;
                      return (
                        <tr
                          id={`clipboard-row-${rowId}`}
                          key={clip.id}
                          className={cn("border-b border-zinc-800 hover:bg-zinc-900/80", active && "bg-sky-950/50")}
                        >
                          <td id={`clipboard-text-cell-${rowId}`} className="px-1 py-1">
                            <button
                              id={`clipboard-open-${rowId}`}
                              type="button"
                              title={clip.text}
                              onClick={() => view(clip)}
                              className="flex w-full min-w-0 items-center gap-2 rounded px-2 py-1 text-left text-sm text-zinc-200 hover:bg-zinc-800"
                            >
                              <span id={`clipboard-open-label-${rowId}`} className="min-w-0 flex-1 truncate">
                                {preview}
                              </span>
                              {clip.html ? (
                                <span id={`clipboard-rich-badge-${rowId}`} className="shrink-0 rounded bg-sky-950 px-1.5 py-0.5 text-[10px] font-medium text-sky-300">
                                  Rich
                                </span>
                              ) : null}
                            </button>
                          </td>
                          <td id={`clipboard-actions-${rowId}`} className="px-1 py-1">
                            <div id={`clipboard-actions-row-${rowId}`} className="flex items-center justify-end">
                              <button
                                id={`clipboard-view-${rowId}`}
                                type="button"
                                title="View"
                                aria-label="View clip"
                                onClick={() => view(clip)}
                                className="inline-flex size-7 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                              >
                                <Eye id={`clipboard-view-icon-${rowId}`} className="size-3.5" aria-hidden="true" />
                              </button>
                              <button
                                id={`clipboard-copy-${rowId}`}
                                type="button"
                                title="Copy"
                                aria-label="Copy clip"
                                onClick={() => void clipboardCopy(clip.id).catch((caught) => setError(messageOf(caught)))}
                                className="inline-flex size-7 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                              >
                                <Copy id={`clipboard-copy-icon-${rowId}`} className="size-3.5" aria-hidden="true" />
                              </button>
                              <button
                                id={`clipboard-delete-${rowId}`}
                                type="button"
                                title="Delete"
                                aria-label="Delete clip"
                                onClick={() => void clipboardDelete(clip.id).then(setHistory).catch((caught) => setError(messageOf(caught)))}
                                className="inline-flex size-7 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-red-300"
                              >
                                <Trash2 id={`clipboard-delete-icon-${rowId}`} className="size-3.5" aria-hidden="true" />
                              </button>
                            </div>
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            </div>
          </div>
          <div
            id="clipboard-resizer"
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize clipboard list"
            onPointerDown={onResizeDown}
            onPointerMove={onResizeMove}
            onPointerUp={() => {
              drag.current = null;
            }}
            className="w-1.5 shrink-0 cursor-col-resize bg-zinc-800 hover:bg-sky-600"
          />
          <ClipEditor
            clip={selected}
            draftText={draftText}
            draftHtml={draftHtml}
            mode={mode}
            richStamp={richStamp}
            richRef={richRef}
            saving={saving}
            dirty={dirty}
            onMode={(next) => {
              const current = readEditor();
              editing.current = true;
              setDraftText(current.text);
              setDraftHtml(next === "plain" ? draftHtml : current.html);
              setMode(next);
              setRichStamp((stamp) => stamp + 1);
            }}
            onPlain={(text) => {
              editing.current = true;
              setDraftText(text);
              setDraftHtml("");
            }}
            onHtml={(html) => {
              editing.current = true;
              setDraftHtml(html);
              setDraftText(textFromHtml(html));
            }}
            onRichInput={(text, html) => {
              editing.current = true;
              setDraftText(text);
              setDraftHtml(html);
            }}
            onSave={() => void save()}
            onRevert={revert}
            onCopy={() => void copyDraft()}
          />
        </div>
      )}
    </section>
  );
}

type ClipEditorProps = {
  clip: Clip | null;
  draftText: string;
  draftHtml: string;
  mode: EditorMode;
  richStamp: number;
  richRef: RefObject<HTMLDivElement | null>;
  saving: boolean;
  dirty: boolean;
  onMode: (mode: EditorMode) => void;
  onPlain: (text: string) => void;
  onHtml: (html: string) => void;
  onRichInput: (text: string, html: string) => void;
  onSave: () => void;
  onRevert: () => void;
  onCopy: () => void;
};

function ClipEditor({ clip, draftText, draftHtml, mode, richStamp, richRef, saving, dirty, onMode, onPlain, onHtml, onRichInput, onSave, onRevert, onCopy }: ClipEditorProps) {
  const drafts = useRef({ text: draftText, html: draftHtml });
  drafts.current = { text: draftText, html: draftHtml };

  const clipId = clip?.id ?? "";

  useEffect(() => {
    const node = richRef.current;
    if (!node || mode !== "rich" || !clipId) {
      return;
    }
    const current = drafts.current;
    node.innerHTML = current.html ? sanitizeHtml(current.html) : escapeText(current.text);
  }, [clipId, mode, richRef, richStamp]);

  function format(command: "bold" | "italic" | "underline" | "insertUnorderedList" | "removeFormat" | "undo" | "redo") {
    richRef.current?.focus();
    document.execCommand(command);
    const node = richRef.current;
    if (node) {
      onRichInput(node.innerText.replace(/\u00a0/g, " "), node.innerHTML);
    }
  }

  return (
    <div
      id="clipboard-editor"
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      onKeyDown={(event) => {
        if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
          event.preventDefault();
          onSave();
        }
      }}
    >
      <div id="clipboard-editor-bar" className="flex flex-wrap items-center gap-1 border-b border-zinc-800 px-2 py-1.5">
        <p id="clipboard-editor-title" className="mr-1 min-w-0 flex-1 truncate text-xs text-zinc-400">
          {clip ? (clip.html || draftHtml ? "Rich text" : "Plain text") : "No clip selected"}
          {clip?.copiedAt ? <span id="clipboard-editor-time"> · {new Date(clip.copiedAt).toLocaleString()}</span> : null}
          {dirty ? <span id="clipboard-editor-dirty"> · Unsaved</span> : null}
        </p>
        <Button id="clipboard-mode-rich" size="xs" variant={mode === "rich" ? "primary" : "ghost"} disabled={!clip} onClick={() => onMode("rich")}>
          <span id="clipboard-mode-rich-label">Rich</span>
        </Button>
        <Button id="clipboard-mode-html" size="xs" variant={mode === "html" ? "primary" : "ghost"} disabled={!clip} onClick={() => onMode("html")}>
          <span id="clipboard-mode-html-label">HTML</span>
        </Button>
        <Button id="clipboard-mode-plain" size="xs" variant={mode === "plain" ? "primary" : "ghost"} disabled={!clip} onClick={() => onMode("plain")}>
          <span id="clipboard-mode-plain-label">Plain</span>
        </Button>
        <span id="clipboard-editor-gap" className="mx-1 h-4 w-px bg-zinc-700" />
        <Button id="clipboard-editor-revert" size="xs" variant="ghost" disabled={!clip || !dirty || saving} title="Revert" onClick={onRevert}>
          <RotateCcw id="clipboard-editor-revert-icon" className="size-3.5" aria-hidden="true" />
          <span id="clipboard-editor-revert-label">Revert</span>
        </Button>
        <Button id="clipboard-editor-copy" size="xs" variant="ghost" disabled={!clip} title="Copy the editor contents" onClick={onCopy}>
          <Copy id="clipboard-editor-copy-icon" className="size-3.5" aria-hidden="true" />
          <span id="clipboard-editor-copy-label">Copy</span>
        </Button>
        <Button id="clipboard-editor-save" size="xs" variant="primary" disabled={!clip || !dirty || saving} title="Save (Ctrl+S)" onClick={onSave}>
          <Save id="clipboard-editor-save-icon" className="size-3.5" aria-hidden="true" />
          <span id="clipboard-editor-save-label">{saving ? "Saving" : "Save"}</span>
        </Button>
      </div>
      {mode === "rich" && clip ? (
        <div id="clipboard-format-bar" className="flex items-center gap-0.5 border-b border-zinc-800 px-2 py-1">
          <FormatButton id="clipboard-bold" label="Bold" onClick={() => format("bold")}>
            <Bold id="clipboard-bold-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-italic" label="Italic" onClick={() => format("italic")}>
            <Italic id="clipboard-italic-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-underline" label="Underline" onClick={() => format("underline")}>
            <Underline id="clipboard-underline-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-list" label="Bulleted list" onClick={() => format("insertUnorderedList")}>
            <List id="clipboard-list-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-clear-format" label="Clear formatting" onClick={() => format("removeFormat")}>
            <RemoveFormatting id="clipboard-clear-format-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-undo" label="Undo" onClick={() => format("undo")}>
            <Undo2 id="clipboard-undo-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
          <FormatButton id="clipboard-redo" label="Redo" onClick={() => format("redo")}>
            <Redo2 id="clipboard-redo-icon" className="size-3.5" aria-hidden="true" />
          </FormatButton>
        </div>
      ) : null}
      {!clip ? (
        <div id="clipboard-editor-empty" className="flex flex-1 items-center justify-center px-6">
          <p id="clipboard-editor-empty-copy" className="max-w-xs text-center text-sm text-zinc-500">
            Choose a clip to view and edit it. Rich text shows up here when the copy included formatting.
          </p>
        </div>
      ) : mode === "plain" ? (
        <textarea
          id="clipboard-plain-editor"
          value={draftText}
          spellCheck={false}
          onChange={(event) => onPlain(event.target.value)}
          className="min-h-0 flex-1 resize-none bg-zinc-950 px-3 py-2 font-mono text-sm leading-6 text-zinc-100 outline-none"
        />
      ) : mode === "html" ? (
        <textarea
          id="clipboard-html-editor"
          value={draftHtml}
          spellCheck={false}
          onChange={(event) => onHtml(event.target.value)}
          className="min-h-0 flex-1 resize-none bg-zinc-950 px-3 py-2 font-mono text-sm leading-6 text-zinc-100 outline-none"
        />
      ) : (
        <div
          id="clipboard-rich-editor"
          ref={richRef}
          contentEditable
          role="textbox"
          aria-multiline="true"
          aria-label="Rich text editor"
          spellCheck={false}
          suppressContentEditableWarning
          onInput={(event) => {
            const node = event.currentTarget;
            onRichInput(node.innerText.replace(/\u00a0/g, " "), node.innerHTML);
          }}
          onClick={(event) => {
            if (event.target instanceof HTMLAnchorElement) {
              event.preventDefault();
            }
          }}
          className="min-h-0 flex-1 overflow-auto bg-zinc-950 px-3 py-2 text-sm leading-6 break-words text-zinc-100 outline-none [&_a]:text-sky-400 [&_a]:underline [&_blockquote]:border-l-2 [&_blockquote]:border-zinc-600 [&_blockquote]:pl-3 [&_h1]:text-lg [&_h1]:font-semibold [&_h2]:text-base [&_h2]:font-semibold [&_img]:max-w-full [&_ol]:list-decimal [&_ol]:pl-5 [&_table]:w-full [&_table]:border-collapse [&_td]:border [&_td]:border-zinc-700 [&_td]:px-2 [&_th]:border [&_th]:border-zinc-700 [&_th]:px-2 [&_ul]:list-disc [&_ul]:pl-5"
        />
      )}
    </div>
  );
}

function FormatButton({ id, label, onClick, children }: { id: string; label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      id={id}
      type="button"
      title={label}
      aria-label={label}
      onMouseDown={(event) => event.preventDefault()}
      onClick={onClick}
      className="inline-flex size-7 items-center justify-center rounded text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100"
    >
      {children}
    </button>
  );
}

function clipKey(clip: Clip) {
  return `${clip.id}\0${clip.text}\0${clip.html}`;
}

function domId(id: string) {
  return id.replace(/[^A-Za-z0-9_-]/g, "");
}

function textFromHtml(html: string) {
  const node = document.createElement("div");
  node.innerHTML = sanitizeHtml(html);
  return node.innerText.replace(/\u00a0/g, " ");
}

function escapeText(text: string) {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\n/g, "<br>");
}

const BLOCKED_TAGS = new Set(["script", "iframe", "object", "embed", "link", "meta", "base", "form", "input", "button", "textarea"]);

function sanitizeHtml(html: string) {
  const doc = new DOMParser().parseFromString(html, "text/html");
  for (const child of [...doc.body.querySelectorAll("*")]) {
    const tag = child.tagName.toLowerCase();
    if (BLOCKED_TAGS.has(tag)) {
      child.remove();
      continue;
    }
    for (const attr of [...child.attributes]) {
      const name = attr.name.toLowerCase();
      const value = attr.value.trim().toLowerCase();
      if (name.startsWith("on") || name === "srcdoc") {
        child.removeAttribute(attr.name);
        continue;
      }
      if ((name === "href" || name === "src" || name === "xlink:href") && (value.startsWith("javascript:") || value.startsWith("vbscript:"))) {
        child.removeAttribute(attr.name);
      }
      if (name === "style" && (value.includes("expression") || value.includes("javascript:") || value.includes("behavior"))) {
        child.removeAttribute(attr.name);
      }
    }
  }
  return doc.body.innerHTML;
}
