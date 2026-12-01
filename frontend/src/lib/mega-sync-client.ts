import { invoke } from "@tauri-apps/api/core";

export function megaSyncWatch() {
  return invoke<boolean>("mega_sync_watch");
}

export function megaSyncRunning() {
  return invoke<boolean>("mega_sync_running");
}

export function setMegaSyncWatch(on: boolean) {
  return invoke<boolean>("set_mega_sync_watch", { on });
}
