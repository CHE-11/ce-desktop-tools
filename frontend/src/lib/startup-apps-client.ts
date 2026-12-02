import { invoke } from "@tauri-apps/api/core";
import type { StartupItem } from "../../../types/startup-apps";

export function startupAppsList() {
  return invoke<StartupItem[]>("startup_apps_list");
}

export function startupAppsSetEnabled(id: string, enabled: boolean) {
  return invoke<void>("startup_apps_set_enabled", { id, enabled });
}

/** Deletes the startup entry itself. Used for programs whose file is gone. */
export function startupAppsRemove(id: string) {
  return invoke<void>("startup_apps_remove", { id });
}
