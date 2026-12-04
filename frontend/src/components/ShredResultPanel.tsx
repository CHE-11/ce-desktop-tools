import type { ShredResult } from "../../../types/shred";
import { cn } from "../lib/cn";
import { formatBytes } from "../lib/processes-client";
import { formatCount, plural } from "./Modules/StorageOptimizer/storage-format";

type ShredResultPanelProps = {
  /** Element ids start with this, like `bleachbit-result`. */
  idPrefix: string;
  result: ShredResult;
  /** Said after a cancel. */
  cancelledNote?: string;
};

export function ShredResultPanel({ idPrefix, result, cancelledNote = "Cancelled. What was left is still on the list." }: ShredResultPanelProps) {
  const parts: string[] = [];
  if (result.files > 0 || result.shredded > 0) {
    parts.push(`Shredded ${plural(result.files, "file")} (${formatBytes(result.bytes)}).`);
  }
  if (result.partial > 0) {
    parts.push(`${plural(result.partial, "file")} stopped part way through overwriting and were deleted anyway.`);
  }
  if (result.cancelled) {
    parts.push(cancelledNote);
  }
  if (result.failedCount > 0) {
    parts.push(`${plural(result.failedCount, "item")} could not be shredded.`);
  }
  const failed = result.failedCount > 0;

  return (
    <div
      id={idPrefix}
      className={cn(
        "border-b px-4 py-2 text-sm",
        failed ? "border-amber-900/60 bg-amber-950/20 text-amber-200" : "border-emerald-900/60 bg-emerald-950/20 text-emerald-300",
      )}
    >
      <p id={`${idPrefix}-summary`}>{parts.join(" ") || "Nothing needed shredding."}</p>
      {failed ? (
        <ul id={`${idPrefix}-failures`} className="mt-1 max-h-32 overflow-y-auto text-xs text-amber-300/90">
          {result.failed.map((failure, index) => (
            <li id={`${idPrefix}-failure-${index}`} key={`${failure.path}-${index}`} className="truncate" title={failure.path}>
              {failure.path}: {failure.reason}
            </li>
          ))}
          {result.failedCount > result.failed.length ? (
            <li id={`${idPrefix}-failures-more`} className="text-amber-300/70">
              and {formatCount(result.failedCount - result.failed.length)} more
            </li>
          ) : null}
        </ul>
      ) : null}
    </div>
  );
}
