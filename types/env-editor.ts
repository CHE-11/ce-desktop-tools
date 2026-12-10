export type EnvScope = "user" | "system";

export type EnvValueKind = "string" | "expandString";

export type EnvEntryIssue = "missing" | "duplicate" | "empty" | "unresolvedVar" | "shouldBeExpand";

export interface EnvPathItem {
  raw: string;
  expanded: string;
  exists: boolean | null;
  isDuplicate: boolean;
  isEmpty: boolean;
  unresolvedVars: string[];
}

export interface EnvVarEntry {
  name: string;
  scope: EnvScope;
  kind: EnvValueKind;
  rawValue: string;
  expandedValue: string;
  isList: boolean;
  items: EnvPathItem[];
  singleExists: boolean | null;
  unresolvedVars: string[];
  shouldBeExpand: boolean;
  issues: EnvEntryIssue[];
  shadowedByUser: boolean;
  overridesSystem: boolean;
}

export interface EffectivePathItem {
  index: number;
  scope: EnvScope;
  raw: string;
  expanded: string;
  exists: boolean;
  isDuplicate: boolean;
  isEmpty: boolean;
}

export interface EnvSnapshot {
  system: EnvVarEntry[];
  user: EnvVarEntry[];
  effectivePath: EffectivePathItem[];
  isAdmin: boolean;
  issueCount: number;
  systemRegistryKey: string;
  userRegistryKey: string;
  /** Fully expanded values keyed by lowercase name, including process-only variables like APPDATA. */
  expansionVars: Record<string, string>;
}

export interface EnvVarWrite {
  scope: EnvScope;
  name: string;
  originalName: string | null;
  kind: EnvValueKind;
  value: string;
}

export interface WhereMatch {
  path: string;
  dir: string;
  scope: EnvScope;
  priority: number;
}

export type PathPresetCategory =
  | "languages"
  | "packages"
  | "editors"
  | "devops"
  | "cloud"
  | "databases"
  | "utilities";

export interface PathPreset {
  id: string;
  label: string;
  category: PathPresetCategory;
  /** May contain one `*` per folder name, resolved to the newest installed version. */
  dir: string;
  marker?: string;
}

export interface PathCheckRequest {
  dir: string;
  marker: string | null;
}

export interface PathCheck {
  dir: string;
  resolvedDir: string;
  expanded: string;
  exists: boolean;
  markerExists: boolean | null;
}

export type PathSuggestionReason = "binFolder" | "commandShims" | "cliPrograms";

export interface PathSuggestion {
  dir: string;
  expanded: string;
  label: string;
  source: string;
  reason: PathSuggestionReason;
  commands: string[];
  commandCount: number;
  newCommands: string[];
  newCommandCount: number;
}

export interface PathDiscovery {
  suggestions: PathSuggestion[];
  scannedDirs: number;
  truncated: boolean;
  elapsedMs: number;
}

export interface ImportPreview {
  systemAdd: string[];
  systemChange: string[];
  userAdd: string[];
  userChange: string[];
  systemCount: number;
  userCount: number;
}
