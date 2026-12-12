import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { LeakTestStatus, SystemSnapshot } from "../../../types/system-optimizer";

export function systemOptimizerSnapshot() {
  return invoke<SystemSnapshot>("system_optimizer_snapshot");
}

export function systemOptimizerLeakTestStart(count: number, settleSeconds: number) {
  return invoke<LeakTestStatus>("system_optimizer_leak_test_start", { count, settleSeconds });
}

export function systemOptimizerLeakTestCancel() {
  return invoke<LeakTestStatus>("system_optimizer_leak_test_cancel");
}

export function systemOptimizerLeakTestStatus() {
  return invoke<LeakTestStatus>("system_optimizer_leak_test_status");
}

export function onSystemOptimizerLeakProgress(handler: (status: LeakTestStatus) => void) {
  return listen<LeakTestStatus>("system-optimizer-leak-progress", (event) => handler(event.payload));
}
