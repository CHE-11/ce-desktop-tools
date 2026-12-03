import { Ban, File, Folder, FolderSearch, Loader2, Square } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { DeepSearchDone, DeepSearchHit, DeepSearchSettings } from "../../../../../types/deep-search";
import type { DriveInfo, RuleProblem } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import {
  deepSearchCancel,
  deepSearchCheckIgnore,
  deepSearchOpen,
  deepSearchSettings,
  deepSearchSettingsSave,
  deepSearchStart,
  onDeepSearchDone,
  onDeepSearchProgress,
} from "../../../lib/deep-search-client";
import { messageOf } from "../../../lib/message";
import { storageDrives } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { IgnorePanel, countIgnoreLines } from "./IgnorePanel";
import { canSearch, folderParts, gitPath, ignoreInSearch, parseSearch, searchWords, splitHighlights } from "./query";

const FIELD =
  "h-8 rounded-md border border-zinc-500 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400";

type Live = {
  hits: DeepSearchHit[];
  scanned: number;
  matched: number;
  blocked: number;
  current: string;
  done: DeepSearchDone | null;
};

function emptyLive(): Live {
  return { hits: [], scanned: 0, matched: 0, blocked: 0, current: "", done: null };
}

export function DeepSearch() {
  const [query, setQuery] = useState("");
  const [drive, setDrive] = useState("all");
  const [fileName, setFileName] = useState(true);
  const [folderName, setFolderName] = useState(true);
  const [filePath, setFilePath] = useState(true);
  const [fileText, setFileText] = useState(true);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [hits, setHits] = useState<DeepSearchHit[]>([]);
  const [scanned, setScanned] = useState(0);
  const [matched, setMatched] = useState(0);
  const [blocked, setBlocked] = useState(0);
  const [current, setCurrent] = useState("");
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [done, setDone] = useState<DeepSearchDone | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [ignore, setIgnore] = useState("");
  const [showIgnore, setShowIgnore] = useState(true);
  const [ignoreProblems, setIgnoreProblems] = useState<RuleProblem[]>([]);
  const active = useRef(0);
  const buffer = useRef(new Map<number, Live>());
  const starting = useRef(false);
  const savedIgnore = useRef<DeepSearchSettings | null>(null);

  const chips = useMemo(() => parseSearch(query), [query]);
  const words = useMemo(() => searchWords(chips), [chips]);
  const kindsOn = fileName || folderName || filePath || fileText;
  const queryHasIgnore = useMemo(() => ignoreInSearch(query), [query]);
  const ready = !queryHasIgnore && canSearch(chips) && (words.length === 0 || kindsOn);
  const folders = useMemo(() => folderParts(chips), [chips]);
  const ignoreCount = useMemo(() => countIgnoreLines(ignore), [ignore]);

  useEffect(() => {
    let cancelled = false;
    void deepSearchSettings()
      .then((saved) => {
        if (cancelled) {
          return;
        }
        savedIgnore.current = saved;
        setIgnore(saved.ignore);
        setShowIgnore(saved.showIgnore);
      })
      .catch((caught) => {
        if (!cancelled) {
          setNotice(messageOf(caught));
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const saved = savedIgnore.current;
    if (!saved || (saved.ignore === ignore && saved.showIgnore === showIgnore)) {
      return;
    }
    const timer = window.setTimeout(() => {
      const next = { ignore, showIgnore };
      void deepSearchSettingsSave(next)
        .then((stored) => {
          savedIgnore.current = stored;
        })
        .catch((caught) => setNotice(messageOf(caught)));
    }, 400);
    return () => window.clearTimeout(timer);
  }, [ignore, showIgnore]);

  useEffect(() => {
    let live = true;
    const timer = window.setTimeout(() => {
      void deepSearchCheckIgnore(ignore)
        .then((found) => {
          if (live) {
            setIgnoreProblems(found);
          }
        })
        .catch(() => undefined);
    }, 250);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [ignore]);

  useEffect(() => {
    let cancelled = false;
    void storageDrives()
      .then((next) => {
        if (!cancelled) {
          setDrives(next);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setNotice(messageOf(caught));
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    function slotFor(id: number) {
      const existing = buffer.current.get(id);
      if (existing) {
        return existing;
      }
      const created = emptyLive();
      buffer.current.set(id, created);
      return created;
    }

    function publish(slot: Live) {
      setHits(slot.hits);
      setScanned(slot.scanned);
      setMatched(slot.matched);
      setBlocked(slot.blocked);
      setCurrent(slot.current);
      if (slot.done) {
        setDone(slot.done);
        setRunning(false);
        setStopping(false);
      }
    }

    function accept(id: number) {
      return active.current === 0 || id === active.current;
    }

    const progress = onDeepSearchProgress((event) => {
      if (!accept(event.id)) {
        return;
      }
      const slot = slotFor(event.id);
      slot.hits = slot.hits.concat(event.hits);
      slot.scanned = event.scanned;
      slot.matched = event.matched;
      slot.blocked = event.blocked;
      slot.current = event.current;
      if (event.id === active.current) {
        publish(slot);
      }
    });
    const finished = onDeepSearchDone((event) => {
      if (!accept(event.id)) {
        return;
      }
      const slot = slotFor(event.id);
      slot.done = event;
      slot.scanned = event.scanned;
      slot.matched = event.matched;
      slot.blocked = event.blocked;
      if (event.id === active.current) {
        publish(slot);
      }
    });
    return () => {
      void Promise.all([progress, finished]).then((stops) => {
        for (const stop of stops) {
          stop();
        }
      });
    };
  }, []);

  async function search() {
    const text = query.trim();
    const parsed = parseSearch(text);
    const nextWords = searchWords(parsed);
    if (
      ignoreInSearch(text) ||
      !canSearch(parsed) ||
      (nextWords.length > 0 && !fileName && !folderName && !filePath && !fileText) ||
      starting.current
    ) {
      return;
    }
    starting.current = true;
    active.current = 0;
    buffer.current.clear();
    setRunning(true);
    setStopping(false);
    setDone(null);
    setHits([]);
    setScanned(0);
    setMatched(0);
    setBlocked(0);
    setCurrent("");
    setNotice(null);
    try {
      const started = await deepSearchStart(text, drive, { fileName, folderName, filePath, fileText }, ignore);
      active.current = started.id;
      const slot = buffer.current.get(started.id) ?? emptyLive();
      buffer.current.clear();
      buffer.current.set(started.id, slot);
      setHits(slot.hits);
      setScanned(slot.scanned);
      setMatched(slot.matched);
      setBlocked(slot.blocked);
      setCurrent(slot.current);
      if (slot.done) {
        setDone(slot.done);
        setRunning(false);
      }
    } catch (caught) {
      setRunning(false);
      setNotice(messageOf(caught));
    } finally {
      starting.current = false;
    }
  }

  async function stop() {
    setStopping(true);
    try {
      await deepSearchCancel();
    } catch (caught) {
      setStopping(false);
      setNotice(messageOf(caught));
    }
  }

  async function reveal(path: string) {
    try {
      await revealPath(path);
    } catch (caught) {
      setNotice(messageOf(caught));
    }
  }

  async function open(path: string) {
    try {
      await deepSearchOpen(path);
    } catch (caught) {
      setNotice(messageOf(caught));
    }
  }

  const status = statusLine(running, done, scanned, matched, blocked);

  return (
    <section id="deep-search" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="deep-search-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="deep-search-heading" className="flex items-start gap-2">
          <FolderSearch id="deep-search-heading-icon" className="mt-0.5 size-4 shrink-0 text-zinc-400" aria-hidden="true" />
          <h1 id="deep-search-title" className="text-base font-semibold text-zinc-100">
            Deep Search
          </h1>
        </div>
        <form
          id="deep-search-form"
          className="flex flex-wrap items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            void search();
          }}
        >
          <label id="deep-search-query-label" htmlFor="deep-search-query" className="sr-only">
            Search
          </label>
          <input
            id="deep-search-query"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder='invoice /Documents *.pdf'
            spellCheck={false}
            autoCapitalize="off"
            className={cn(FIELD, "min-w-0 flex-1 font-mono")}
          />
          <div id="deep-search-kinds" className="flex shrink-0 items-center gap-1">
            <KindToggle id="deep-search-file-name" label="File name" pressed={fileName} onToggle={() => setFileName((value) => !value)} />
            <KindToggle id="deep-search-folder-name" label="Folder name" pressed={folderName} onToggle={() => setFolderName((value) => !value)} />
            <KindToggle id="deep-search-file-path" label="File path" pressed={filePath} onToggle={() => setFilePath((value) => !value)} />
            <KindToggle id="deep-search-file-text" label="File text" pressed={fileText} onToggle={() => setFileText((value) => !value)} />
          </div>
          <label id="deep-search-drive-label" htmlFor="deep-search-drive" className="sr-only">
            Drive
          </label>
          <select
            id="deep-search-drive"
            value={drive}
            onChange={(event) => setDrive(event.target.value)}
            className={cn(FIELD, "max-w-full")}
          >
            <option id="deep-search-drive-all" value="all">
              Entire computer
            </option>
            {drives.map((each) => (
              <option id={`deep-search-drive-${each.letter[0]}`} key={each.letter} value={each.letter}>
                {each.letter} {each.label || (each.removable ? "Removable" : "Local disk")}
              </option>
            ))}
          </select>
          <Button id="deep-search-submit" type="submit" variant="primary" disabled={!ready}>
            {running ? <Loader2 id="deep-search-submit-icon" className="size-3.5 animate-spin" aria-hidden="true" /> : null}
            Search
          </Button>
          {running ? (
            <Button id="deep-search-stop" type="button" variant="outline" onClick={() => void stop()}>
              <Square id="deep-search-stop-icon" className="size-3" aria-hidden="true" />
              {stopping ? "Stopping" : "Stop"}
            </Button>
          ) : null}
          <Button
            id="deep-search-ignore-toggle"
            type="button"
            variant={showIgnore ? "secondary" : "ghost"}
            className="ml-auto"
            aria-pressed={showIgnore}
            title={showIgnore ? "Hide ignore rules" : "Show ignore rules"}
            onClick={() => setShowIgnore((open) => !open)}
          >
            <Ban id="deep-search-ignore-toggle-icon" className="size-3.5" aria-hidden="true" />
            Ignore
            <span
              id="deep-search-ignore-count"
              className={cn(
                "min-w-4 rounded-full px-1.5 text-center text-[10px] font-semibold tabular-nums leading-4",
                ignoreCount > 0 ? "bg-amber-400/20 text-amber-200" : "bg-zinc-800 text-zinc-400",
              )}
            >
              {ignoreCount}
            </span>
          </Button>
        </form>

        {queryHasIgnore ? (
          <p id="deep-search-ignore-error" className="text-sm text-amber-300">
            Put ignore rules in the Ignore panel.
          </p>
        ) : null}
        {canSearch(chips) && words.length > 0 && !kindsOn ? (
          <p id="deep-search-kinds-error" className="text-sm text-amber-300">
            Turn on file name, folder name, file path, or file text.
          </p>
        ) : null}
      </header>
      <div id="deep-search-body" className="flex min-h-0 flex-1">
        <div id="deep-search-main" className="flex min-h-0 min-w-0 flex-1 flex-col">
          {notice ? (
            <p id="deep-search-notice" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
              {notice}
            </p>
          ) : null}
          {status ? (
            <div id="deep-search-status" className="border-b border-zinc-800 px-4 py-2">
              <p id="deep-search-status-text" className="text-sm text-zinc-300" aria-live="polite">
                {status}
              </p>
              {running && current ? (
                <p id="deep-search-current" className="truncate font-mono text-xs text-zinc-500" title={current}>
                  {gitPath(current)}
                </p>
              ) : null}
            </div>
          ) : null}
          <div id="deep-search-results" role="list" className="min-h-0 flex-1 overflow-auto">
            {hits.length === 0 && !running && done ? (
              <p id="deep-search-empty" className="px-4 py-6 text-sm text-zinc-500">
                Nothing matched. Try a shorter word, or drop a folder or file limit.
              </p>
            ) : null}
            {hits.length === 0 && !running && !done ? (
              <p id="deep-search-idle" className="px-4 py-6 text-sm text-zinc-500">
                Search every file on this computer, or pick one drive. Text search reads files that are on disk and skips
                programs, pictures, archives, and files over 1.5 MB. node_modules and .git are skipped unless the query names
                them, such as /node_modules. Ignore rules apply on top of that.
              </p>
            ) : null}
            {hits.map((hit, index) => (
              <ResultRow
                key={`${hit.path}:${hit.line ?? ""}:${index}`}
                hit={hit}
                index={index}
                words={words}
                folders={folders}
                onReveal={() => void reveal(hit.path)}
                onOpenFolder={() => void open(folderOf(hit.path, hit.directory))}
                onOpen={() => void open(hit.path)}
              />
            ))}
          </div>
        </div>
        {showIgnore ? <IgnorePanel text={ignore} problems={ignoreProblems} onChange={setIgnore} /> : null}
      </div>
    </section>
  );
}

function KindToggle({ id, label, pressed, onToggle }: { id: string; label: string; pressed: boolean; onToggle: () => void }) {
  return (
    <button
      id={id}
      type="button"
      aria-pressed={pressed}
      onClick={onToggle}
      className={cn(
        "h-8 rounded-md border px-2 text-xs font-medium outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400",
        pressed ? "border-sky-500 bg-sky-950 text-sky-100" : "border-zinc-600 bg-zinc-950 text-zinc-500",
      )}
    >
      {label}
    </button>
  );
}

function ResultRow({
  hit,
  index,
  words,
  folders,
  onReveal,
  onOpenFolder,
  onOpen,
}: {
  hit: DeepSearchHit;
  index: number;
  words: string[];
  folders: string[];
  onReveal: () => void;
  onOpenFolder: () => void;
  onOpen: () => void;
}) {
  const id = `deep-search-hit-${index}`;
  const kind =
    hit.directory ? "folder" : hit.matchKind === "content" ? "text" : hit.matchKind === "name" ? "name" : hit.matchKind === "path" && words.length > 0 ? "path" : "file";
  return (
    <div id={id} role="listitem" className="flex items-start gap-2 border-b border-zinc-900 px-4 py-2 hover:bg-zinc-900/70">
      {hit.directory ? (
        <Folder id={`${id}-icon`} className="mt-0.5 size-4 shrink-0 text-amber-300" aria-hidden="true" />
      ) : (
        <File id={`${id}-icon`} className="mt-0.5 size-4 shrink-0 text-emerald-400" aria-hidden="true" />
      )}
      <button id={`${id}-reveal`} type="button" onClick={onReveal} title={hit.path} className="min-w-0 flex-1 text-left">
        <GitPath id={`${id}-path`} path={hit.path} folders={folders} words={words} directory={hit.directory} line={hit.line} />
        {hit.excerpt ? (
          <p id={`${id}-excerpt`} className="mt-0.5 truncate font-mono text-xs text-zinc-400">
            <Highlighted id={`${id}-excerpt-text`} text={hit.excerpt} words={words} />
          </p>
        ) : null}
      </button>
      <span id={`${id}-kind`} className="mt-0.5 shrink-0 text-[10px] uppercase tracking-wide text-zinc-500">
        {kind}
      </span>
      <Button
        id={`${id}-folder`}
        size="xs"
        variant="outline"
        title={hit.directory ? "Open this folder" : "Open the folder this file is in"}
        aria-label={hit.directory ? "Open this folder" : "Open the folder this file is in"}
        onClick={onOpenFolder}
      >
        <Folder id={`${id}-folder-icon`} className="size-3.5" aria-hidden="true" />
      </Button>
      <Button id={`${id}-open`} size="xs" variant="outline" onClick={onOpen}>
        Open
      </Button>
    </div>
  );
}

function GitPath({
  id,
  path,
  folders,
  words,
  directory,
  line,
}: {
  id: string;
  path: string;
  folders: string[];
  words: string[];
  directory: boolean;
  line: number | null;
}) {
  const parts = gitPath(path).split("/").filter(Boolean);
  const leaf = parts[parts.length - 1] ?? path;
  const dirs = parts.slice(0, -1);
  return (
    <p id={id} className="truncate font-mono text-xs">
      {dirs.map((dir, index) => {
        const matched = folders.some((part) => part.toLowerCase() === dir.toLowerCase());
        return (
          <span id={`${id}-dir-${index}`} key={`${dir}-${index}`}>
            {index > 0 ? (
              <span id={`${id}-slash-${index}`} className="text-zinc-600">
                /
              </span>
            ) : null}
            <span id={`${id}-name-${index}`} className={matched ? "text-amber-300" : "text-zinc-500"}>
              <Highlighted id={`${id}-dir-text-${index}`} text={dir} words={words} />
            </span>
          </span>
        );
      })}
      {dirs.length > 0 ? (
        <span id={`${id}-file-slash`} className="text-zinc-600">
          /
        </span>
      ) : null}
      <span id={`${id}-file`} className={directory ? "text-amber-200" : "text-emerald-300"}>
        <Highlighted id={`${id}-file-text`} text={leaf} words={words} />
      </span>
      {line ? (
        <span id={`${id}-line`} className="text-amber-300">
          :{line}
        </span>
      ) : null}
    </p>
  );
}

function Highlighted({ id, text, words }: { id: string; text: string; words: string[] }) {
  const parts = splitHighlights(text, words);
  return (
    <>
      {parts.map((part, index) =>
        part.hit ? (
          <mark id={`${id}-mark-${index}`} key={index} className="rounded-sm bg-amber-400/25 text-amber-100">
            {part.text}
          </mark>
        ) : (
          <span id={`${id}-text-${index}`} key={index}>
            {part.text}
          </span>
        ),
      )}
    </>
  );
}

function folderOf(path: string, directory: boolean) {
  const trimmed = path.trim().replace(/^\\\\\?\\/, "");
  if (directory) {
    return trimmed;
  }
  const slash = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  if (slash < 0) {
    return trimmed;
  }
  const parent = trimmed.slice(0, slash);
  if (/^[A-Za-z]:$/.test(parent)) {
    return `${parent}\\`;
  }
  return parent || trimmed;
}

function statusLine(running: boolean, done: DeepSearchDone | null, scanned: number, matched: number, blocked: number) {
  const matches = `${matched.toLocaleString()} ${matched === 1 ? "match" : "matches"}`;
  const checked = `${scanned.toLocaleString()} checked`;
  const skipped = blocked > 0 ? ` · ${blocked.toLocaleString()} folders could not be opened` : "";
  if (running) {
    return `${matches} · ${checked}${skipped}`;
  }
  if (!done) {
    return "";
  }
  if (done.truncated) {
    return `Showing the first ${matched.toLocaleString()} matches. Add /folder or *.ext to narrow it.`;
  }
  if (done.cancelled) {
    return `Stopped · ${matches} · ${checked}${skipped}`;
  }
  if (matched === 0) {
    return `No matches · ${checked}${skipped}`;
  }
  return `${matches} · ${checked}${skipped}`;
}
