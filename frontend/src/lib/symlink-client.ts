import { invoke } from "@tauri-apps/api/core";
import type {
  CreateLinkRequest,
  CreateLinkResult,
  LinkHistoryEntry,
  InspectLinkResult,
  ScannedLink,
  SymlinkEnvStatus,
} from "../../../types/symlink";

export function symlinkEnvStatus() {
  return invoke<SymlinkEnvStatus>("symlink_env_status");
}

export function symlinkHistory() {
  return invoke<LinkHistoryEntry[]>("symlink_history");
}

export function symlinkOpenDeveloperSettings() {
  return invoke<void>("symlink_open_developer_settings");
}

export function symlinkCreate(request: CreateLinkRequest) {
  return invoke<CreateLinkResult>("symlink_create", { request });
}

export function symlinkInspect(path: string) {
  return invoke<InspectLinkResult>("symlink_inspect", { path });
}

export function symlinkScan(folder: string, maxDepth: number) {
  return invoke<ScannedLink[]>("symlink_scan", { folder, maxDepth });
}

export function symlinkDelete(path: string) {
  return invoke<void>("symlink_delete", { path });
}
