import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AiToolId, AiUsageRange, AiUsageSettings, AiUsageSnapshot } from "../../../types/ai-usage";

export function aiUsageSnapshot(range: AiUsageRange) {
  // getTimezoneOffset is minutes behind UTC; the backend wants minutes ahead.
  const utcOffsetMinutes = -new Date().getTimezoneOffset();
  return invoke<AiUsageSnapshot>("ai_usage_snapshot", { range, utcOffsetMinutes });
}

export function aiUsageRefreshLimits() {
  return invoke<void>("ai_usage_refresh_limits");
}

export function aiUsageSettings() {
  return invoke<AiUsageSettings>("ai_usage_settings");
}

export function aiUsageSettingsSave(settings: AiUsageSettings) {
  return invoke<AiUsageSettings>("ai_usage_settings_save", { settings });
}

export function aiUsageOpenFolder(tool: AiToolId) {
  return invoke<void>("ai_usage_open_folder", { tool });
}

/** Fires when a limits check starts and when it finishes. */
export function onAiUsageLimits(handler: () => void) {
  return listen("ai-usage-limits", () => handler());
}
