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

export interface PathPreset {
  id: string;
  label: string;
  dir: string;
  marker?: string;
}

export interface PathCheckRequest {
  dir: string;
  marker: string | null;
}

export interface PathCheck {
  dir: string;
  expanded: string;
  exists: boolean;
  markerExists: boolean | null;
}

export interface ImportPreview {
  systemAdd: string[];
  systemChange: string[];
  userAdd: string[];
  userChange: string[];
  systemCount: number;
  userCount: number;
}
