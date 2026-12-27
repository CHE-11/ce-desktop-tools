export type MegaClipSettings = {
  enabled: boolean;
  /** Milliseconds a paste borrows the clipboard before the previous contents return. */
  restoreDelayMs: number;
  trimTrailingWhitespace: boolean;
  showTips: boolean;
  tipDurationMs: number;
};

export type MegaClipState = {
  settings: MegaClipSettings;
  /** Stored snippets, oldest first. They live only in memory. */
  snippets: string[];
  /** Index of the snippet Ctrl+Alt+V pastes next. */
  next: number;
  hookActive: boolean;
};
