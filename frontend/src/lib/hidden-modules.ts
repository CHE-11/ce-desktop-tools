import { useEffect, useState } from "react";

export const HIDDEN_MODULES_KEY = "ce-desktop-tools.hidden-modules";
export const HIDDEN_MODULES_EVENT = "ce-desktop-tools-hidden-modules";

/** Trim, drop blanks, and keep the first copy of each id. */
export function normalizeHiddenModules(value: unknown): string[] {
  const items = Array.isArray(value) ? value : [];
  const seen = new Set<string>();
  const next: string[] = [];
  for (const item of items) {
    if (typeof item !== "string") {
      continue;
    }
    const id = item.trim();
    if (!id || seen.has(id)) {
      continue;
    }
    seen.add(id);
    next.push(id);
  }
  return next;
}

export function readHiddenModules() {
  try {
    const raw = localStorage.getItem(HIDDEN_MODULES_KEY);
    if (!raw) {
      return [];
    }
    return normalizeHiddenModules(JSON.parse(raw) as unknown);
  } catch {
    return [];
  }
}

export function publishHiddenModules(ids: readonly string[]) {
  const next = normalizeHiddenModules(ids);
  try {
    localStorage.setItem(HIDDEN_MODULES_KEY, JSON.stringify(next));
  } catch {
    // The choice still applies for this session.
  }
  window.dispatchEvent(new CustomEvent(HIDDEN_MODULES_EVENT, { detail: next }));
  return next;
}

export function sameHiddenModules(left: readonly string[], right: readonly string[]) {
  if (left.length !== right.length) {
    return false;
  }
  const rightIds = new Set(right);
  return left.every((id) => rightIds.has(id));
}

export function useHiddenModules() {
  const [hidden, setHidden] = useState(readHiddenModules);

  useEffect(() => {
    const onChange = (event: Event) => {
      setHidden(normalizeHiddenModules((event as CustomEvent<unknown>).detail));
    };
    window.addEventListener(HIDDEN_MODULES_EVENT, onChange);
    return () => window.removeEventListener(HIDDEN_MODULES_EVENT, onChange);
  }, []);

  return hidden;
}
