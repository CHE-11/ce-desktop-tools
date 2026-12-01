import { Trash2 } from "lucide-react";
import { cn } from "../../../lib/cn";
import { formatBytes } from "../../../lib/processes-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { plural } from "./storage-format";

type SelectionBarProps = {
  id: string;
  count: number;
  bytes: number;
  permanent: boolean;
  onPermanentChange: (permanent: boolean) => void;
  onRemove: () => void;
  busy: boolean;
  /** Blocks removal and says why. */
  warning?: string;
  hint?: string;
  noun?: string;
};

export function SelectionBar({
  id,
  count,
  bytes,
  permanent,
  onPermanentChange,
  onRemove,
  busy,
  warning,
  hint,
  noun = "item",
}: SelectionBarProps) {
  const { armed, confirm } = useConfirm();
  const isArmed = armed === "remove";
  const label = busy
    ? "Removing"
    : isArmed
      ? "Click again to confirm"
      : permanent
        ? `Delete ${plural(count, noun)} permanently`
        : `Move ${plural(count, noun)} to the Recycle Bin`;

  return (
    <div id={id} className="flex flex-wrap items-center gap-3 border-t border-zinc-800 bg-zinc-900/80 px-4 py-2">
      <span id={`${id}-summary`} className="text-sm text-zinc-200">
        {count > 0 ? (
          <>
            {plural(count, noun)} selected · <span id={`${id}-bytes`} className="font-medium tabular-nums">{formatBytes(bytes)}</span>
          </>
        ) : (
          <span id={`${id}-empty`} className="text-zinc-500">
            Nothing selected
          </span>
        )}
      </span>
      {warning ? (
        <span id={`${id}-warning`} className="text-xs text-amber-400">
          {warning}
        </span>
      ) : hint ? (
        <span id={`${id}-hint`} className="text-xs text-zinc-500">
          {hint}
        </span>
      ) : null}
      <label id={`${id}-permanent-label`} className="ml-auto flex items-center gap-1.5 text-xs text-zinc-300">
        <input
          id={`${id}-permanent`}
          type="checkbox"
          checked={permanent}
          onChange={(event) => onPermanentChange(event.target.checked)}
        />
        Delete permanently
      </label>
      <Button
        id={`${id}-remove`}
        variant={permanent || isArmed ? "destructive" : "primary"}
        size="sm"
        disabled={busy || count === 0 || Boolean(warning)}
        onClick={() => confirm("remove", onRemove)}
        className={cn(isArmed && "ring-2 ring-red-400")}
      >
        <Trash2 id={`${id}-remove-icon`} className="size-3.5" aria-hidden="true" />
        {label}
      </Button>
    </div>
  );
}
