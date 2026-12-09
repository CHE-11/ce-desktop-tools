import { invoke } from "@tauri-apps/api/core";
import type { FileToolsEntry } from "../../../types/file-tools";

export type DroppedFile = {
  name: string;
  relativePath: string;
  type: string;
  buffer: ArrayBuffer;
};

export function expandDroppedPaths(paths: string[]) {
  return invoke<FileToolsEntry[]>("file_tools_expand", { paths });
}

export function clipboardFilePaths() {
  return invoke<string[]>("file_tools_clipboard_paths");
}

export async function clipboardPng() {
  const bytes = await invoke<ArrayBuffer | number[]>("file_tools_clipboard_png");
  if (bytes instanceof ArrayBuffer) {
    return bytes;
  }
  return new Uint8Array(bytes).buffer;
}

export async function readDroppedFiles(entries: FileToolsEntry[]) {
  const files: DroppedFile[] = new Array(entries.length);
  let next = 0;
  const workers = Math.min(4, entries.length);
  await Promise.all(
    Array.from({ length: workers }, async () => {
      while (next < entries.length) {
        const index = next;
        next += 1;
        const entry = entries[index];
        files[index] = {
          name: entry.name,
          relativePath: entry.relativePath,
          type: fileType(entry.name),
          buffer: await readDroppedFile(entry.path),
        };
      }
    }),
  );
  return files;
}

async function readDroppedFile(path: string) {
  const bytes = await invoke<ArrayBuffer | number[]>("file_tools_read", { path });
  if (bytes instanceof ArrayBuffer) {
    return bytes;
  }
  return new Uint8Array(bytes).buffer;
}

function fileType(name: string) {
  const extension = name.split(".").pop()?.toLowerCase() ?? "";
  switch (extension) {
    case "pdf":
      return "application/pdf";
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
    case "jfif":
      return "image/jpeg";
    case "webp":
      return "image/webp";
    case "svg":
      return "image/svg+xml";
    case "gif":
      return "image/gif";
    case "ico":
      return "image/x-icon";
    case "epub":
      return "application/epub+zip";
    case "zip":
      return "application/zip";
    case "stl":
      return "model/stl";
    case "3mf":
      return "model/3mf";
    case "dxf":
      return "image/vnd.dxf";
    case "mp3":
      return "audio/mpeg";
    case "wav":
      return "audio/wav";
    case "flac":
      return "audio/flac";
    case "ogg":
    case "oga":
      return "audio/ogg";
    case "mp4":
    case "m4v":
      return "video/mp4";
    case "mov":
      return "video/quicktime";
    case "webm":
      return "video/webm";
    case "mkv":
      return "video/x-matroska";
    default:
      return "";
  }
}
