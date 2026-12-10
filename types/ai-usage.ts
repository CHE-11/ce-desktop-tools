export type AiToolId = "claude" | "codex" | "cursor" | "gemini" | "opencode" | "copilot" | "grok";

export type AiUsageRange = "today" | "7d" | "30d" | "month" | "all";

/** `output` already includes `reasoning`. */
export type TokenCounts = {
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  reasoning: number;
  total: number;
};

export type SourceState = "ok" | "noData" | "notInstalled" | "error";

export type ToolStatus = {
  state: SourceState;
  message: string | null;
  dataPath: string | null;
  files: number;
};

export type UsageTotals = {
  tokens: TokenCounts;
  /** Estimated or reported cost in USD for tokens with a known price. */
  cost: number;
  unpricedTokens: number;
  sessions: number;
  requests: number;
  activeTools: number;
  lastHourTokens: number;
  /** Tokens per minute over the last hour. */
  burnRate: number;
};

export type DailyBucket = {
  /** Local date, `YYYY-MM-DD`. */
  day: string;
  tokens: number;
  cost: number;
  byTool: Partial<Record<AiToolId, number>>;
  byToolCost: Partial<Record<AiToolId, number>>;
  byModel: Record<string, number>;
  byModelCost: Record<string, number>;
};

export type ToolUsage = {
  tool: AiToolId;
  label: string;
  tokens: TokenCounts;
  cost: number;
  unpricedTokens: number;
  sessions: number;
  requests: number;
  lastActive: number | null;
  status: ToolStatus;
};

export type ModelUsage = {
  model: string;
  tools: AiToolId[];
  tokens: TokenCounts;
  cost: number;
  priced: boolean;
  requests: number;
  lastActive: number | null;
};

export type ProjectUsage = {
  project: string;
  path: string;
  tools: AiToolId[];
  tokens: TokenCounts;
  cost: number;
  sessions: number;
  requests: number;
  lastActive: number | null;
};

export type SessionUsage = {
  id: string;
  tool: AiToolId;
  project: string;
  path: string;
  model: string;
  tokens: TokenCounts;
  cost: number;
  priced: boolean;
  requests: number;
  startedAt: number;
  lastActive: number;
  running: boolean;
};

export type LimitState = "ok" | "notSignedIn" | "expired" | "stale" | "error" | "unavailable" | "off" | "checking";

export type LimitWindow = {
  id: string;
  label: string;
  usedPercent: number | null;
  used: number | null;
  limit: number | null;
  /** `requests`, `usd`, or null for a plain percentage. */
  unit: string | null;
  /** Unix milliseconds. */
  resetsAt: number | null;
  windowMinutes: number | null;
  detail: string | null;
};

export type LimitAccount = {
  tool: AiToolId;
  label: string;
  plan: string | null;
  state: LimitState;
  message: string | null;
  /** When these numbers were measured, in Unix milliseconds. */
  asOf: number | null;
  windows: LimitWindow[];
};

export type AiUsageSnapshot = {
  generatedAt: number;
  range: AiUsageRange;
  totals: UsageTotals;
  daily: DailyBucket[];
  /** The models the daily buckets name. Everything else is grouped as `Other`. */
  dailyModels: string[];
  tools: ToolUsage[];
  models: ModelUsage[];
  projects: ProjectUsage[];
  sessions: SessionUsage[];
  limits: LimitAccount[];
  limitsFetchedAt: number | null;
  liveLimits: boolean;
  refreshing: boolean;
};

/** The `aiUsage` section of the settings file. */
export type AiUsageSettings = {
  /** Ask providers for plan limits and Cursor usage. Off keeps the module offline. */
  liveLimits: boolean;
  /** Minutes between limit checks, 1 to 60. */
  refreshMinutes: number;
  /** Tool ids left out of the module. */
  hiddenTools: string[];
};
