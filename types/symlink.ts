export type LinkKind = "fileSymlink" | "dirSymlink" | "junction" | "hardLink";

export interface SymlinkEnvStatus {
  isAdmin: boolean;
  developerMode: boolean;
  canCreateSymlinks: boolean;
}

export interface CreateLinkRequest {
  kind: LinkKind;
  linkPath: string;
  targetPath: string;
  relative: boolean;
  overwriteLink: boolean;
}

export interface CreateLinkResult {
  linkPath: string;
  targetPath: string;
  storedTarget: string;
  kind: LinkKind;
  mklinkCommand: string;
}

export interface InspectLinkResult {
  path: string;
  exists: boolean;
  isDir: boolean;
  isReparsePoint: boolean;
  linkKind: LinkKind | null;
  target: string | null;
  targetExists: boolean | null;
  hardLinkCount: number;
  volume: string;
}

export interface ScannedLink {
  path: string;
  name: string;
  kind: LinkKind;
  target: string;
  targetExists: boolean;
}
