import { invoke } from "@tauri-apps/api/core";
import type { StartupItem } from "../../../types/startup-apps";

export function startupAppsList() {
  return invoke<StartupItem[]>("startup_apps_list");
}

/** Resolves to a note when the change only applies after Windows restarts. */
export function startupAppsSetEnabled(id: string, enabled: boolean) {
  return invoke<string | null>("startup_apps_set_enabled", { id, enabled });
}

/** Deletes the startup entry itself. Used for programs whose file is gone. */
export function startupAppsRemove(id: string) {
  return invoke<void>("startup_apps_remove", { id });
}
