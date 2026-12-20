export type StepsScope = "monitor" | "window";

export type StepsImageFormat = "png" | "jpeg";

export type StepsPhase = "idle" | "recording" | "paused" | "stopping";

export type StepsControlsMode = "pill" | "comment" | "hidden";

export type StepsSettings = {
  enabled: boolean;
  hotkey: string;
  /** Empty uses steps-recorder in Settings Sync, or the Documents default without sync. */
  folder: string;
  /** What each screenshot shows: the whole screen or only the window that was used. */
  scope: StepsScope;
  imageFormat: StepsImageFormat;
  /** 40 to 100. */
  jpegQuality: number;
  /** The recording stops on its own at this many steps. 10 to 2000. */
  maxSteps: number;
  highlightColor: string;
  captureKeyboard: boolean;
  /** Typed text is never stored, only that something was typed. Password fields are always masked. */
  maskAllText: boolean;
  /** Program file names whose windows are never recorded. */
  excludedApps: string[];
  minimizeOnStart: boolean;
  includeSystemInfo: boolean;
};

export type StepsState = {
  settings: StepsSettings;
  /** The folder sessions are saved to, with the default filled in. */
  folder: string;
};

export type StepsStartRequest = {
  /** Empty uses the saved setting. */
  scope?: StepsScope | "";
  title?: string;
  /** A screen or window id from the capture list. Empty follows the pointer. */
  target?: string;
};

export type StepsCaptureTarget = {
  id: string;
  kind: "display" | "window";
  label: string;
};

export type StepsStatus = {
  phase: StepsPhase;
  sessionId: string;
  steps: number;
  elapsedMs: number;
  masked: boolean;
  /** Description of the newest step. */
  last: string;
  maxSteps: number;
};

export type StepKind =
  | "click"
  | "doubleClick"
  | "rightClick"
  | "middleClick"
  | "drag"
  | "scroll"
  | "type"
  | "keys"
  | "focus"
  | "comment"
  | "screenshot";

export type StepElement = {
  name: string;
  controlType: string;
  automationId: string;
  parent: string;
  parentType: string;
  password: boolean;
};

/** A spot on a screenshot, as fractions of its width and height. */
export type StepPoint = {
  x: number;
  y: number;
};

/** A box on a screenshot, as fractions of its width and height. */
export type StepFrame = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type StepAnnotationKind = "arrow" | "box" | "text" | "blur";

/** Drawn on top of a screenshot. Corners are fractions of the image. */
export type StepAnnotation = {
  id: string;
  kind: StepAnnotationKind;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  color: string;
  text: string;
};

export type Step = {
  id: string;
  kind: StepKind;
  /** Milliseconds since the recording started, without pauses. */
  at: number;
  /** Unix milliseconds. */
  timestamp: number;
  description: string;
  /** The description was written by hand, so it is not rewritten. */
  edited: boolean;
  note: string;
  app: string;
  exe: string;
  window: string;
  element: StepElement | null;
  click: StepPoint | null;
  dragTo: StepPoint | null;
  target: StepFrame | null;
  text: string;
  masked: boolean;
  keys: string;
  /** How many times `keys` was pressed in a row. */
  count: number;
  /** Wheel notches. Positive is up or right. */
  scroll: number;
  horizontal: boolean;
  /** File name in the session folder. Empty for comments. */
  image: string;
  thumb: string;
  width: number;
  height: number;
  annotations: StepAnnotation[];
};

export type StepsMonitor = {
  width: number;
  height: number;
  /** Percent. */
  scale: number;
  primary: boolean;
};

export type StepsSystemInfo = {
  os: string;
  appVersion: string;
  monitors: StepsMonitor[];
};

export type StepsSession = {
  id: string;
  title: string;
  titleEdited: boolean;
  createdAt: number;
  endedAt: number;
  durationMs: number;
  scope: StepsScope;
  imageFormat: StepsImageFormat;
  highlightColor: string;
  system: StepsSystemInfo | null;
  steps: Step[];
};

export type StepsCounts = {
  clicks: number;
  typing: number;
  keys: number;
  scrolls: number;
  switches: number;
  comments: number;
  screenshots: number;
  /** Steps whose typed text was masked. */
  hidden: number;
};

export type StepsAppUse = {
  app: string;
  exe: string;
  steps: number;
  /** One-based step numbers. */
  first: number;
  last: number;
};

export type StepsSection = {
  app: string;
  window: string;
  /** One-based step numbers. */
  from: number;
  to: number;
};

export type StepsPause = {
  /** One-based step number the pause came after. */
  after: number;
  ms: number;
};

export type StepsSummary = {
  title: string;
  overview: string;
  durationMs: number;
  stepCount: number;
  counts: StepsCounts;
  apps: StepsAppUse[];
  sections: StepsSection[];
  pauses: StepsPause[];
};

export type StepsSessionView = {
  session: StepsSession;
  summary: StepsSummary;
  folder: string;
};

export type StepsSessionEntry = {
  id: string;
  title: string;
  createdAt: number;
  durationMs: number;
  stepCount: number;
  apps: string[];
  /** Thumbnail file name of the first step with a screenshot. */
  thumb: string;
  folder: string;
};

export type StepEdit = {
  id: string;
  description: string;
  edited: boolean;
  note: string;
  annotations: StepAnnotation[];
};

/** Steps that are left out are deleted. The order given is the new order. */
export type StepsSessionPatch = {
  id: string;
  title?: string;
  steps?: StepEdit[];
};

export type StepsExportFormat = "html" | "markdown" | "text" | "pdfView" | "pdfPrint" | "video" | "zip";

export type StepsExportRequest = {
  id: string;
  format: StepsExportFormat;
  path: string;
  highlight: boolean;
  notes: boolean;
  systemInfo: boolean;
};
