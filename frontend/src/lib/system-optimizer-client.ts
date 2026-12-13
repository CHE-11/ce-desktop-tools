import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  ChatReply,
  ChatRequest,
  LeakTestStatus,
  OpenAiKeyStatus,
  OpenAiModel,
  ScriptResult,
  SystemSnapshot,
} from "../../../types/system-optimizer";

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

export function systemOptimizerOpenAiKeyStatus() {
  return invoke<OpenAiKeyStatus>("system_optimizer_openai_key_status");
}

export function systemOptimizerOpenAiKeySave(key: string) {
  return invoke<OpenAiKeyStatus>("system_optimizer_openai_key_save", { key });
}

export function systemOptimizerOpenAiKeyClear() {
  return invoke<OpenAiKeyStatus>("system_optimizer_openai_key_clear");
}

export function systemOptimizerOpenAiModels() {
  return invoke<OpenAiModel[]>("system_optimizer_openai_models");
}

export function systemOptimizerChat(request: ChatRequest) {
  return invoke<ChatReply>("system_optimizer_chat", { request });
}

export function systemOptimizerChatRunScript(script: string) {
  return invoke<ScriptResult>("system_optimizer_chat_run_script", { script });
}

export function systemOptimizerChatStopScript() {
  return invoke<void>("system_optimizer_chat_stop_script");
}
