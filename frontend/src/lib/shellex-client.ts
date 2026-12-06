import { invoke } from "@tauri-apps/api/core";
import type { BlockedScope, ShellExItem } from "../../../types/shellex";

export function shellexList() {
  return invoke<ShellExItem[]>("shellex_list");
}

export function shellexSetEnabled(clsid: string, bitness: string, enabled: boolean) {
  return invoke<BlockedScope>("shellex_set_enabled", { clsid, bitness, enabled });
}
