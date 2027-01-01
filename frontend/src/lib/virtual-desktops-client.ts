import { invoke } from "@tauri-apps/api/core";
import type { VirtualDesktopsSettings, VirtualDesktopsState } from "../../../types/virtual-desktops";

export function virtualDesktopsState() {
  return invoke<VirtualDesktopsState>("virtual_desktops_state");
}

export function virtualDesktopsSave(settings: VirtualDesktopsSettings) {
  return invoke<VirtualDesktopsState>("virtual_desktops_save", { settings });
}
