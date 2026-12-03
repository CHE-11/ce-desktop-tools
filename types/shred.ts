import type { RemoveFailure } from "./storage";

export type ShredItem = {
  path: string;
  size: number;
  files: number;
  folder: boolean;
  exists: boolean;
  /** Why the path will not be shredded, or `null` when it will. */
  refusal: string | null;
};

export type ShredPreview = {
  items: ShredItem[];
  size: number;
  files: number;
};

export type ShredRequest = {
  paths: string[];
  /** 1 to 7. The last pass is always random bytes. */
  passes: number;
};

export type ShredResult = {
  /** Dropped items that are gone now. */
  shredded: number;
  files: number;
  bytes: number;
  /** Files deleted after a cancel stopped their overwrite part way. */
  partial: number;
  failed: RemoveFailure[];
  failedCount: number;
  cancelled: boolean;
  removedPaths: string[];
};

export type ShredProgress = {
  path: string;
  /** Bytes written across every pass, so the total is the size times the passes. */
  bytesDone: number;
  bytesTotal: number;
  filesDone: number;
  filesTotal: number;
  pass: number;
  passes: number;
};
