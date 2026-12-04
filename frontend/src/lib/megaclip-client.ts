import { invoke } from "@tauri-apps/api/core";
import type { MegaClipSettings, MegaClipState } from "../../../types/megaclip";

export function megaclipState() {
  return invoke<MegaClipState>("megaclip_state");
}

export function megaclipSave(settings: MegaClipSettings) {
  return invoke<MegaClipState>("megaclip_save", { settings });
}

export function megaclipClear() {
  return invoke<MegaClipState>("megaclip_clear");
}

export function megaclipSelect(index: number) {
  return invoke<MegaClipState>("megaclip_select", { index });
}

export function megaclipRemove(index: number) {
  return invoke<MegaClipState>("megaclip_remove", { index });
}
