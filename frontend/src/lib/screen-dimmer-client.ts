import { invoke } from "@tauri-apps/api/core";
import type { ScreenDimmerFile, ScreenDimmerState } from "../../../types/screen-dimmer";

export function screenDimmerState() {
  return invoke<ScreenDimmerState>("screen_dimmer_state");
}

export function screenDimmerSave(settings: ScreenDimmerFile) {
  return invoke<ScreenDimmerState>("screen_dimmer_save", { settings });
}

export function screenDimmerToggle() {
  return invoke<ScreenDimmerState>("screen_dimmer_toggle");
}

export function screenDimmerReset() {
  return invoke<ScreenDimmerState>("screen_dimmer_reset");
}

export function screenDimmerRefresh() {
  return invoke<ScreenDimmerState>("screen_dimmer_refresh");
}
