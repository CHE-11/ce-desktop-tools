import { Plus, ShieldAlert } from "lucide-react";
import type { EnvScope } from "../../../../../types/env-editor";
import { Button } from "../../Button";

interface AddToPathButtonsProps {
  id: string;
  dir: string;
  isAdmin: boolean;
  saving: boolean;
  /** Why neither scope can be used, e.g. the folder is already on PATH. */
  blockedReason: string | null;
  onAdd: (scope: EnvScope) => void;
}

export function AddToPathButtons({ id, dir, isAdmin, saving, blockedReason, onAdd }: AddToPathButtonsProps) {
  const blocked = blockedReason !== null;

  return (
    <div id={id} className="flex shrink-0 items-center gap-1">
      <Button
        id={`${id}-user`}
        variant={blocked ? "outline" : "primary"}
        size="sm"
        disabled={saving || blocked}
        title={blockedReason ?? `Add ${dir} to User PATH (only your account)`}
        onClick={() => onAdd("user")}
      >
        <Plus id={`${id}-user-icon`} className="size-3.5" aria-hidden="true" />
        User
      </Button>
      <Button
        id={`${id}-system`}
        variant="outline"
        size="sm"
        disabled={saving || blocked || !isAdmin}
        title={
          blockedReason ??
          (isAdmin
            ? `Add ${dir} to System PATH (every account on this PC)`
            : "Restart as administrator to edit System PATH")
        }
        onClick={() => onAdd("system")}
      >
        {isAdmin ? (
          <Plus id={`${id}-system-icon`} className="size-3.5" aria-hidden="true" />
        ) : (
          <ShieldAlert id={`${id}-system-icon`} className="size-3.5" aria-hidden="true" />
        )}
        System
      </Button>
    </div>
  );
}
