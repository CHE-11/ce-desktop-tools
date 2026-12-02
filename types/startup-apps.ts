export type StartupSource =
  | "run"
  | "runOnce"
  | "startupFolder"
  | "scheduledTask"
  | "service"
  | "winlogon"
  | "activeSetup";

export type StartupScope = "user" | "machine";

/** One program Windows starts at sign-in or boot. */
export type StartupItem = {
  id: string;
  name: string;
  /** The command line as Windows stores it. */
  command: string;
  /** The program file the command runs. Empty when it can't be found. */
  path: string;
  publisher: string;
  source: StartupSource;
  /** Registry key, folder, task folder, or service that holds the entry. */
  location: string;
  scope: StartupScope;
  enabled: boolean;
  canToggle: boolean;
  needsAdmin: boolean;
  isMicrosoft: boolean;
  fileMissing: boolean;
  /** Task Manager's Startup tab also lists this entry. */
  inTaskManager: boolean;
  /** When it runs, such as "At sign-in" or "At startup, delayed". */
  trigger: string;
};
