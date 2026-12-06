export type PermissionAppKind = "packaged" | "desktop";

export type PermissionApp = {
  /** Registry subkey: a package family name, or a desktop path with `#` for `\`. */
  key: string;
  kind: PermissionAppKind;
  name: string;
  /** Full path for a desktop app. Package family name for a Store app. */
  path: string;
  /** `null` when Windows has no value for this app. */
  allowed: boolean | null;
  inUse: boolean;
  /** Unix ms. 0 when never recorded. */
  lastUsedStart: number;
  lastUsedStop: number;
};

export type PermissionCapability = {
  id: string;
  label: string;
  allowed: boolean | null;
  /** The single "Let desktop apps access" switch. */
  desktopAllowed: boolean | null;
  apps: PermissionApp[];
};

export type PermissionCapabilityTarget = "all" | "desktop";

export type PermissionRule = {
  id: string;
  name: string;
  enabled: boolean;
  kind: PermissionAppKind;
  /** Program path for a desktop rule, package family name for a Store app rule. */
  program: string;
  capabilities: string[];
  /** Store app values from before the rule wrote Deny. Managed by the backend. */
  previous: Record<string, string | null>;
};

export type PermissionRulesState = {
  settingsFolder: string;
  rules: PermissionRule[];
  error: string | null;
};

export type PermissionBlockEvent = {
  at: number;
  ruleId: string;
  ruleName: string;
  program: string;
  capability: string;
  capabilityLabel: string;
  pid: number;
  outcome: "closed" | "error";
  detail: string;
};
