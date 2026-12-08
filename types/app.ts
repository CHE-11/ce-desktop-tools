export type AppSettings = {
  settingsFolder: string;
  settingsFile: string;
  shared: boolean;
  warning: string | null;
  fontZoom: number;
  density: string;
  fontFamily: string;
  sidebarZoom: number;
  sidebarDensity: string;
  theme: string;
  colorMode: string;
  toolbarLabels: boolean;
  runAtStartup: boolean;
  /** Minutes an unlock lasts before the vault locks itself. */
  vaultLockMinutes: number;
  /** Module ids hidden from the sidebar. An empty list shows every module. */
  hiddenModules: string[];
};

/** File extension that picks which shell can run the script. */
export type TerminalScriptExtension = "ps1" | "cmd" | "bat";

export type TerminalScript = {
  id: string;
  name: string;
  /** Without the leading dot — `ps1` for PowerShell, `cmd`/`bat` for Command Prompt. */
  extension: TerminalScriptExtension;
  body: string;
};

export type TerminalSettings = {
  defaultShell: "cmd" | "powershell" | "pwsh";
  copyOnSelect: boolean;
  confirmMultilinePaste: boolean;
  fontSize: number;
  showScripts: boolean;
  scripts: TerminalScript[];
};
