export type DriveInfo = {
  /** Like `C:`. */
  letter: string;
  label: string;
  fileSystem: string;
  total: number;
  free: number;
  removable: boolean;
  /** NTFS drives can be read from the Master File Table when the app runs as administrator. */
  ntfs: boolean;
};

export type ScanMethod = "mft" | "walk";

export type ScanProgress = {
  drive: string;
  running: boolean;
  method: ScanMethod;
  files: number;
  bytes: number;
  currentPath: string;
  elapsedMs: number;
  error: string | null;
};

export type ScanSummary = {
  drive: string;
  method: ScanMethod;
  durationMs: number;
  /** Unix seconds. */
  scannedAt: number;
  files: number;
  size: number;
  /** Folders Windows would not open during a folder walk. */
  unreadable: number;
  note: string;
  /** Files and folders left out by exclude rules. A folder counts once. */
  excluded: number;
  /** The rules changed in a way only a new scan can show. */
  rulesOutdated: boolean;
};

/** The `storage` section of the settings file. */
export type StorageSettings = {
  /** One rule per line, like a `.gitignore`. */
  exclude: string;
};

export type RuleProblem = {
  /** 1-based. */
  line: number;
  text: string;
  message: string;
};

export type StorageSaved = {
  settings: StorageSettings;
  problems: RuleProblem[];
  /** Files and folders the new rules took out of scans already done. */
  removed: number;
};

export type ScanStatus = {
  progress: ScanProgress | null;
  scans: ScanSummary[];
  isAdmin: boolean;
};

export type StorageNode = {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  allocated: number;
  files: number;
  /** Unix seconds. For a folder, the newest time anywhere under it. */
  modified: number;
  hasChildren: boolean;
};

export type FolderListing = {
  node: StorageNode;
  children: StorageNode[];
  hidden: number;
  hiddenSize: number;
};

export type FileCategory =
  | "video"
  | "images"
  | "audio"
  | "documents"
  | "archives"
  | "installers"
  | "code"
  | "programs"
  | "system"
  | "other";

export type FileEntry = {
  name: string;
  path: string;
  folder: string;
  size: number;
  modified: number;
  accessed: number;
  category: FileCategory;
};

export type ExtensionStat = {
  extension: string;
  size: number;
  files: number;
};

export type ExtensionGroup = {
  category: FileCategory;
  label: string;
  size: number;
  files: number;
  top: ExtensionStat[];
};

export type DevJunkItem = {
  path: string;
  kind: string;
  label: string;
  project: string;
  projectPath: string;
  size: number;
  files: number;
  modified: number;
};

export type JunkSafety = "safe" | "review" | "info";
export type JunkAction = "clean" | "empty-bin" | "info";

export type JunkItem = {
  id: string;
  category: string;
  categoryLabel: string;
  label: string;
  description: string;
  paths: string[];
  size: number;
  files: number;
  safety: JunkSafety;
  requiresAdmin: boolean;
  action: JunkAction;
};

export type DuplicateFile = {
  path: string;
  name: string;
  folder: string;
  modified: number;
  accessed: number;
};

export type DuplicateGroup = {
  id: string;
  size: number;
  files: DuplicateFile[];
  wasted: number;
};

export type DupesProgress = {
  drive: string;
  running: boolean;
  stage: "quick" | "full" | "done";
  done: number;
  total: number;
  bytesDone: number;
  bytesTotal: number;
  error: string | null;
};

export type DupesResult = {
  drive: string;
  minSize: number;
  groups: DuplicateGroup[];
  wastedBytes: number;
  filesCompared: number;
  durationMs: number;
};

export type DupesStatus = {
  progress: DupesProgress | null;
  result: DupesResult | null;
};

export type InstalledApp = {
  id: string;
  name: string;
  publisher: string;
  version: string;
  /** `YYYY-MM-DD`, or empty. */
  installDate: string;
  size: number;
  sizeSource: "measured" | "estimated" | "unknown";
  installLocation: string;
  perMachine: boolean;
};

/** Size of a file or folder the user added by hand. */
export type MeasuredPath = {
  path: string;
  size: number;
  files: number;
};

export type RemoveFailure = {
  path: string;
  reason: string;
};

export type RemoveResult = {
  removed: number;
  bytes: number;
  /** The items went to the Recycle Bin, so the space returns when it is emptied. */
  recycled: boolean;
  failed: RemoveFailure[];
  failedCount: number;
};
