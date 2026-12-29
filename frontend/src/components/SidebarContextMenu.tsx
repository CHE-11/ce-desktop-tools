import { Eye, EyeOff } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import type { ToolId } from "../lib/tools";

export type SidebarTarget = {
  ids: readonly ToolId[];
  label: string;
  x: number;
  y: number;
  trigger: HTMLButtonElement;
};

type Props = {
  target: SidebarTarget;
  hidden: boolean;
  onToggle: () => void;
  onClose: () => void;
};

export function SidebarContextMenu({ target, hidden, onToggle, onClose }: Props) {
  const button = useRef<HTMLButtonElement>(null);
  const Icon = hidden ? Eye : EyeOff;

  useLayoutEffect(() => {
    const item = button.current!;
    const menu = item.parentElement!;
    const { width, height } = menu.getBoundingClientRect();
    menu.style.left = `${Math.max(4, Math.min(target.x, window.innerWidth - width - 4))}px`;
    menu.style.top = `${Math.max(4, Math.min(target.y, window.innerHeight - height - 4))}px`;
    item.focus({ preventScroll: true });

    function outside(event: PointerEvent) {
      if (!menu.contains(event.target as Node)) onClose();
    }
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("resize", onClose);
    window.addEventListener("scroll", onClose, true);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("scroll", onClose, true);
    };
  }, [target, onClose]);

  return createPortal(
    <div
      id="sidebar-context-menu"
      role="menu"
      aria-label={target.label}
      onContextMenu={(event) => event.preventDefault()}
      className="fixed top-0 left-0 z-100 min-w-32 rounded-lg border border-zinc-700 bg-zinc-900 p-1 shadow-xl"
    >
      <button
        id="sidebar-context-visibility"
        ref={button}
        type="button"
        role="menuitem"
        onBlur={onClose}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            target.trigger.focus();
            onClose();
          }
        }}
        onClick={onToggle}
        className="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-xs text-zinc-100 hover:bg-zinc-800 focus-visible:bg-zinc-800"
      >
        <Icon id="sidebar-context-icon" className="size-4" aria-hidden="true" />
        {hidden ? "Show" : "Hide"}
      </button>
    </div>,
    document.body,
  );
}
