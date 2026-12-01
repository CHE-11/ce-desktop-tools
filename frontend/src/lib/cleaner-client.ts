import { invoke } from "@tauri-apps/api/core";
import type { CleanerMeasured, CleanerScan } from "../../../types/cleaner";
import type { RemoveResult } from "../../../types/storage";

export function cleanerScan() {
  return invoke<CleanerScan>("cleaner_scan");
}

export function cleanerMeasure(paths: string[]) {
  return invoke<CleanerMeasured[]>("cleaner_measure", { paths });
}

/** Permanently deletes cache ids and the given files or folders. */
export function cleanerWipe(ids: string[], paths: string[]) {
  return invoke<RemoveResult>("cleaner_wipe", { ids, paths });
}
