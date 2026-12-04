import type { RemoveFailure } from "./storage";

export type RecycleItem = {
  /** The full path of the `$R` file or folder that holds the data. */
  id: string;
  name: string;
  originalPath: string;
  folder: boolean;
  size: number;
  /** Unix seconds. */
  deletedAt: number;
  /** Like `C:`. */
  drive: string;
};

export type RecycleListing = {
  /** Newest first. */
  items: RecycleItem[];
  totalSize: number;
  /** Drives whose bin could not be read. */
  errors: string[];
};

export type RecycleShredRequest = {
  ids: string[];
  /** 1 to 7. The last pass is always random bytes. */
  passes: number;
};

export type RecycleRestoreResult = {
  restored: number;
  restoredIds: string[];
  failed: RemoveFailure[];
  failedCount: number;
};
