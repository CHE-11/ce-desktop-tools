import { useCallback, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";

type ResizableWidthOptions = {
  /** localStorage key; the width survives restarts. */
  storageKey: string;
  defaultWidth: number;
  min: number;
  max: number;
  step?: number;
};

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, Math.round(value)));
}

function readWidth({ storageKey, defaultWidth, min, max }: ResizableWidthOptions) {
  try {
    const raw = localStorage.getItem(storageKey);
    if (!raw) {
      return defaultWidth;
    }
    const parsed = Number(raw);
    return Number.isFinite(parsed) ? clamp(parsed, min, max) : defaultWidth;
  } catch {
    return defaultWidth;
  }
}

function writeWidth(storageKey: string, width: number) {
  try {
    localStorage.setItem(storageKey, String(width));
  } catch {
    // The resized width still applies for this session.
  }
}

/**
 * Width state for a panel whose right edge is dragged. Spread `handleProps` on a separator element:
 * drag to resize, arrow keys step, Home/End jump to the limits, double-click resets.
 */
export function useResizableWidth(options: ResizableWidthOptions) {
  const { storageKey, defaultWidth, min, max, step = 16 } = options;
  const [width, setWidth] = useState(() => readWidth(options));
  const widthRef = useRef(width);
  const drag = useRef<{ pointerId: number; startX: number; startWidth: number } | null>(null);
  const [dragging, setDragging] = useState(false);

  const applyWidth = useCallback(
    (next: number) => {
      const clamped = clamp(next, min, max);
      widthRef.current = clamped;
      setWidth(clamped);
      return clamped;
    },
    [max, min],
  );

  const onPointerDown = useCallback((event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { pointerId: event.pointerId, startX: event.clientX, startWidth: widthRef.current };
    setDragging(true);
  }, []);

  const onPointerMove = useCallback(
    (event: PointerEvent<HTMLElement>) => {
      const active = drag.current;
      if (!active || active.pointerId !== event.pointerId) {
        return;
      }
      applyWidth(active.startWidth + event.clientX - active.startX);
    },
    [applyWidth],
  );

  const endDrag = useCallback(
    (event: PointerEvent<HTMLElement>) => {
      const active = drag.current;
      if (!active || active.pointerId !== event.pointerId) {
        return;
      }
      drag.current = null;
      setDragging(false);
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
      writeWidth(storageKey, widthRef.current);
    },
    [storageKey],
  );

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLElement>) => {
      const next =
        event.key === "ArrowLeft"
          ? widthRef.current - step
          : event.key === "ArrowRight"
            ? widthRef.current + step
            : event.key === "Home"
              ? min
              : event.key === "End"
                ? max
                : null;
      if (next === null) {
        return;
      }
      event.preventDefault();
      writeWidth(storageKey, applyWidth(next));
    },
    [applyWidth, max, min, step, storageKey],
  );

  const onDoubleClick = useCallback(() => {
    writeWidth(storageKey, applyWidth(defaultWidth));
  }, [applyWidth, defaultWidth, storageKey]);

  return {
    width,
    dragging,
    handleProps: {
      role: "separator",
      "aria-orientation": "vertical",
      "aria-valuemin": min,
      "aria-valuemax": max,
      "aria-valuenow": width,
      tabIndex: 0,
      onPointerDown,
      onPointerMove,
      onPointerUp: endDrag,
      onPointerCancel: endDrag,
      onKeyDown,
      onDoubleClick,
    } as const,
  };
}
