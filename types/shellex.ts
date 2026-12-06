export type ShellExType =
  | "contextMenu"
  | "propertySheet"
  | "iconOverlay"
  | "dragDrop"
  | "thumbnail"
  | "preview"
  | "iconHandler"
  | "infoTip"
  | "copyHook"
  | "columnHandler"
  | "dropHandler"
  | "dataHandler"
  | "namespace"
  | "browserHelper"
  | "shellExecuteHook"
  | "approved"
  | "other";

export type BlockedScope = "none" | "user" | "machine" | "both";

export interface ShellExItem {
  id: string;
  clsid: string;
  name: string;
  description: string;
  extensionType: ShellExType;
  extensionTypes: ShellExType[];
  productName: string;
  company: string;
  version: string;
  filename: string;
  threadingModel: string;
  bitness: string;
  fileTypes: string[];
  registryKey: string;
  enabled: boolean;
  blockedScope: BlockedScope;
  needsAdminToEnable: boolean;
  isMicrosoft: boolean;
  fileMissing: boolean;
  overlaySlot: number | null;
}
