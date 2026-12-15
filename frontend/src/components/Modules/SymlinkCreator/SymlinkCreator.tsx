import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  Check,
  Copy,
  FilePlus2,
  FolderOpen,
  FolderSearch,
  Link2,
  Search,
  Settings,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  CreateLinkResult,
  InspectLinkResult,
  LinkHistoryEntry,
  LinkKind,
  ScannedLink,
  SymlinkEnvStatus,
} from "../../../../../types/symlink";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { storageRelaunchAdmin } from "../../../lib/storage-client";
import {
  symlinkCreate,
  symlinkDelete,
  symlinkEnvStatus,
  symlinkHistory,
  symlinkInspect,
  symlinkOpenDeveloperSettings,
  symlinkScan,
} from "../../../lib/symlink-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";

type TabId = "create" | "inspect" | "history";

interface LinkTypeMeta {
  id: LinkKind;
  title: string;
  flag: string;
  summary: string;
  note: string;
}

const LINK_TYPES: readonly LinkTypeMeta[] = [
  {
    id: "dirSymlink",
    title: "Folder Symlink",
    flag: "mklink /D",
    summary: "Symbolic link to a directory.",
    note: "Supports relative & network paths. Needs Admin or Developer Mode.",
  },
  {
    id: "fileSymlink",
    title: "File Symlink",
    flag: "mklink",
    summary: "Symbolic link to a single file.",
    note: "Supports relative & network paths. Needs Admin or Developer Mode.",
  },
  {
    id: "junction",
    title: "Directory Junction",
    flag: "mklink /J",
    summary: "Open a local folder from a second location.",
    note: "No admin or Developer Mode required. Local volumes only.",
  },
  {
    id: "hardLink",
    title: "Hard Link",
    flag: "mklink /H",
    summary: "Give one file a second name. Edits through either name change the same file.",
    note: "No admin required. Files on the same NTFS drive only.",
  },
];

const KIND_LABELS: Record<LinkKind, string> = {
  fileSymlink: "File Symlink",
  dirSymlink: "Folder Symlink",
  junction: "Directory Junction",
  hardLink: "Hard Link",
};

const INPUT = "h-8 w-full rounded-md border border-zinc-700 bg-zinc-950 px-2.5 text-sm text-zinc-100 placeholder:text-zinc-500";

function basenameOf(path: string): string {
  const cleaned = path.trim().replace(/[\\/]+$/, "");
  const parts = cleaned.split(/[\\/]/);
  return parts[parts.length - 1] ?? "";
}

function joinWinPath(folder: string, name: string): string {
  const base = folder.trim().replace(/[\\/]+$/, "");
  const leaf = name.trim().replace(/^[\\/]+/, "");
  if (!base) {
    return leaf;
  }
  if (!leaf) {
    return base;
  }
  return `${base}\\${leaf}`;
}

function driveOf(path: string): string {
  const trimmed = path.trim();
  if (/^[a-zA-Z]:/.test(trimmed)) {
    return trimmed.slice(0, 2).toUpperCase();
  }
  return "";
}

function buildMklinkPreview(kind: LinkKind, linkPath: string, targetPath: string): string {
  const flag =
    kind === "dirSymlink" ? " /D" : kind === "junction" ? " /J" : kind === "hardLink" ? " /H" : "";
  const link = linkPath.trim() || "<link_path>";
  const target = targetPath.trim() || "<target_path>";
  return `mklink${flag} "${link}" "${target}"`;
}

export function SymlinkCreator() {
  const [tab, setTab] = useState<TabId>("create");
  const [env, setEnv] = useState<SymlinkEnvStatus | null>(null);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);

  // Create tab state
  const [kind, setKind] = useState<LinkKind>("dirSymlink");
  const [targetInput, setTargetInput] = useState("");
  const [batchTargets, setBatchTargets] = useState<string[]>([]);
  const [destFolder, setDestFolder] = useState("");
  const [linkName, setLinkName] = useState("");
  const [nameEdited, setNameEdited] = useState(false);
  const [relative, setRelative] = useState(false);
  const [overwriteLink, setOverwriteLink] = useState(false);
  const [targetInfo, setTargetInfo] = useState<InspectLinkResult | null>(null);
  const [creating, setCreating] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState(false);
  const [history, setHistory] = useState<LinkHistoryEntry[] | null>(null);
  const [historyError, setHistoryError] = useState("");
  const [historyLimit, setHistoryLimit] = useState(50);

  useEffect(() => {
    if (tab !== "history" || creating) return;
    let active = true;
    setHistory(null);
    setHistoryError("");
    setHistoryLimit(50);
    void symlinkHistory()
      .then((items) => { if (active) setHistory(items); })
      .catch((error) => { if (active) setHistoryError(messageOf(error)); });
    return () => { active = false; };
  }, [tab, creating]);

  function recreate(item: LinkHistoryEntry) {
    const separator = Math.max(item.linkPath.lastIndexOf("\\"), item.linkPath.lastIndexOf("/"));
    setDestFolder(item.linkPath.slice(0, separator + 1));
    setLinkName(item.linkPath.slice(separator + 1));
    setNameEdited(true);
    setBatchTargets([]);
    setTargetInput(item.targetPath);
    setTargetInfo(null);
    setKind(item.kind);
    setRelative(item.relative);
    setOverwriteLink(false);
    setTab("create");
    report(`Loaded from ${item.computerName}. Check both paths on this PC, then select Create Link.`);
  }

  // Inspect & Scan tab state
  const [inspectInput, setInspectInput] = useState("");
  const [inspectResult, setInspectResult] = useState<InspectLinkResult | null>(null);
  const [inspecting, setInspecting] = useState(false);
  const [scanInput, setScanInput] = useState("");
  const [scanDepth, setScanDepth] = useState(3);
  const [scanResults, setScanResults] = useState<ScannedLink[]>([]);
  const [scanned, setScanned] = useState(false);
  const [scanning, setScanning] = useState(false);

  const { armed, confirm } = useConfirm();
  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  useEffect(() => {
    void symlinkEnvStatus()
      .then(setEnv)
      .catch(() => undefined);
  }, []);

  // Auto-inspect single target as user types or browses
  useEffect(() => {
    if (batchTargets.length > 0) {
      setTargetInfo(null);
      return;
    }
    const trimmed = targetInput.trim();
    if (!trimmed) {
      setTargetInfo(null);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      void symlinkInspect(trimmed)
        .then((info) => { if (active) setTargetInfo(info); })
        .catch(() => { if (active) setTargetInfo(null); });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [targetInput, batchTargets.length]);

  const effectiveTargets = useMemo(
    () => (batchTargets.length > 0 ? batchTargets : targetInput.trim() ? [targetInput.trim()] : []),
    [batchTargets, targetInput],
  );

  const singleLinkPath = useMemo(() => {
    if (batchTargets.length > 0) {
      const sampleTarget = batchTargets[0];
      return joinWinPath(destFolder, basenameOf(sampleTarget));
    }
    return joinWinPath(destFolder, linkName.trim() || basenameOf(targetInput));
  }, [batchTargets, destFolder, linkName, targetInput]);

  const mklinkCommand = useMemo(
    () => buildMklinkPreview(kind, singleLinkPath, effectiveTargets[0] ?? ""),
    [kind, singleLinkPath, effectiveTargets],
  );

  const crossDriveHardLink = useMemo(() => {
    if (kind !== "hardLink" || !destFolder.trim() || effectiveTargets.length === 0) {
      return false;
    }
    const destDrive = driveOf(destFolder);
    if (!destDrive) {
      return false;
    }
    return effectiveTargets.some((t) => {
      const td = driveOf(t);
      return td !== "" && td !== destDrive;
    });
  }, [kind, destFolder, effectiveTargets]);

  const needsSymlinkPrivilege =
    env !== null && !env.canCreateSymlinks && (kind === "fileSymlink" || kind === "dirSymlink");

  function syncTargetSelection(paths: string[], isFolderPick: boolean) {
    if (paths.length === 0) {
      return;
    }
    if (paths.length === 1) {
      const chosen = paths[0];
      setBatchTargets([]);
      setTargetInput(chosen);
      if (!nameEdited) {
        setLinkName(basenameOf(chosen));
      }
      if (isFolderPick && (kind === "fileSymlink" || kind === "hardLink")) {
        setKind("dirSymlink");
      } else if (!isFolderPick && (kind === "dirSymlink" || kind === "junction")) {
        setKind("fileSymlink");
      }
    } else {
      setBatchTargets(paths);
      setTargetInput("");
      if (isFolderPick && (kind === "fileSymlink" || kind === "hardLink")) {
        setKind("dirSymlink");
      } else if (!isFolderPick && (kind === "dirSymlink" || kind === "junction")) {
        setKind("fileSymlink");
      }
    }
  }

  async function browseTargetFile() {
    const picked = await open({ multiple: true, directory: false, title: "Select target file(s)" });
    if (!picked) {
      return;
    }
    const list = Array.isArray(picked) ? picked : [picked];
    syncTargetSelection(list, false);
  }

  async function browseTargetFolder() {
    const picked = await open({ multiple: true, directory: true, title: "Select target folder(s)" });
    if (!picked) {
      return;
    }
    const list = Array.isArray(picked) ? picked : [picked];
    syncTargetSelection(list, true);
  }

  async function browseDestinationFolder() {
    const picked = await open({ multiple: false, directory: true, title: "Select destination folder for link(s)" });
    if (typeof picked === "string") {
      setDestFolder(picked);
    }
  }

  async function handleCreate() {
    if (effectiveTargets.length === 0) {
      report("Choose at least one target file or folder.", true);
      return;
    }
    if (!destFolder.trim()) {
      report("Choose a destination folder where the link will be placed.", true);
      return;
    }
    setCreating(true);
    setMessage(null);
    const created: CreateLinkResult[] = [];
    const failures: string[] = [];
    const isBatch = batchTargets.length > 0;
    const useRelative = relative && (kind === "fileSymlink" || kind === "dirSymlink");

    for (const target of effectiveTargets) {
      const name = isBatch ? basenameOf(target) : linkName.trim() || basenameOf(target);
      const linkPath = joinWinPath(destFolder, name);
      try {
        const res = await symlinkCreate({
          kind,
          linkPath,
          targetPath: target,
          relative: useRelative,
          overwriteLink,
        });
        created.push(res);
      } catch (caught) {
        failures.push(`${basenameOf(target)}: ${messageOf(caught)}`);
      }
    }

    const unsaved = created.filter((result) => result.historyWarning);
    if (unsaved.length) {
      failures.unshift(`Could not save history for ${unsaved.length} created link(s). ${unsaved[0].historyWarning}`);
    }

    if (failures.length === 0) {
      report(
        created.length === 1
          ? `Created ${KIND_LABELS[created[0].kind]} at ${created[0].linkPath}`
          : `Created ${created.length} links in ${destFolder}.`,
      );
      if (isBatch) {
        setBatchTargets([]);
      }
    } else {
      const prefix = created.length > 0 ? `Created ${created.length}. ` : "";
      const extra = failures.length > 1 ? ` (and ${failures.length - 1} more)` : "";
      report(`${prefix}${failures[0]}${extra}`, true);
    }
    setCreating(false);
  }

  async function copyCommand() {
    try {
      await navigator.clipboard.writeText(mklinkCommand);
      setCopiedCmd(true);
      window.setTimeout(() => setCopiedCmd(false), 1500);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function handleDeleteHistoryLink(linkPath: string) {
    try {
      await symlinkDelete(linkPath);
      report(`Removed ${linkPath} on this PC. Its history is still available.`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function runInspect(pathOverride?: string) {
    const target = (pathOverride ?? inspectInput).trim();
    if (!target) {
      report("Enter or browse a path to inspect.", true);
      return;
    }
    setInspecting(true);
    try {
      const res = await symlinkInspect(target);
      setInspectResult(res);
      setMessage(null);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setInspecting(false);
    }
  }

  async function browseInspect(directory: boolean) {
    const picked = await open({
      multiple: false,
      directory,
      title: directory ? "Select folder or junction to inspect" : "Select file or symlink to inspect",
    });
    if (typeof picked === "string") {
      setInspectInput(picked);
      void runInspect(picked);
    }
  }

  async function handleDeleteInspected() {
    if (!inspectResult) {
      return;
    }
    try {
      await symlinkDelete(inspectResult.path);
      report(`Removed link ${inspectResult.path} (original target preserved).`);
      setInspectResult(await symlinkInspect(inspectResult.path));
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  async function browseScanFolder() {
    const picked = await open({ multiple: false, directory: true, title: "Select folder to scan for links" });
    if (typeof picked === "string") {
      setScanInput(picked);
    }
  }

  async function runScan() {
    const folder = scanInput.trim();
    if (!folder) {
      report("Choose a folder to scan.", true);
      return;
    }
    setScanning(true);
    try {
      const found = await symlinkScan(folder, scanDepth);
      setScanResults(found);
      setScanned(true);
      report(`Found ${found.length} symbolic link${found.length === 1 ? "" : "s"} / junction${found.length === 1 ? "" : "s"}.`);
    } catch (caught) {
      report(messageOf(caught), true);
    } finally {
      setScanning(false);
    }
  }

  async function handleDeleteScanned(path: string) {
    try {
      await symlinkDelete(path);
      setScanResults((prev) => prev.filter((item) => item.path !== path));
      report(`Removed link ${path}.`);
    } catch (caught) {
      report(messageOf(caught), true);
    }
  }

  return (
    <section id="symlink-creator-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="symlink-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="symlink-header-row" className="flex flex-wrap items-start justify-between gap-3">
          <div id="symlink-heading" className="min-w-0">
            <h1 id="symlink-title" className="text-base font-semibold text-zinc-100">
              Symlink Creator
            </h1>
            <p id="symlink-summary" className="mt-1 text-sm text-zinc-400">
              A link lets you open the same file or folder from another location. Changes through the link affect the original.
            </p>
          </div>
          <div id="symlink-header-badges" className="flex shrink-0 items-center gap-2">
            {env ? (
              <>
                <span
                  id="symlink-privilege-badge"
                  className={cn(
                    "rounded-md border px-2 py-1 text-xs font-medium",
                    env.canCreateSymlinks
                      ? "border-emerald-800 bg-emerald-950/50 text-emerald-300"
                      : "border-amber-800 bg-amber-950/40 text-amber-300",
                  )}
                >
                  {env.isAdmin
                    ? "Administrator"
                    : env.developerMode
                      ? "Developer Mode on"
                      : "Standard user (Junctions & Hard Links ready)"}
                </span>
              </>
            ) : null}
          </div>
        </div>

        <nav id="symlink-tabs" aria-label="Symlink Creator views" className="flex gap-1">
          <button
            id="symlink-tab-create"
            type="button"
            onClick={() => setTab("create")}
            className={cn(
              "rounded-md px-3 py-1 text-xs font-medium transition-colors",
              tab === "create"
                ? "bg-zinc-800 text-zinc-100"
                : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200",
            )}
          >
            Create Link
          </button>
          <button
            id="symlink-tab-inspect"
            type="button"
            onClick={() => setTab("inspect")}
            className={cn(
              "rounded-md px-3 py-1 text-xs font-medium transition-colors",
              tab === "inspect"
                ? "bg-zinc-800 text-zinc-100"
                : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200",
            )}
          >
            Inspect & Scan
          </button>
          <button
            id="symlink-tab-history"
            type="button"
            onClick={() => setTab("history")}
            className={cn(
              "rounded-md px-3 py-1 text-xs font-medium transition-colors",
              tab === "history" ? "bg-zinc-800 text-zinc-100" : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200",
            )}
          >
            History
          </button>
        </nav>
      </header>

      {message ? (
        <p
          id="symlink-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}

      <div id="symlink-body" key={tab} className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-4 py-4">
        {tab === "create" ? (
          <>
            {needsSymlinkPrivilege ? (
              <div
                id="symlink-privilege-banner"
                className="flex flex-wrap items-center gap-3 rounded-lg border border-amber-900/60 bg-amber-950/30 px-3.5 py-2.5 text-sm text-amber-200"
              >
                <ShieldAlert id="symlink-privilege-icon" className="size-4 shrink-0" aria-hidden="true" />
                <span id="symlink-privilege-text" className="min-w-0 flex-1">
                  File & Folder Symlinks require either Windows Developer Mode or running as Administrator. Directory
                  Junctions and Hard Links work without elevation.
                </span>
                <div id="symlink-privilege-actions" className="flex shrink-0 items-center gap-2">
                  <Button
                    id="symlink-open-dev-settings"
                    variant="outline"
                    size="sm"
                    onClick={() => void symlinkOpenDeveloperSettings().catch((c) => report(messageOf(c), true))}
                  >
                    <Settings id="symlink-open-dev-icon" className="size-3.5" aria-hidden="true" />
                    Developer Settings
                  </Button>
                  <Button
                    id="symlink-relaunch-admin"
                    variant="outline"
                    size="sm"
                    onClick={() => void storageRelaunchAdmin().catch((c) => report(messageOf(c), true))}
                  >
                    Restart as admin
                  </Button>
                </div>
              </div>
            ) : null}

            <div id="symlink-kind-section" className="flex flex-col gap-2">
              <span id="symlink-kind-label" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                1. Choose a link type
              </span>
              <div id="symlink-kind-grid" className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                {LINK_TYPES.map((entry) => {
                  const selected = kind === entry.id;
                  return (
                    <button
                      id={`symlink-kind-${entry.id}`}
                      key={entry.id}
                      type="button"
                      onClick={() => setKind(entry.id)}
                      className={cn(
                        "flex flex-col gap-1 rounded-lg border p-3 text-left transition-colors",
                        selected
                          ? "border-sky-500 bg-sky-500/10"
                          : "border-zinc-800 bg-zinc-900/60 hover:border-zinc-700",
                      )}
                    >
                      <div id={`symlink-kind-${entry.id}-top`} className="flex items-center justify-between gap-2">
                        <span id={`symlink-kind-${entry.id}-title`} className="text-sm font-medium text-zinc-100">
                          {entry.title}
                        </span>
                        <span
                          id={`symlink-kind-${entry.id}-flag`}
                          className="rounded bg-zinc-800 px-1.5 py-0.5 font-mono text-[10px] text-zinc-300"
                        >
                          {entry.flag}
                        </span>
                      </div>
                      <span id={`symlink-kind-${entry.id}-summary`} className="text-xs text-zinc-300">
                        {entry.summary}
                      </span>
                      <span id={`symlink-kind-${entry.id}-note`} className="text-[11px] text-zinc-500">
                        {entry.note}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div id="symlink-paths-section" className="grid grid-cols-1 gap-4 lg:grid-cols-2">
              <div id="symlink-target-card" className="flex flex-col gap-2.5 rounded-lg border border-zinc-800 bg-zinc-900/50 p-3.5">
                <div id="symlink-target-header" className="flex items-center justify-between gap-2">
                  <span id="symlink-target-title" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                    2. Choose the original file or folder (target)
                  </span>
                  <div id="symlink-target-browse-btns" className="flex items-center gap-1.5">
                    <Button id="symlink-browse-file" variant="outline" size="sm" onClick={() => void browseTargetFile()}>
                      Browse File(s)
                    </Button>
                    <Button id="symlink-browse-folder" variant="outline" size="sm" onClick={() => void browseTargetFolder()}>
                      Browse Folder(s)
                    </Button>
                  </div>
                </div>

                {batchTargets.length > 0 ? (
                  <div id="symlink-batch-box" className="flex flex-col gap-2 rounded-md border border-zinc-700 bg-zinc-950 p-2.5">
                    <div id="symlink-batch-header" className="flex items-center justify-between text-xs">
                      <span id="symlink-batch-count" className="font-medium text-sky-300">
                        {batchTargets.length} targets selected (batch mode)
                      </span>
                      <Button
                        id="symlink-batch-clear"
                        variant="ghost"
                        size="sm"
                        onClick={() => setBatchTargets([])}
                      >
                        Clear batch
                      </Button>
                    </div>
                    <ul id="symlink-batch-list" className="max-h-24 space-y-1 overflow-y-auto font-mono text-xs text-zinc-300">
                      {batchTargets.map((path, index) => (
                        <li id={`symlink-batch-item-${index}`} key={path} className="truncate" title={path}>
                          {path}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : (
                  <input
                    id="symlink-target-input"
                    value={targetInput}
                    placeholder="C:\Path\To\Existing\FileOrFolder"
                    onChange={(event) => {
                      const val = event.target.value;
                      setTargetInput(val);
                      if (!nameEdited) {
                        setLinkName(basenameOf(val));
                      }
                    }}
                    className={INPUT}
                  />
                )}

                {targetInfo ? (
                  <div id="symlink-target-status" className="flex flex-wrap items-center gap-2 text-xs">
                    {targetInfo.exists ? (
                      <span id="symlink-target-exists" className="text-emerald-400">
                        Found {targetInfo.isDir ? "folder" : "file"}
                        {targetInfo.volume ? ` on ${targetInfo.volume}` : ""}
                      </span>
                    ) : (
                      <span id="symlink-target-missing" className="text-amber-300">
                        Target does not exist yet
                      </span>
                    )}
                    {targetInfo.exists && targetInfo.isDir && (kind === "fileSymlink" || kind === "hardLink") ? (
                      <Button
                        id="symlink-switch-dir-kind"
                        variant="ghost"
                        size="sm"
                        onClick={() => setKind("dirSymlink")}
                      >
                        Switch to Folder Symlink
                      </Button>
                    ) : null}
                    {targetInfo.exists && !targetInfo.isDir && (kind === "dirSymlink" || kind === "junction") ? (
                      <Button
                        id="symlink-switch-file-kind"
                        variant="ghost"
                        size="sm"
                        onClick={() => setKind("fileSymlink")}
                      >
                        Switch to File Symlink
                      </Button>
                    ) : null}
                  </div>
                ) : null}
              </div>

              <div id="symlink-dest-card" className="flex flex-col gap-2.5 rounded-lg border border-zinc-800 bg-zinc-900/50 p-3.5">
                <div id="symlink-dest-header" className="flex items-center justify-between gap-2">
                  <span id="symlink-dest-title" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                    3. Choose where the new link will appear
                  </span>
                  <Button id="symlink-browse-dest" variant="outline" size="sm" onClick={() => void browseDestinationFolder()}>
                    <FolderOpen id="symlink-browse-dest-icon" className="size-3.5" aria-hidden="true" />
                    Browse Folder
                  </Button>
                </div>

                <input
                  id="symlink-dest-input"
                  value={destFolder}
                  placeholder="C:\Folder\Where\Link\Will\Live"
                  onChange={(event) => setDestFolder(event.target.value)}
                  className={INPUT}
                />

                {batchTargets.length === 0 ? (
                  <div id="symlink-name-row" className="flex items-center gap-2">
                    <label id="symlink-name-label" htmlFor="symlink-name-input" className="w-24 shrink-0 text-xs text-zinc-400">
                      Link name
                    </label>
                    <input
                      id="symlink-name-input"
                      value={linkName}
                      placeholder="Auto-filled from target"
                      onChange={(event) => {
                        setNameEdited(true);
                        setLinkName(event.target.value);
                      }}
                      className={INPUT}
                    />
                  </div>
                ) : (
                  <p id="symlink-batch-name-note" className="text-xs text-zinc-400">
                    Each link will keep its original file/folder name inside the destination folder.
                  </p>
                )}

                {crossDriveHardLink ? (
                  <p id="symlink-cross-drive-warn" className="flex items-center gap-1.5 text-xs text-amber-300">
                    <AlertTriangle id="symlink-cross-drive-icon" className="size-3.5 shrink-0" aria-hidden="true" />
                    Hard links require the target and destination to be on the same NTFS volume.
                  </p>
                ) : null}
              </div>
            </div>

            <div id="symlink-options-and-preview" className="flex flex-col gap-3 rounded-lg border border-zinc-800 bg-zinc-900/50 p-3.5">
              <p id="symlink-review" className="break-all text-sm text-zinc-300">
                {destFolder.trim() && effectiveTargets.length
                  ? `${batchTargets.length ? "First link" : "New link"}  ${singleLinkPath} → ${effectiveTargets[0]}`
                  : "Choose an existing destination folder. The link name goes inside it. Leave the name blank to use the original name."}
              </p>
              <div id="symlink-options-row" className="flex flex-wrap items-center gap-5 text-sm text-zinc-300">
                <label
                  id="symlink-relative-label"
                  className={cn(
                    "flex items-center gap-2",
                    (kind === "junction" || kind === "hardLink") && "opacity-50",
                  )}
                  title="Store a relative path instead of an absolute drive path (File/Folder symlinks only)"
                >
                  <input
                    id="symlink-relative-checkbox"
                    type="checkbox"
                    disabled={kind === "junction" || kind === "hardLink"}
                    checked={relative && (kind === "fileSymlink" || kind === "dirSymlink")}
                    onChange={(event) => setRelative(event.target.checked)}
                  />
                  Store the target relative to the link folder when possible
                </label>
                <label
                  id="symlink-overwrite-label"
                  className="flex items-center gap-2"
                  title="Replace an existing symlink or junction at the destination (never overwrites real files or folders)"
                >
                  <input
                    id="symlink-overwrite-checkbox"
                    type="checkbox"
                    checked={overwriteLink}
                    onChange={(event) => setOverwriteLink(event.target.checked)}
                  />
                  Replace existing link if present
                </label>
              </div>

              <div id="symlink-preview-row" className="flex flex-wrap items-center gap-2">
                <div
                  id="symlink-preview-box"
                  className="min-w-0 flex-1 truncate rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 font-mono text-xs text-zinc-300"
                  title={mklinkCommand}
                >
                  {mklinkCommand}
                </div>
                <Button id="symlink-copy-cmd" variant="outline" size="sm" onClick={() => void copyCommand()}>
                  {copiedCmd ? (
                    <Check id="symlink-copy-cmd-check" className="size-3.5 text-emerald-400" aria-hidden="true" />
                  ) : (
                    <Copy id="symlink-copy-cmd-icon" className="size-3.5" aria-hidden="true" />
                  )}
                  {copiedCmd ? "Copied" : "Copy mklink"}
                </Button>
                <Button
                  id="symlink-create-btn"
                  variant="primary"
                  disabled={creating || effectiveTargets.length === 0 || !destFolder.trim()}
                  onClick={() => void handleCreate()}
                >
                  <FilePlus2 id="symlink-create-btn-icon" className="size-4" aria-hidden="true" />
                  {creating
                    ? "Creating..."
                    : batchTargets.length > 1
                      ? `Create ${batchTargets.length} Links`
                      : "Create Link"}
                </Button>
              </div>
            </div>

          </>
        ) : tab === "history" ? (
          <div id="symlink-history-section" className="flex flex-col gap-3">
            <h2 id="symlink-history-title" className="text-sm font-semibold text-zinc-100">
              Creation history {history && `(${history.length})`}
            </h2>
            <p id="symlink-history-help" className="text-sm text-zinc-400">
              Use the same synced settings folder on each PC to share history. Without one, history stays on this PC.
              Recreate opens the saved paths for review. Reveal and Unlink use the path on this PC. Unlink keeps the record.
            </p>
            {!history?.length ? (
              <p id="symlink-history-status" className={historyError ? "text-red-300" : "text-zinc-400"}>
                {historyError || (creating || !history ? "Loading history…" : "Links you create here will appear in history.")}
              </p>
            ) : (
              <>
                <div id="symlink-history-list" className="divide-y divide-zinc-800 rounded-md border border-zinc-800">
                  {history.slice(0, historyLimit).map((item, index) => {
                    const key = `hist-${item.createdAt}-${index}`;
                    return (
                      <div
                        id={`symlink-history-${index}`}
                        key={key}
                        className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs"
                      >
                        <div id={`symlink-history-${index}-info`} className="min-w-0 flex-1 basis-64">
                          <div id={`symlink-history-${index}-top`} className="flex flex-wrap items-center gap-2">
                            <span
                              id={`symlink-history-${index}-kind`}
                              className="rounded bg-sky-500/15 px-1.5 py-0.5 text-[11px] text-sky-300"
                            >
                              {KIND_LABELS[item.kind]}
                            </span>
                            <span id={`symlink-history-${index}-link`} className="break-all font-mono text-zinc-100">
                              {item.linkPath}
                            </span>
                          </div>
                          <p id={`symlink-history-${index}-target`} className="mt-1 break-all font-mono text-zinc-400">
                            → {item.targetPath}{item.relative ? " (relative requested)" : ""}
                          </p>
                          <p id={`symlink-history-${index}-meta`} className="mt-1 text-zinc-400">
                            {item.computerName} · {new Date(item.createdAt).toLocaleString()}
                          </p>
                        </div>
                        <div id={`symlink-history-${index}-actions`} className="flex flex-wrap items-center gap-1">
                          <Button
                            id={`symlink-history-${index}-recreate`}
                            variant="outline"
                            size="sm"
                            onClick={() => recreate(item)}
                          >
                            Recreate on this PC
                          </Button>
                          <Button
                            id={`symlink-history-${index}-reveal`}
                            variant="ghost"
                            size="sm"
                            onClick={() => void revealPath(item.linkPath).catch((c) => report(messageOf(c), true))}
                          >
                            <FolderOpen id={`symlink-history-${index}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                            Reveal
                          </Button>
                          <Button
                            id={`symlink-history-${index}-delete`}
                            variant={armed === key ? "destructive" : "ghost"}
                            size="sm"
                            onClick={() => confirm(key, () => void handleDeleteHistoryLink(item.linkPath))}
                          >
                            <Trash2 id={`symlink-history-${index}-delete-icon`} className="size-3.5" aria-hidden="true" />
                            {armed === key ? "Confirm unlink" : "Unlink on this PC"}
                          </Button>
                        </div>
                      </div>
                    );
                  })}
                </div>
                {history.length > historyLimit && (
                  <Button id="symlink-history-more" variant="outline" onClick={() => setHistoryLimit(historyLimit + 50)}>
                    Show more
                  </Button>
                )}
              </>
            )}
          </div>
        ) : (
          <div id="symlink-inspect-view" className="flex flex-col gap-5">
            <div id="symlink-inspect-card" className="flex flex-col gap-3 rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
              <div id="symlink-inspect-header" className="flex flex-wrap items-center justify-between gap-2">
                <h2 id="symlink-inspect-title" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                  Inspect a Path
                </h2>
                <div id="symlink-inspect-browse" className="flex items-center gap-1.5">
                  <Button id="symlink-inspect-browse-file" variant="outline" size="sm" onClick={() => void browseInspect(false)}>
                    Browse File
                  </Button>
                  <Button id="symlink-inspect-browse-dir" variant="outline" size="sm" onClick={() => void browseInspect(true)}>
                    Browse Folder
                  </Button>
                </div>
              </div>
              <div id="symlink-inspect-bar" className="flex items-center gap-2">
                <input
                  id="symlink-inspect-input"
                  value={inspectInput}
                  placeholder="Paste any file or folder path to inspect reparse point & hard link info"
                  onChange={(event) => setInspectInput(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      void runInspect();
                    }
                  }}
                  className={INPUT}
                />
                <Button id="symlink-inspect-btn" variant="primary" size="sm" disabled={inspecting} onClick={() => void runInspect()}>
                  <Search id="symlink-inspect-btn-icon" className="size-3.5" aria-hidden="true" />
                  Inspect
                </Button>
              </div>

              {inspectResult ? (
                <div id="symlink-inspect-result" className="flex flex-col gap-2 rounded-md border border-zinc-800 bg-zinc-950 p-3 text-xs">
                  <div id="symlink-inspect-result-top" className="flex flex-wrap items-center justify-between gap-2">
                    <div id="symlink-inspect-result-badges" className="flex items-center gap-2">
                      <span
                        id="symlink-inspect-result-kind"
                        className={cn(
                          "rounded px-1.5 py-0.5 font-medium",
                          inspectResult.linkKind ? "bg-sky-500/15 text-sky-300" : "bg-zinc-800 text-zinc-300",
                        )}
                      >
                        {inspectResult.linkKind
                          ? KIND_LABELS[inspectResult.linkKind]
                          : inspectResult.exists
                            ? inspectResult.isDir
                              ? "Regular Folder"
                              : "Regular File"
                            : "Path Not Found"}
                      </span>
                      {inspectResult.targetExists === true ? (
                        <span id="symlink-inspect-target-ok" className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-emerald-300">
                          Valid target
                        </span>
                      ) : inspectResult.targetExists === false ? (
                        <span id="symlink-inspect-target-broken" className="rounded bg-red-500/15 px-1.5 py-0.5 text-red-300">
                          Broken link (target missing)
                        </span>
                      ) : null}
                      {inspectResult.hardLinkCount > 1 ? (
                        <span id="symlink-inspect-hardlinks" className="rounded bg-violet-500/15 px-1.5 py-0.5 text-violet-300">
                          {inspectResult.hardLinkCount} hard links to this file
                        </span>
                      ) : null}
                    </div>
                    <div id="symlink-inspect-result-actions" className="flex items-center gap-1.5">
                      {inspectResult.target ? (
                        <Button
                          id="symlink-inspect-reveal-target"
                          variant="outline"
                          size="sm"
                          onClick={() =>
                            void revealPath(inspectResult.target!).catch((c) => report(messageOf(c), true))
                          }
                        >
                          <FolderOpen id="symlink-inspect-reveal-target-icon" className="size-3.5" aria-hidden="true" />
                          Reveal Target
                        </Button>
                      ) : null}
                      {inspectResult.isReparsePoint || inspectResult.hardLinkCount > 1 ? (
                        <Button
                          id="symlink-inspect-delete"
                          variant={armed === "inspect-del" ? "destructive" : "outline"}
                          size="sm"
                          onClick={() => confirm("inspect-del", () => void handleDeleteInspected())}
                        >
                          <Trash2 id="symlink-inspect-delete-icon" className="size-3.5" aria-hidden="true" />
                          {armed === "inspect-del" ? "Confirm Delete Link Only" : "Delete Link Safely"}
                        </Button>
                      ) : null}
                    </div>
                  </div>
                  {inspectResult.target ? (
                    <p id="symlink-inspect-target-path" className="font-mono text-zinc-300">
                      Target: {inspectResult.target}
                    </p>
                  ) : null}
                </div>
              ) : null}
            </div>

            <div id="symlink-scan-card" className="flex flex-col gap-3 rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
              <div id="symlink-scan-header" className="flex flex-wrap items-center justify-between gap-2">
                <h2 id="symlink-scan-title" className="text-xs font-semibold tracking-wide text-zinc-400 uppercase">
                  Scan Folder for Symlinks & Junctions
                </h2>
                <Button id="symlink-scan-browse" variant="outline" size="sm" onClick={() => void browseScanFolder()}>
                  <FolderOpen id="symlink-scan-browse-icon" className="size-3.5" aria-hidden="true" />
                  Browse Folder
                </Button>
              </div>
              <div id="symlink-scan-bar" className="flex flex-wrap items-center gap-2">
                <input
                  id="symlink-scan-input"
                  value={scanInput}
                  placeholder="C:\Folder\To\Scan"
                  onChange={(event) => setScanInput(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      void runScan();
                    }
                  }}
                  className={cn(INPUT, "min-w-60 flex-1")}
                />
                <label id="symlink-scan-depth-label" className="flex items-center gap-1.5 text-xs text-zinc-400">
                  Depth
                  <select
                    id="symlink-scan-depth-select"
                    value={scanDepth}
                    onChange={(event) => setScanDepth(Number(event.target.value))}
                    className="h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100"
                  >
                    {[1, 2, 3, 4, 5, 6].map((d) => (
                      <option id={`symlink-scan-depth-${d}`} key={d} value={d}>
                        {d}
                      </option>
                    ))}
                  </select>
                </label>
                <Button id="symlink-scan-btn" variant="primary" size="sm" disabled={scanning} onClick={() => void runScan()}>
                  <FolderSearch id="symlink-scan-btn-icon" className="size-3.5" aria-hidden="true" />
                  {scanning ? "Scanning..." : "Scan"}
                </Button>
              </div>

              {scanned ? (
                <div id="symlink-scan-table-wrap" className="max-h-80 overflow-auto rounded-md border border-zinc-800">
                  <table id="symlink-scan-table" className="w-full table-fixed text-left text-xs">
                    <thead id="symlink-scan-head" className="sticky top-0 bg-zinc-900 text-zinc-500">
                      <tr id="symlink-scan-head-row">
                        <th id="symlink-scan-col-type" className="w-32 py-1.5 pr-3 pl-3 font-medium">
                          Type
                        </th>
                        <th id="symlink-scan-col-status" className="w-24 py-1.5 pr-3 font-medium">
                          Status
                        </th>
                        <th id="symlink-scan-col-link" className="py-1.5 pr-3 font-medium">
                          Link Path
                        </th>
                        <th id="symlink-scan-col-target" className="py-1.5 pr-3 font-medium">
                          Target
                        </th>
                        <th id="symlink-scan-col-actions" className="w-40 py-1.5 pr-3 text-right font-medium">
                          Actions
                        </th>
                      </tr>
                    </thead>
                    <tbody id="symlink-scan-body" className="divide-y divide-zinc-800/70">
                      {scanResults.length === 0 ? (
                        <tr id="symlink-scan-empty">
                          <td id="symlink-scan-empty-cell" colSpan={5} className="py-6 text-center text-zinc-500">
                            No symbolic links or junctions found within depth {scanDepth}.
                          </td>
                        </tr>
                      ) : (
                        scanResults.map((item, idx) => {
                          const key = `scan-${item.path}`;
                          return (
                            <tr id={`symlink-scan-row-${idx}`} key={item.path} className="hover:bg-zinc-900/50">
                              <td id={`symlink-scan-row-${idx}-type`} className="py-1.5 pr-3 pl-3 text-sky-300">
                                <span id={`symlink-scan-row-${idx}-type-wrap`} className="flex items-center gap-1">
                                  <Link2 id={`symlink-scan-row-${idx}-icon`} className="size-3 shrink-0" aria-hidden="true" />
                                  {KIND_LABELS[item.kind]}
                                </span>
                              </td>
                              <td id={`symlink-scan-row-${idx}-status`} className="py-1.5 pr-3">
                                {item.targetExists ? (
                                  <span id={`symlink-scan-row-${idx}-ok`} className="text-emerald-400">
                                    Valid
                                  </span>
                                ) : (
                                  <span id={`symlink-scan-row-${idx}-broken`} className="text-red-400">
                                    Broken
                                  </span>
                                )}
                              </td>
                              <td
                                id={`symlink-scan-row-${idx}-path`}
                                className="truncate py-1.5 pr-3 font-mono text-zinc-200"
                                title={item.path}
                              >
                                {item.path}
                              </td>
                              <td
                                id={`symlink-scan-row-${idx}-target`}
                                className="truncate py-1.5 pr-3 font-mono text-zinc-400"
                                title={item.target}
                              >
                                {item.target || "—"}
                              </td>
                              <td id={`symlink-scan-row-${idx}-actions`} className="py-1.5 pr-3 text-right">
                                <div id={`symlink-scan-row-${idx}-btns`} className="flex items-center justify-end gap-1">
                                  <Button
                                    id={`symlink-scan-row-${idx}-reveal`}
                                    variant="ghost"
                                    size="sm"
                                    title="Reveal link"
                                    onClick={() => void revealPath(item.path).catch((c) => report(messageOf(c), true))}
                                  >
                                    <FolderOpen id={`symlink-scan-row-${idx}-reveal-icon`} className="size-3.5" aria-hidden="true" />
                                  </Button>
                                  <Button
                                    id={`symlink-scan-row-${idx}-delete`}
                                    variant={armed === key ? "destructive" : "ghost"}
                                    size="sm"
                                    onClick={() => confirm(key, () => void handleDeleteScanned(item.path))}
                                  >
                                    <Trash2 id={`symlink-scan-row-${idx}-del-icon`} className="size-3.5" aria-hidden="true" />
                                    {armed === key ? "Confirm" : "Unlink"}
                                  </Button>
                                </div>
                              </td>
                            </tr>
                          );
                        })
                      )}
                    </tbody>
                  </table>
                </div>
              ) : null}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
