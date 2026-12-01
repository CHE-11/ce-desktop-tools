import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  DevJunkItem,
  DriveInfo,
  DupesProgress,
  DupesStatus,
  ExtensionGroup,
  FileCategory,
  FileEntry,
  FolderListing,
  InstalledApp,
  JunkItem,
  MeasuredPath,
  RemoveResult,
  RuleProblem,
  ScanProgress,
  ScanStatus,
  StorageSaved,
  StorageSettings,
} from "../../../types/storage";

export function storageDrives() {
  return invoke<DriveInfo[]>("storage_drives");
}

export function storageIsAdmin() {
  return invoke<boolean>("storage_is_admin");
}

/** Restarts the app as administrator. This copy quits when Windows accepts. */
export function storageRelaunchAdmin() {
  return invoke<void>("storage_relaunch_admin");
}

export function storageScanStart(drive: string) {
  return invoke<ScanProgress>("storage_scan_start", { drive });
}

export function storageScanCancel() {
  return invoke<void>("storage_scan_cancel");
}

export function storageScanStatus() {
  return invoke<ScanStatus>("storage_scan_status");
}

export function onStorageScanProgress(handler: (progress: ScanProgress) => void) {
  return listen<ScanProgress>("storage-scan-progress", (event) => handler(event.payload));
}

export function storageChildren(drive: string, path: string, limit?: number) {
  return invoke<FolderListing>("storage_children", { drive, path, limit });
}

export function storageLargestFiles(drive: string, options: { limit?: number; minSize?: number; category?: FileCategory | "" }) {
  return invoke<FileEntry[]>("storage_largest_files", { drive, ...options });
}

export function storageOldFiles(drive: string, days: number, options: { minSize?: number; limit?: number }) {
  return invoke<FileEntry[]>("storage_old_files", { drive, days, ...options });
}

export function storageExtensions(drive: string) {
  return invoke<ExtensionGroup[]>("storage_extensions", { drive });
}

export function storageDevJunk(drive: string) {
  return invoke<DevJunkItem[]>("storage_dev_junk", { drive });
}

export function storageJunkList() {
  return invoke<JunkItem[]>("storage_junk_list");
}

export function storageCleanJunk(ids: string[], permanent: boolean) {
  return invoke<RemoveResult>("storage_clean_junk", { ids, permanent });
}

/** Size and file count for files or folders the user picked. Does not delete them. */
export function storageMeasure(paths: string[]) {
  return invoke<MeasuredPath[]>("storage_measure", { paths });
}

export function storageRemove(paths: string[], permanent: boolean) {
  return invoke<RemoveResult>("storage_remove", { paths, permanent });
}

export function storageEmptyRecycleBin() {
  return invoke<RemoveResult>("storage_empty_recycle_bin");
}

export function storageDupesStart(drive: string, minSize: number) {
  return invoke<DupesProgress>("storage_dupes_start", { drive, minSize });
}

export function storageDupesCancel() {
  return invoke<void>("storage_dupes_cancel");
}

export function storageDupesResult() {
  return invoke<DupesStatus>("storage_dupes_result");
}

export function onStorageDupesProgress(handler: (progress: DupesProgress) => void) {
  return listen<DupesProgress>("storage-dupes-progress", (event) => handler(event.payload));
}

export function storageApps() {
  return invoke<InstalledApp[]>("storage_apps");
}

/** Starts the app's own uninstaller and returns the app name. */
export function storageUninstall(id: string) {
  return invoke<string>("storage_uninstall", { id });
}

export function storageSettings() {
  return invoke<StorageSettings>("storage_settings");
}

/** Saves the rules and takes what they match out of scans already done. */
export function storageSaveSettings(settings: StorageSettings) {
  return invoke<StorageSaved>("storage_save_settings", { settings });
}

export function storageCheckRules(rules: string) {
  return invoke<RuleProblem[]>("storage_check_rules", { rules });
}
