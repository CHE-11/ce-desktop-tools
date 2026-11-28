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
};

export type TerminalScript = {
  id: string;
  name: string;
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
