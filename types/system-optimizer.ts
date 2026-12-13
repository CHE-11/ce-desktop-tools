export type FindingSeverity = "ok" | "info" | "warning";

export type WindowsInfo = {
  productName: string;
  displayVersion: string;
  currentBuild: string;
  ubr: number;
  lastBootUnix: number;
  uptimeSeconds: number;
};

export type MemoryInfo = {
  installedBytes: number;
  availableBytes: number;
  pagedPoolBytes: number;
  nonpagedPoolBytes: number;
  committedBytes: number;
  commitLimitBytes: number;
  commitPercent: number;
  pagesInputPerSec: number;
  pagesOutputPerSec: number;
  handleCount: number;
  processCount: number;
  threadCount: number;
};

export type CpuInfo = {
  percent: number;
  cores: number;
};

export type PagefileInfo = {
  usagePercent: number;
  diskBusyPercent: number;
  diskQueue: number;
};

export type DriveSpace = {
  letter: string;
  label: string;
  total: number;
  free: number;
};

export type ProcessRow = {
  pid: number;
  parentPid: number;
  name: string;
  path: string;
  commandLine: string;
  handles: number;
  privateBytes: number;
  workingSetBytes: number;
  threads: number;
  cpuPercent: number;
};

export type ProcessSnapshot = {
  liveProcesses: number;
  liveThreads: number;
  topHandles: ProcessRow[];
  topMemory: ProcessRow[];
  topThreads: ProcessRow[];
  topCpu: ProcessRow[];
};

export type PoolTagRow = {
  tag: string;
  nonpagedBytes: number;
  nonpagedCount: number;
  pagedBytes: number;
  pagedCount: number;
  totalBytes: number;
};

export type LockstepTag = {
  tag: string;
  pool: string;
  count: number;
  bytes: number;
  ratio: number;
  foundIn: string;
};

export type LeakSnapshot = {
  poolOk: boolean;
  poolError: string;
  procObjects: number;
  threadObjects: number;
  liveProcesses: number;
  liveThreads: number;
  zombies: number;
  zombiesPerDay: number;
  uptimeDays: number;
  lockstepTags: LockstepTag[];
  largestTags: PoolTagRow[];
};

export type DriverFile = {
  name: string;
  version: string;
  lastWriteUnix: number;
  present: boolean;
};

export type ThirdPartyDriver = {
  driver: string;
  company: string;
  version: string;
  path: string;
  file: string;
};

export type EventRow = {
  timeUnix: number;
  id: number;
  provider: string;
  message: string;
};

export type EventSnapshot = {
  error: string;
  exhaustion: EventRow[];
  hardware: EventRow[];
};

export type Hotfix = {
  id: string;
  installedOn: string;
};

export type StartupRow = {
  name: string;
  publisher: string;
  source: string;
  command: string;
  trigger: string;
  enabled: boolean;
};

export type SoftwareSnapshot = {
  startup: StartupRow[];
  agents: ProcessRow[];
  highHandles: ProcessRow[];
  codexLines: string[];
};

export type Finding = {
  severity: FindingSeverity | string;
  title: string;
  detail: string;
  nextStep: string;
};

export type SystemSnapshot = {
  collectedAt: number;
  isAdmin: boolean;
  windows: WindowsInfo;
  memory: MemoryInfo;
  cpu: CpuInfo;
  pagefile: PagefileInfo;
  drives: DriveSpace[];
  processes: ProcessSnapshot;
  leaks: LeakSnapshot;
  fsDrivers: DriverFile[];
  thirdPartyDrivers: ThirdPartyDriver[];
  events: EventSnapshot;
  hotfixes: Hotfix[];
  software: SoftwareSnapshot;
  findings: Finding[];
  notes: string[];
};

export type OpenAiKeyStatus = {
  saved: boolean;
};

export type ChatToolCall = {
  id: string;
  name: string;
  arguments: string;
};

export type ChatTurn = {
  role: "user" | "assistant" | "tool" | string;
  content: string;
  toolCallId?: string;
  toolCalls?: ChatToolCall[];
};

export type ChatRequest = {
  messages: ChatTurn[];
  snapshotSummary?: string;
  model?: string;
};

export type OpenAiModel = {
  id: string;
  ownedBy: string;
  created: number;
};

export type PendingScript = {
  id: string;
  reason: string;
  script: string;
};

export type ChatReply = {
  text: string;
  pending: PendingScript | null;
  assistant: ChatTurn;
};

export type ScriptResult = {
  stdout: string;
  stderr: string;
  exitCode: number;
  timedOut: boolean;
  cancelled: boolean;
  output: string;
};

export type LeakTestStatus = {
  running: boolean;
  cancelled: boolean;
  phase: string;
  launched: number;
  count: number;
  settleSeconds: number;
  before: number;
  after: number;
  increase: number;
  elapsedSeconds: number;
  result: string;
  message: string;
  error: string;
};
