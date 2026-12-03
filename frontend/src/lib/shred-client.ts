import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ShredPreview, ShredProgress, ShredRequest, ShredResult } from "../../../types/shred";

export function measureShred(paths: string[]) {
  return invoke<ShredPreview>("shred_measure", { paths });
}

export function shredPaths(request: ShredRequest) {
  return invoke<ShredResult>("shred_paths", { request });
}

export function cancelShred() {
  return invoke<void>("shred_cancel");
}

export function onShredProgress(handler: (progress: ShredProgress) => void) {
  return listen<ShredProgress>("shred-progress", (event) => handler(event.payload));
}
