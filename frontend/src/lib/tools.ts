export const TOOLS = [
  { id: "home", label: "Home", lockable: false },
  { id: "expansion", label: "Text Expansion", lockable: true },
  { id: "clipboard", label: "Clipboard", lockable: true },
  { id: "clip-cleaner", label: "Clip Cleaner", lockable: false },
  { id: "misspell", label: "Common misspells", lockable: false },
  { id: "date", label: "Date expander", lockable: false },
  { id: "ascii", label: "ASCII codes", lockable: false },
  { id: "calculator", label: "Calculator & Units", lockable: false },
  { id: "app-shortcuts", label: "Keyboard Shortcuts", lockable: false },
  { id: "rename", label: "Batch rename", lockable: false },
  { id: "pantherbar", label: "Pantherbar", lockable: false },
  { id: "launcher", label: "Launcher", lockable: false },
  { id: "folder-rules", label: "Folder Rules", lockable: false },
  { id: "processes", label: "Processes", lockable: false },
  { id: "startup-apps", label: "Startup Apps", lockable: false },
  { id: "storage", label: "Storage Optimizer", lockable: false },
  { id: "bleachbit", label: "BleachBit", lockable: false },
  { id: "recycle-bin", label: "Recycle Bin", lockable: false },
  { id: "network-explorer", label: "Network - Connections", lockable: false },
  { id: "network-firewall", label: "Network - Firewall", lockable: false },
  { id: "network-devices", label: "Network - Devices", lockable: false },
  { id: "permissions", label: "Permissions", lockable: false },
  { id: "add-to-desktop", label: "Add to Desktop", lockable: false },
  { id: "file-tools", label: "File Tools", lockable: false },
  { id: "deep-search", label: "Deep Search", lockable: false },
  { id: "file-associations", label: "File Associations", lockable: false },
  { id: "terminal", label: "Terminal", lockable: false },
  { id: "always-on-top", label: "Always On Top", lockable: false },
  { id: "screen-ruler", label: "Screen Ruler", lockable: false },
  { id: "color-picker", label: "Color Picker", lockable: false },
  { id: "record", label: "Record", lockable: false },
  { id: "steps-recorder", label: "Recorder - Steps", lockable: false },
  { id: "present", label: "Present", lockable: false },
  { id: "megaclip", label: "MegaClip", lockable: false },
] as const;

export type ToolId = (typeof TOOLS)[number]["id"];

export function isToolId(value: string): value is ToolId {
  return TOOLS.some((tool) => tool.id === value);
}
