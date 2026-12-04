import { invoke } from "@tauri-apps/api/core";
import type { RecycleListing, RecycleRestoreResult, RecycleShredRequest } from "../../../types/recycle-bin";
import type { ShredResult } from "../../../types/shred";

export function listRecycleBin() {
  return invoke<RecycleListing>("recycle_bin_list");
}

/** Reports progress through `onShredProgress` and stops with `cancelShred`. */
export function shredRecycleItems(request: RecycleShredRequest) {
  return invoke<ShredResult>("recycle_bin_shred", { request });
}

export function restoreRecycleItems(ids: string[]) {
  return invoke<RecycleRestoreResult>("recycle_bin_restore", { ids });
}
