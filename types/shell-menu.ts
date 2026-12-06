export type ShellMenuScope = "user" | "machine";

export type ShellMenuCategory = "common" | "fileType" | "systemAssoc" | "application";

export interface ShellMenuItem {
  id: string;
  menuName: string;
  menuText: string;
  fileType: string;
  fileTypeDescription: string;
  extensions: string[];
  command: string;
  executable: string;
  publisher: string;
  description: string;
  isMicrosoft: boolean;
  enabled: boolean;
  extended: boolean;
  scope: ShellMenuScope;
  category: ShellMenuCategory;
  registryKey: string;
  needsAdmin: boolean;
  fileMissing: boolean;
}
