import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  Step,
  StepsCaptureTarget,
  StepsControlsMode,
  StepsExportFormat,
  StepsExportRequest,
  StepsSessionEntry,
  StepsSessionPatch,
  StepsSessionView,
  StepsSettings,
  StepsStartRequest,
  StepsState,
  StepsStatus,
} from "../../../types/steps";

export function stepsState() {
  return invoke<StepsState>("steps_state");
}

export function stepsSave(settings: StepsSettings) {
  return invoke<StepsState>("steps_save", { settings });
}

export function stepsStart(request: StepsStartRequest = {}) {
  return invoke<StepsStatus>("steps_start", { request });
}

export function stepsTargets() {
  return invoke<StepsCaptureTarget[]>("steps_targets");
}

export function stepsStop() {
  return invoke<StepsSessionEntry>("steps_stop");
}

export function stepsPause() {
  return invoke<StepsStatus>("steps_pause");
}

export function stepsResume() {
  return invoke<StepsStatus>("steps_resume");
}

export function stepsStatus() {
  return invoke<StepsStatus>("steps_status");
}

export function stepsSetMask(masked: boolean) {
  return invoke<StepsStatus>("steps_set_mask", { masked });
}

export function stepsAddComment(text: string) {
  return invoke<void>("steps_add_comment", { text });
}

export function stepsAddScreenshot() {
  return invoke<void>("steps_add_screenshot");
}

export function stepsSetControlsMode(mode: StepsControlsMode) {
  return invoke<void>("steps_controls_mode", { mode });
}

export function stepsLibrary() {
  return invoke<StepsSessionEntry[]>("steps_library");
}

export function stepsSession(id: string) {
  return invoke<StepsSessionView>("steps_session", { id });
}

export function stepsUpdateSession(patch: StepsSessionPatch) {
  return invoke<StepsSessionView>("steps_update_session", { patch });
}

export function stepsRename(id: string, title: string) {
  return invoke<StepsSessionView>("steps_rename", { id, title });
}

export function stepsInsertComment(id: string, index: number, text: string) {
  return invoke<StepsSessionView>("steps_insert_comment", { id, index, text });
}

export function stepsDelete(id: string) {
  return invoke<void>("steps_delete", { id });
}

export function stepsImage(id: string, file: string) {
  return invoke<string>("steps_image", { id, file });
}

export function stepsExport(request: StepsExportRequest) {
  return invoke<string>("steps_export", { request });
}

export function stepsCopyText(id: string) {
  return invoke<void>("steps_copy_text", { id });
}

const EXPORT_FILTERS: Record<StepsExportFormat, { name: string; extension: string }> = {
  html: { name: "Web page", extension: "html" },
  markdown: { name: "Markdown", extension: "md" },
  text: { name: "Text file", extension: "txt" },
  pdfView: { name: "PDF", extension: "pdf" },
  pdfPrint: { name: "PDF", extension: "pdf" },
  video: { name: "Video", extension: "mp4" },
  zip: { name: "ZIP archive", extension: "zip" },
};

export async function chooseStepsExportPath(title: string, format: StepsExportFormat) {
  const filter = EXPORT_FILTERS[format];
  const stem = title.replace(/[\\/:*?"<>|]+/g, " ").trim() || "Steps";
  return save({
    defaultPath: `${stem}.${filter.extension}`,
    filters: [{ name: filter.name, extensions: [filter.extension] }],
  });
}

export async function chooseStepsFolder(current: string) {
  const picked = await open({ directory: true, defaultPath: current || undefined });
  return typeof picked === "string" ? picked : null;
}

export function onStepsSettings(handler: (settings: StepsSettings) => void) {
  return listen<StepsSettings>("steps-settings", (event) => handler(event.payload));
}

export function onStepsStatus(handler: (status: StepsStatus) => void) {
  return listen<StepsStatus>("steps-status", (event) => handler(event.payload));
}

export function onStepsStep(handler: (step: Step) => void) {
  return listen<Step>("steps-step", (event) => handler(event.payload));
}

export function onStepsSaved(handler: (entry: StepsSessionEntry) => void) {
  return listen<StepsSessionEntry>("steps-saved", (event) => handler(event.payload));
}

export function onStepsError(handler: (message: string) => void) {
  return listen<string>("steps-error", (event) => handler(event.payload));
}
