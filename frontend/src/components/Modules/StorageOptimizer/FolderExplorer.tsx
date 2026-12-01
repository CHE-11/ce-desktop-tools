import { ArrowUp, ChevronRight, File, Folder, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { FileCategory, FolderListing, StorageNode } from "../../../../../types/storage";
import { revealPath } from "../../../lib/app-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageChildren } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { SelectionBar } from "./SelectionBar";
import { Treemap, type TreemapItem } from "./Treemap";
import {
  CATEGORY_COLORS,
  CELL,
  formatAge,
  formatCount,
  pathId,
  plural,
  type StorageTabProps,
  useSelection,
} from "./storage-format";

type SortKey = "size" | "name" | "files" | "modified";

const FOLDER_COLORS = ["bg-sky-700", "bg-indigo-700", "bg-blue-700", "bg-cyan-800", "bg-violet-700", "bg-teal-700"];

const EXTENSION_CATEGORY: Record<string, FileCategory> = {
  mp4: "video", mkv: "video", mov: "video", avi: "video", webm: "video",
  jpg: "images", jpeg: "images", png: "images", gif: "images", heic: "images", webp: "images", psd: "images",
  mp3: "audio", wav: "audio", flac: "audio", m4a: "audio",
  pdf: "documents", docx: "documents", xlsx: "documents", pptx: "documents", txt: "documents", pst: "documents", ost: "documents",
  zip: "archives", rar: "archives", "7z": "archives", gz: "archives",
  iso: "installers", msi: "installers", vhdx: "installers", vhd: "installers", vmdk: "installers", img: "installers",
  exe: "programs", dll: "programs", sys: "programs",
  log: "system", db: "system", dat: "system", bin: "system", pak: "system", etl: "system",
};

function fileColor(name: string) {
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return CATEGORY_COLORS[EXTENSION_CATEGORY[extension] ?? "other"];
}

function crumbs(path: string) {
  const parts = path.replace(/\\+$/, "").split("\\").filter(Boolean);
  return parts.map((part, index) => ({
    label: index === 0 ? `${part}\\` : part,
    path: index === 0 ? `${part}\\` : parts.slice(0, index + 1).join("\\"),
  }));
}

type FolderExplorerProps = StorageTabProps & {
  path: string;
  onPathChange: (path: string) => void;
};

export function FolderExplorer({
  drive,
  path,
  onPathChange,
  revision,
  permanent,
  setPermanent,
  busy,
  report,
  removePaths,
  excludePath,
}: FolderExplorerProps) {
  const [listing, setListing] = useState<FolderListing | null>(null);
  const [sort, setSort] = useState<SortKey>("size");
  const { selected, toggle, replace, clear } = useSelection();

  useEffect(() => {
    let live = true;
    storageChildren(drive, path, 400)
      .then((next) => {
        if (live) {
          setListing(next);
        }
      })
      .catch((caught) => {
        if (!live) {
          return;
        }
        report(messageOf(caught), true);
        if (path !== `${drive}\\`) {
          onPathChange(`${drive}\\`);
        }
      });
    return () => {
      live = false;
    };
  }, [drive, path, revision, report, onPathChange]);

  useEffect(() => clear(), [path, clear]);

  const children = useMemo(() => {
    const list = [...(listing?.children ?? [])];
    list.sort((left, right) => {
      if (sort === "name") {
        return left.name.localeCompare(right.name, undefined, { sensitivity: "base" });
      }
      if (sort === "files") {
        return right.files - left.files;
      }
      if (sort === "modified") {
        return right.modified - left.modified;
      }
      return right.size - left.size;
    });
    return list;
  }, [listing, sort]);

  const tiles: TreemapItem[] = useMemo(
    () =>
      (listing?.children ?? []).slice(0, 80).map((child, index) => ({
        key: child.path,
        label: child.name,
        size: child.size,
        colorClass: child.isDir ? FOLDER_COLORS[index % FOLDER_COLORS.length] : fileColor(child.name),
      })),
    [listing],
  );

  const byPath = useMemo(() => new Map((listing?.children ?? []).map((child) => [child.path, child])), [listing]);
  const chosen = [...selected].map((key) => byPath.get(key)).filter((child): child is StorageNode => Boolean(child));
  const chosenBytes = chosen.reduce((sum, child) => sum + child.size, 0);
  const parentSize = listing?.node.size ?? 0;
  const atRoot = path.replace(/\\+$/, "").length <= 2;

  function open(child: StorageNode) {
    if (child.isDir) {
      onPathChange(child.path);
    } else {
      void revealPath(child.path).catch((caught) => report(messageOf(caught), true));
    }
  }

  function goUp() {
    const trimmed = path.replace(/\\+$/, "");
    const cut = trimmed.lastIndexOf("\\");
    onPathChange(cut <= 2 ? `${trimmed.slice(0, 2)}\\` : trimmed.slice(0, cut));
  }

  function header(key: SortKey, label: string, className: string) {
    return (
      <th id={`storage-folders-head-${key}`} className={cn("py-1.5 pr-3 font-medium", className)}>
        <button
          id={`storage-folders-sort-${key}`}
          type="button"
          onClick={() => setSort(key)}
          className={cn("hover:text-zinc-200", sort === key && "text-zinc-200")}
        >
          {label}
          {sort === key ? " ▾" : ""}
        </button>
      </th>
    );
  }

  const allChecked = children.length > 0 && children.every((child) => selected.has(child.path));

  return (
    <div id="storage-folders" className="flex min-h-0 flex-1 flex-col">
      <div id="storage-folders-content" className="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
        <div id="storage-folders-nav" className="flex flex-wrap items-center gap-2">
          <Button id="storage-folders-up" variant="outline" size="sm" disabled={atRoot} onClick={goUp}>
            <ArrowUp id="storage-folders-up-icon" className="size-3.5" aria-hidden="true" />
            Up
          </Button>
          <nav id="storage-folders-crumbs" aria-label="Folder path" className="flex min-w-0 flex-1 flex-wrap items-center gap-0.5 text-sm">
            {crumbs(listing?.node.path ?? path).map((crumb, index, all) => (
              <span id={`storage-folders-crumb-${index}`} key={crumb.path} className="flex items-center gap-0.5">
                {index > 0 ? <ChevronRight id={`storage-folders-crumb-${index}-sep`} className="size-3 text-zinc-600" aria-hidden="true" /> : null}
                <button
                  id={`storage-folders-crumb-${index}-button`}
                  type="button"
                  onClick={() => onPathChange(crumb.path)}
                  className={cn(
                    "rounded px-1 hover:bg-zinc-800",
                    index === all.length - 1 ? "font-medium text-zinc-100" : "text-zinc-400",
                  )}
                >
                  {crumb.label}
                </button>
              </span>
            ))}
          </nav>
          {listing ? (
            <span id="storage-folders-total" className="text-xs text-zinc-400 tabular-nums">
              {formatBytes(listing.node.size)} · {plural(listing.node.files, "file")}
            </span>
          ) : null}
          <Button
            id="storage-folders-reveal"
            variant="ghost"
            size="sm"
            onClick={() => void revealPath(listing?.node.path ?? path).catch((caught) => report(messageOf(caught), true))}
          >
            <FolderOpen id="storage-folders-reveal-icon" className="size-3.5" aria-hidden="true" />
            Open in Explorer
          </Button>
        </div>
        <Treemap
          id="storage-folders-map"
          items={tiles}
          onSelect={(key) => {
            const child = byPath.get(key);
            if (child) {
              open(child);
            }
          }}
          className="h-56 shrink-0"
        />
        <div id="storage-folders-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="storage-folders-table" className="w-full table-fixed text-left text-sm">
            <thead id="storage-folders-table-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
              <tr id="storage-folders-table-head-row">
                <th id="storage-folders-head-check" className="w-8 py-1.5 pl-3">
                  <input
                    id="storage-folders-check-all"
                    type="checkbox"
                    aria-label="Select everything in this folder"
                    checked={allChecked}
                    onChange={() => (allChecked ? clear() : replace(children.map((child) => child.path)))}
                  />
                </th>
                {header("name", "Name", "")}
                {header("size", "Size", "w-48")}
                {header("files", "Files", "w-24")}
                {header("modified", "Changed", "w-32")}
                <th id="storage-folders-head-actions" className="w-40 py-1.5 pr-3">
                  <span id="storage-folders-head-actions-label" className="sr-only">
                    Actions
                  </span>
                </th>
              </tr>
            </thead>
            <tbody id="storage-folders-table-body">
              {children.map((child) => {
                const base = `storage-folders-row-${pathId(child.path)}`;
                const share = parentSize > 0 ? (child.size / parentSize) * 100 : 0;
                return (
                  <tr id={base} key={child.path} className="border-t border-zinc-800 hover:bg-zinc-900">
                    <td id={`${base}-check`} className="py-1.5 pl-3">
                      <input
                        id={`${base}-checkbox`}
                        type="checkbox"
                        aria-label={`Select ${child.name}`}
                        checked={selected.has(child.path)}
                        onChange={() => toggle(child.path)}
                      />
                    </td>
                    <td id={`${base}-name`} className={cn(CELL, "text-zinc-100")}>
                      <button
                        id={`${base}-open`}
                        type="button"
                        onClick={() => open(child)}
                        className="flex min-w-0 max-w-full items-center gap-1.5 text-left hover:text-sky-300"
                        title={child.path}
                      >
                        {child.isDir ? (
                          <Folder id={`${base}-icon`} className="size-4 shrink-0 text-sky-400" aria-hidden="true" />
                        ) : (
                          <File id={`${base}-icon`} className="size-4 shrink-0 text-zinc-500" aria-hidden="true" />
                        )}
                        <span id={`${base}-label`} className="truncate">
                          {child.name}
                        </span>
                      </button>
                    </td>
                    <td id={`${base}-size`} className="py-1.5 pr-3">
                      <span id={`${base}-size-row`} className="flex items-center gap-2">
                        <span id={`${base}-size-bar`} className="h-1.5 flex-1 overflow-hidden rounded-full bg-zinc-800">
                          <span id={`${base}-size-fill`} className="block h-full rounded-full bg-sky-600" style={{ width: `${share}%` }} />
                        </span>
                        <span id={`${base}-size-text`} className="w-16 shrink-0 text-right text-xs text-zinc-300 tabular-nums">
                          {formatBytes(child.size)}
                        </span>
                      </span>
                    </td>
                    <td id={`${base}-files`} className={cn(CELL, "text-xs text-zinc-400 tabular-nums")}>
                      {child.isDir ? formatCount(child.files) : ""}
                    </td>
                    <td id={`${base}-modified`} className={cn(CELL, "text-xs text-zinc-400")}>
                      {formatAge(child.modified)}
                    </td>
                    <td id={`${base}-actions`} className="py-1 pr-3 text-right">
                      <Button
                        id={`${base}-reveal`}
                        variant="ghost"
                        size="xs"
                        onClick={() => void revealPath(child.path).catch((caught) => report(messageOf(caught), true))}
                      >
                        Show
                      </Button>
                      <Button
                        id={`${base}-exclude`}
                        variant="ghost"
                        size="xs"
                        title={`Leave ${child.path} out of scans`}
                        onClick={() => excludePath(child.path, child.isDir)}
                      >
                        Exclude
                      </Button>
                    </td>
                  </tr>
                );
              })}
              {listing && listing.hidden > 0 ? (
                <tr id="storage-folders-hidden" className="border-t border-zinc-800">
                  <td id="storage-folders-hidden-cell" colSpan={6} className="py-1.5 pl-11 text-xs text-zinc-500">
                    {plural(listing.hidden, "smaller item")} not shown, {formatBytes(listing.hiddenSize)} together.
                  </td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
      </div>
      <SelectionBar
        id="storage-folders-selection"
        count={chosen.length}
        bytes={chosenBytes}
        permanent={permanent}
        onPermanentChange={setPermanent}
        busy={busy}
        onRemove={() => void removePaths(chosen.map((child) => child.path)).then((removed) => removed && clear())}
      />
    </div>
  );
}
