import { invoke } from "@tauri-apps/api/core";
import type {
  EnvScope,
  EnvSnapshot,
  EnvVarWrite,
  ImportPreview,
  PathCheck,
  PathCheckRequest,
  PathDiscovery,
  WhereMatch,
} from "../../../types/env-editor";

export function envEditorSnapshot() {
  return invoke<EnvSnapshot>("env_editor_snapshot");
}

export function envEditorCheckPaths(requests: PathCheckRequest[]) {
  return invoke<PathCheck[]>("env_editor_check_paths", { requests });
}

export function envEditorDiscoverPaths() {
  return invoke<PathDiscovery>("env_editor_discover_paths");
}

export function envEditorSave(write: EnvVarWrite) {
  return invoke<EnvSnapshot>("env_editor_save", { write });
}

export function envEditorDelete(scope: EnvScope, name: string) {
  return invoke<EnvSnapshot>("env_editor_delete", { scope, name });
}

export function envEditorWhere(query: string) {
  return invoke<WhereMatch[]>("env_editor_where", { query });
}

export function envEditorExport(path: string, format: "json" | "reg") {
  return invoke<string>("env_editor_export", { path, format });
}

export function envEditorPreviewImport(path: string) {
  return invoke<ImportPreview>("env_editor_preview_import", { path });
}

export function envEditorApplyImport(path: string, includeSystem: boolean, includeUser: boolean) {
  return invoke<EnvSnapshot>("env_editor_apply_import", { path, includeSystem, includeUser });
}
