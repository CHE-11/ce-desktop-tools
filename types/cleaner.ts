export type CleanerTier = "recommended" | "review" | "info";

export type CleanerItem = {
  id: string;
  tier: CleanerTier;
  label: string;
  description: string;
  size: number;
  files: number;
  paths: string[];
  selectable: boolean;
};

export type CleanerScan = {
  items: CleanerItem[];
};

export type CleanerMeasured = {
  path: string;
  size: number;
  files: number;
};
