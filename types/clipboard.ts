export type Clip = {
  id: string;
  text: string;
  /** HTML fragment when the copy included rich text. Empty for plain text. */
  html: string;
  pinned: boolean;
  copiedAt: number;
};

export type ClipboardState = {
  locked: boolean;
  clips: Clip[];
  error: string | null;
};

export type ClipRule = {
  id: string;
  enabled: boolean;
  find: string;
  replace: string;
  caseInsensitive: boolean;
  purpose: string;
};

export type ClipCleaner = {
  enabled: boolean;
  rules: ClipRule[];
};

export type ClipCleanerPreview = {
  text: string;
  error: string | null;
};
