import { ChevronRight, HardDrive } from "lucide-react";
import { useEffect, useState } from "react";
import type {
  DevJunkItem,
  DriveInfo,
  DupesResult,
  ExtensionGroup,
  FolderListing,
  JunkItem,
} from "../../../../../types/storage";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { formatBytes } from "../../../lib/processes-client";
import { storageChildren, storageDevJunk, storageDupesResult, storageExtensions } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { CATEGORY_COLORS, formatCount, pathId, plural, type StorageTabId, type StorageTabProps } from "./storage-format";

type DriveOverviewProps = StorageTabProps & {
  drives: DriveInfo[];
  junk: JunkItem[] | null;
  scanning: boolean;
  onSelectDrive: (letter: string) => void;
  onScan: (letter: string) => void;
  onOpenTab: (tab: StorageTabId) => void;
  onOpenFolder: (path: string) => void;
};

export function DriveOverview({
  drive,
  scan,
  revision,
  report,
  drives,
  junk,
  scanning,
  onSelectDrive,
  onScan,
  onOpenTab,
  onOpenFolder,
}: DriveOverviewProps) {
  const [groups, setGroups] = useState<ExtensionGroup[]>([]);
  const [top, setTop] = useState<FolderListing | null>(null);
  const [devJunk, setDevJunk] = useState<DevJunkItem[] | null>(null);
  const [dupes, setDupes] = useState<DupesResult | null>(null);

  useEffect(() => {
    if (!scan) {
      setGroups([]);
      setTop(null);
      setDevJunk(null);
      return;
    }
    let live = true;
    Promise.all([storageExtensions(drive), storageChildren(drive, `${drive}\\`, 8), storageDevJunk(drive), storageDupesResult()])
      .then(([nextGroups, nextTop, nextJunk, nextDupes]) => {
        if (!live) {
          return;
        }
        setGroups(nextGroups);
        setTop(nextTop);
        setDevJunk(nextJunk);
        setDupes(nextDupes.result?.drive === drive ? nextDupes.result : null);
      })
      .catch((caught) => report(messageOf(caught), true));
    return () => {
      live = false;
    };
  }, [drive, scan, revision, report]);

  const current = drives.find((each) => each.letter === drive);
  const used = current ? current.total - current.free : 0;
  const scannedSize = groups.reduce((sum, group) => sum + group.size, 0);
  const unaccounted = scan ? Math.max(0, used - scannedSize) : 0;
  const cleanable = (junk ?? []).filter((item) => item.action !== "info");
  const junkBytes = cleanable.reduce((sum, item) => sum + item.size, 0);
  const devBytes = (devJunk ?? []).reduce((sum, item) => sum + item.size, 0);
  const bin = junk?.find((item) => item.action === "empty-bin");

  return (
    <div id="storage-overview" className="flex min-h-0 flex-1 flex-col gap-5 overflow-auto px-4 py-4">
      <section id="storage-overview-drives" aria-label="Drives" className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-3">
        {drives.map((each) => {
          const base = `storage-overview-drive-${each.letter[0]}`;
          const usedBytes = each.total - each.free;
          const percent = each.total > 0 ? (usedBytes / each.total) * 100 : 0;
          return (
            <button
              id={base}
              key={each.letter}
              type="button"
              onClick={() => onSelectDrive(each.letter)}
              disabled={scanning}
              className={cn(
                "flex flex-col gap-2 rounded-lg border p-3 text-left transition-colors",
                each.letter === drive ? "border-sky-700 bg-sky-950/30" : "border-zinc-800 bg-zinc-900 hover:border-zinc-700",
              )}
            >
              <span id={`${base}-title`} className="flex items-center gap-2 text-sm font-medium text-zinc-100">
                <HardDrive id={`${base}-icon`} className="size-4 text-zinc-400" aria-hidden="true" />
                {each.letter} {each.label || (each.removable ? "Removable drive" : "Local disk")}
                <span id={`${base}-fs`} className="ml-auto text-xs font-normal text-zinc-500">
                  {each.fileSystem}
                </span>
              </span>
              <span id={`${base}-bar`} className="h-2 overflow-hidden rounded-full bg-zinc-800">
                <span
                  id={`${base}-bar-fill`}
                  className={cn("block h-full rounded-full", percent > 90 ? "bg-red-500" : percent > 75 ? "bg-amber-500" : "bg-sky-500")}
                  style={{ width: `${percent}%` }}
                />
              </span>
              <span id={`${base}-numbers`} className="text-xs text-zinc-400 tabular-nums">
                {formatBytes(each.free)} free of {formatBytes(each.total)} · {Math.round(percent)}% used
              </span>
            </button>
          );
        })}
      </section>

      {!scan ? (
        <section id="storage-overview-unscanned" className="flex flex-col items-start gap-2 rounded-lg border border-dashed border-zinc-700 p-4">
          <h2 id="storage-overview-unscanned-title" className="text-sm font-medium text-zinc-100">
            See what is using {drive}
          </h2>
          <p id="storage-overview-unscanned-text" className="text-sm text-zinc-400">
            A scan reads every file once and keeps the result in memory. Folders, large and old files, developer
            junk, and duplicates all come from it. Junk cleanup and apps work without a scan.
          </p>
          <Button id="storage-overview-scan" variant="primary" size="sm" disabled={scanning} onClick={() => onScan(drive)}>
            {scanning ? "Scanning" : `Scan ${drive}`}
          </Button>
        </section>
      ) : (
        <section id="storage-overview-breakdown" className="flex flex-col gap-2">
          <h2 id="storage-overview-breakdown-title" className="text-sm font-medium text-zinc-100">
            What is using {formatBytes(used)} on {drive}
          </h2>
          <div id="storage-overview-stack" className="flex h-5 overflow-hidden rounded-md bg-zinc-800">
            {groups.map((group) => (
              <span
                id={`storage-overview-stack-${group.category}`}
                key={group.category}
                title={`${group.label} · ${formatBytes(group.size)}`}
                className={cn("h-full", CATEGORY_COLORS[group.category])}
                style={{ width: `${used > 0 ? (group.size / Math.max(used, scannedSize)) * 100 : 0}%` }}
              />
            ))}
            {unaccounted > 0 ? (
              <span
                id="storage-overview-stack-unaccounted"
                title={`Not in the scan · ${formatBytes(unaccounted)}`}
                className="h-full bg-zinc-700 bg-[repeating-linear-gradient(45deg,transparent,transparent_4px,rgba(0,0,0,.25)_4px,rgba(0,0,0,.25)_8px)]"
                style={{ width: `${(unaccounted / used) * 100}%` }}
              />
            ) : null}
          </div>
          <ul id="storage-overview-legend" className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-x-4 gap-y-1.5">
            {groups.map((group) => (
              <li id={`storage-overview-legend-${group.category}`} key={group.category} className="flex items-start gap-2 text-xs">
                <span id={`storage-overview-legend-${group.category}-dot`} className={cn("mt-0.5 size-2.5 shrink-0 rounded-sm", CATEGORY_COLORS[group.category])} />
                <span id={`storage-overview-legend-${group.category}-text`} className="min-w-0">
                  <span id={`storage-overview-legend-${group.category}-label`} className="text-zinc-200">
                    {group.label}
                  </span>{" "}
                  <span id={`storage-overview-legend-${group.category}-size`} className="text-zinc-400 tabular-nums">
                    {formatBytes(group.size)} · {plural(group.files, "file")}
                  </span>
                  <span id={`storage-overview-legend-${group.category}-top`} className="block truncate text-zinc-500">
                    {group.top
                      .slice(0, 4)
                      .map((stat) => `${stat.extension ? `.${stat.extension}` : "no extension"} ${formatBytes(stat.size)}`)
                      .join(" · ")}
                  </span>
                </span>
              </li>
            ))}
            {unaccounted > 0 ? (
              <li id="storage-overview-legend-unaccounted" className="flex items-start gap-2 text-xs">
                <span id="storage-overview-legend-unaccounted-dot" className="mt-0.5 size-2.5 shrink-0 rounded-sm bg-zinc-700" />
                <span id="storage-overview-legend-unaccounted-text" className="text-zinc-400">
                  <span id="storage-overview-legend-unaccounted-label" className="text-zinc-200">
                    Not in the scan
                  </span>{" "}
                  {formatBytes(unaccounted)}
                  <span id="storage-overview-legend-unaccounted-why" className="block text-zinc-500">
                    {scan.method === "walk"
                      ? "Protected folders, restore points, and NTFS metadata. An administrator scan includes them."
                      : "Restore points, shadow copies, and NTFS metadata."}
                  </span>
                </span>
              </li>
            ) : null}
          </ul>
        </section>
      )}

      <section id="storage-overview-wins" className="flex flex-col gap-2">
        <h2 id="storage-overview-wins-title" className="text-sm font-medium text-zinc-100">
          Space you can get back
        </h2>
        <div id="storage-overview-wins-grid" className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
          <WinCard
            id="storage-overview-win-junk"
            title="Junk and caches"
            value={junk === null ? "Measuring" : formatBytes(junkBytes)}
            detail={junk === null ? "Checking temp folders and caches" : `${plural(cleanable.length, "location")} on every drive`}
            onOpen={() => onOpenTab("junk")}
          />
          <WinCard
            id="storage-overview-win-dev"
            title="Developer junk"
            value={!scan ? "Needs a scan" : devJunk === null ? "Measuring" : formatBytes(devBytes)}
            detail={scan && devJunk ? `${plural(devJunk.length, "folder")} like node_modules and target` : "Build output and package folders"}
            onOpen={() => onOpenTab("dev")}
          />
          <WinCard
            id="storage-overview-win-dupes"
            title="Duplicate files"
            value={!scan ? "Needs a scan" : dupes ? formatBytes(dupes.wastedBytes) : "Not checked"}
            detail={dupes ? `${plural(dupes.groups.length, "group")} of identical files` : "Compare files by their contents"}
            onOpen={() => onOpenTab("dupes")}
          />
          <WinCard
            id="storage-overview-win-bin"
            title="Recycle Bin"
            value={bin ? formatBytes(bin.size) : "Measuring"}
            detail={bin ? `${formatCount(bin.files)} items waiting to be deleted` : "Items you already removed"}
            onOpen={() => onOpenTab("junk")}
          />
        </div>
      </section>

      {scan && top ? (
        <section id="storage-overview-top" className="flex flex-col gap-2">
          <h2 id="storage-overview-top-title" className="text-sm font-medium text-zinc-100">
            Biggest items on {drive}
          </h2>
          <ul id="storage-overview-top-list" className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800">
            {top.children.map((child) => {
              const base = `storage-overview-top-${pathId(child.path)}`;
              const share = top.node.size > 0 ? (child.size / top.node.size) * 100 : 0;
              return (
                <li id={base} key={child.path}>
                  <button
                    id={`${base}-open`}
                    type="button"
                    onClick={() => onOpenFolder(child.isDir ? child.path : top.node.path)}
                    className="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-zinc-900"
                  >
                    <span id={`${base}-name`} className="w-48 shrink-0 truncate text-sm text-zinc-100" title={child.path}>
                      {child.name}
                    </span>
                    <span id={`${base}-bar`} className="h-1.5 flex-1 overflow-hidden rounded-full bg-zinc-800">
                      <span id={`${base}-bar-fill`} className="block h-full rounded-full bg-sky-600" style={{ width: `${share}%` }} />
                    </span>
                    <span id={`${base}-size`} className="w-20 shrink-0 text-right text-xs text-zinc-300 tabular-nums">
                      {formatBytes(child.size)}
                    </span>
                    <ChevronRight id={`${base}-chevron`} className="size-3.5 text-zinc-500" aria-hidden="true" />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      ) : null}
    </div>
  );
}

function WinCard({
  id,
  title,
  value,
  detail,
  onOpen,
}: {
  id: string;
  title: string;
  value: string;
  detail: string;
  onOpen: () => void;
}) {
  return (
    <button
      id={id}
      type="button"
      onClick={onOpen}
      className="flex flex-col gap-1 rounded-lg border border-zinc-800 bg-zinc-900 p-3 text-left hover:border-zinc-700"
    >
      <span id={`${id}-title`} className="text-xs text-zinc-400">
        {title}
      </span>
      <span id={`${id}-value`} className="text-lg font-semibold text-zinc-100 tabular-nums">
        {value}
      </span>
      <span id={`${id}-detail`} className="text-xs text-zinc-500">
        {detail}
      </span>
    </button>
  );
}
