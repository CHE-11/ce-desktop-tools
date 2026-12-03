import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  DeepSearchDone,
  DeepSearchProgress,
  DeepSearchSettings,
  DeepSearchStart,
} from "../../../types/deep-search";
import type { RuleProblem } from "../../../types/storage";

export function deepSearchStart(
  query: string,
  drive: string,
  targets: { fileName: boolean; folderName: boolean; filePath: boolean; fileText: boolean },
  ignore: string,
) {
  return invoke<DeepSearchStart>("deep_search_start", { query, drive, ...targets, ignore });
}

export function deepSearchCancel() {
  return invoke<void>("deep_search_cancel");
}

export function deepSearchOpen(path: string) {
  return invoke<void>("deep_search_open", { path });
}

export function deepSearchSettings() {
  return invoke<DeepSearchSettings>("deep_search_settings");
}

export function deepSearchSettingsSave(settings: DeepSearchSettings) {
  return invoke<DeepSearchSettings>("deep_search_settings_save", { settings });
}

export function deepSearchCheckIgnore(ignore: string) {
  return invoke<RuleProblem[]>("deep_search_check_ignore", { ignore });
}

export function onDeepSearchProgress(handler: (progress: DeepSearchProgress) => void) {
  return listen<DeepSearchProgress>("deep-search-progress", (event) => handler(event.payload));
}

export function onDeepSearchDone(handler: (done: DeepSearchDone) => void) {
  return listen<DeepSearchDone>("deep-search-done", (event) => handler(event.payload));
}
