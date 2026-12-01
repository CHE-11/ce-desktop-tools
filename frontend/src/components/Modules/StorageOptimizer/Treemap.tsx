import { useEffect, useMemo, useRef, useState } from "react";
import { cn } from "../../../lib/cn";
import { formatBytes } from "../../../lib/processes-client";

export type TreemapItem = {
  key: string;
  label: string;
  size: number;
  colorClass: string;
};

type Rect = { x: number; y: number; w: number; h: number };

function worst(row: number[], side: number) {
  const total = row.reduce((sum, area) => sum + area, 0);
  const largest = Math.max(...row);
  const smallest = Math.min(...row);
  return Math.max((side * side * largest) / (total * total), (total * total) / (side * side * smallest));
}

/** Squarified layout: rows of tiles kept as close to square as the space allows. Sizes must be sorted largest first. */
export function squarify(sizes: number[], bounds: Rect): Rect[] {
  const total = sizes.reduce((sum, size) => sum + size, 0);
  if (total <= 0 || bounds.w <= 0 || bounds.h <= 0) {
    return sizes.map(() => ({ x: 0, y: 0, w: 0, h: 0 }));
  }
  const scale = (bounds.w * bounds.h) / total;
  const areas = sizes.map((size) => size * scale);
  const rects: Rect[] = [];
  let free = { ...bounds };
  let row: number[] = [];

  const place = () => {
    const sum = row.reduce((total, area) => total + area, 0);
    if (free.w >= free.h) {
      const width = free.h > 0 ? sum / free.h : 0;
      let y = free.y;
      for (const area of row) {
        const height = width > 0 ? area / width : 0;
        rects.push({ x: free.x, y, w: width, h: height });
        y += height;
      }
      free = { x: free.x + width, y: free.y, w: free.w - width, h: free.h };
    } else {
      const height = free.w > 0 ? sum / free.w : 0;
      let x = free.x;
      for (const area of row) {
        const width = height > 0 ? area / height : 0;
        rects.push({ x, y: free.y, w: width, h: height });
        x += width;
      }
      free = { x: free.x, y: free.y + height, w: free.w, h: free.h - height };
    }
    row = [];
  };

  let index = 0;
  while (index < areas.length) {
    const side = Math.min(free.w, free.h);
    const area = areas[index];
    if (row.length === 0 || worst([...row, area], side) <= worst(row, side)) {
      row.push(area);
      index += 1;
    } else {
      place();
    }
  }
  if (row.length > 0) {
    place();
  }
  return rects;
}

type TreemapProps = {
  id: string;
  items: TreemapItem[];
  onSelect: (key: string) => void;
  className?: string;
};

export function Treemap({ id, items, onSelect, className }: TreemapProps) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });

  useEffect(() => {
    const element = box.current;
    if (!element) {
      return;
    }
    const observer = new ResizeObserver(([entry]) => {
      setSize({ w: entry.contentRect.width, h: entry.contentRect.height });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const shown = useMemo(() => items.filter((item) => item.size > 0).sort((left, right) => right.size - left.size), [items]);
  const rects = useMemo(
    () => squarify(
      shown.map((item) => item.size),
      { x: 0, y: 0, w: size.w, h: size.h },
    ),
    [shown, size],
  );
  const total = shown.reduce((sum, item) => sum + item.size, 0);

  return (
    <div id={id} ref={box} className={cn("relative overflow-hidden rounded-md border border-zinc-800 bg-zinc-950", className)}>
      {shown.length === 0 ? (
        <p id={`${id}-empty`} className="p-3 text-sm text-zinc-500">
          This folder is empty.
        </p>
      ) : null}
      {shown.map((item, index) => {
        const rect = rects[index];
        if (!rect || rect.w < 1 || rect.h < 1) {
          return null;
        }
        const roomy = rect.w > 70 && rect.h > 34;
        const percent = total > 0 ? Math.round((item.size / total) * 100) : 0;
        return (
          <button
            id={`${id}-tile-${index}`}
            key={item.key}
            type="button"
            title={`${item.label} · ${formatBytes(item.size)} · ${percent}%`}
            onClick={() => onSelect(item.key)}
            style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
            className={cn(
              "absolute overflow-hidden border border-zinc-950 p-1 text-left text-[11px] leading-tight text-white/95 transition-[filter] hover:brightness-125",
              item.colorClass,
            )}
          >
            {roomy ? (
              <span id={`${id}-tile-${index}-text`} className="flex flex-col">
                <span id={`${id}-tile-${index}-label`} className="truncate font-medium">
                  {item.label}
                </span>
                <span id={`${id}-tile-${index}-size`} className="truncate text-white/75">
                  {formatBytes(item.size)}
                </span>
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
