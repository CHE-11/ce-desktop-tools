import { invoke } from "@tauri-apps/api/core";
import type { ShellMenuItem } from "../../../types/shell-menu";

export function shellMenuList() {
  return invoke<ShellMenuItem[]>("shell_menu_list");
}

export function shellMenuSetEnabled(id: string, enabled: boolean) {
  return invoke<void>("shell_menu_set_enabled", { id, enabled });
}

export function shellMenuSetExtended(id: string, extended: boolean) {
  return invoke<void>("shell_menu_set_extended", { id, extended });
}

export function shellOpenRegedit(registryKey: string) {
  return invoke<void>("shell_open_regedit", { registryKey });
}
