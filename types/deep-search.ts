export type DeepSearchMatchKind = "name" | "content" | "path";

export type DeepSearchHit = {
  path: string;
  name: string;
  directory: boolean;
  matchKind: DeepSearchMatchKind;
  line: number | null;
  excerpt: string | null;
};

export type DeepSearchProgress = {
  id: number;
  scanned: number;
  matched: number;
  blocked: number;
  current: string;
  hits: DeepSearchHit[];
};

export type DeepSearchDone = {
  id: number;
  scanned: number;
  matched: number;
  blocked: number;
  cancelled: boolean;
  truncated: boolean;
};

export type DeepSearchStart = {
  id: number;
};

/** The `deepSearch` section of the settings file. */
export type DeepSearchSettings = {
  /** One rule per line, like a `.gitignore`. */
  ignore: string;
  showIgnore: boolean;
};
