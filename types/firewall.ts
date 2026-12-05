export type FirewallDirection = "inbound" | "outbound";

export type FirewallAction = "allow" | "block" | "bypass" | "notconfigured";

export type FirewallProfile = "domain" | "private" | "public";

export type FirewallRule = {
  /** Unique Windows id. A GUID for rules created in the UI, or a fixed name for built-in rules. */
  name: string;
  displayName: string;
  description: string;
  enabled: boolean;
  direction: FirewallDirection | string;
  action: FirewallAction | string;
  profiles: FirewallProfile[];
  /** Empty means any program. */
  program: string;
  protocol: string;
  localPort: string;
  remotePort: string;
  group: string;
  /** Group text loaded with the rule. Differs from `group` after an edit. */
  groupLabel: string;
  /** Windows group id. Built-in rules store a resource string here. */
  groupKey: string;
};
