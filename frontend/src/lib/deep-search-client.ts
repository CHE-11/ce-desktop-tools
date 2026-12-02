import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DeepSearchDone, DeepSearchProgress, DeepSearchStart } from "../../../types/deep-search";

export function deepSearchStart(
  query: string,
  drive: string,
  targets: { fileName: boolean; folderName: boolean; fileText: boolean },
) {
  return invoke<DeepSearchStart>("deep_search_start", { query, drive, ...targets });
}

export function deepSearchCancel() {
  return invoke<void>("deep_search_cancel");
}

export function deepSearchOpen(path: string) {
  return invoke<void>("deep_search_open", { path });
}

export function onDeepSearchProgress(handler: (progress: DeepSearchProgress) => void) {
  return listen<DeepSearchProgress>("deep-search-progress", (event) => handler(event.payload));
}

export function onDeepSearchDone(handler: (done: DeepSearchDone) => void) {
  return listen<DeepSearchDone>("deep-search-done", (event) => handler(event.payload));
}
