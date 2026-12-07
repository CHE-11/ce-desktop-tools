import type { PathPreset } from "../../../../../types/env-editor";

export const PATH_PRESETS: PathPreset[] = [
  { id: "opencode", label: "opencode", dir: "%USERPROFILE%\\.opencode\\bin", marker: "opencode.exe" },
  { id: "claude", label: "Claude Code", dir: "%USERPROFILE%\\.local\\bin", marker: "claude.exe" },
  { id: "npm", label: "npm global packages", dir: "%APPDATA%\\npm" },
  { id: "pnpm", label: "pnpm global", dir: "%LOCALAPPDATA%\\pnpm", marker: "pnpm.exe" },
  { id: "bun", label: "Bun", dir: "%USERPROFILE%\\.bun\\bin", marker: "bun.exe" },
  { id: "cargo", label: "Cargo / Rust", dir: "%USERPROFILE%\\.cargo\\bin", marker: "cargo.exe" },
  { id: "deno", label: "Deno", dir: "%USERPROFILE%\\.deno\\bin", marker: "deno.exe" },
  { id: "go", label: "Go tools", dir: "%USERPROFILE%\\go\\bin" },
  { id: "dotnet-tools", label: ".NET tools", dir: "%USERPROFILE%\\.dotnet\\tools" },
  { id: "scoop", label: "Scoop shims", dir: "%USERPROFILE%\\scoop\\shims" },
  { id: "winget", label: "WinGet links", dir: "%LOCALAPPDATA%\\Microsoft\\WinGet\\Links" },
  { id: "vscode", label: "VS Code CLI", dir: "%LOCALAPPDATA%\\Programs\\Microsoft VS Code\\bin", marker: "code.cmd" },
  { id: "cursor", label: "Cursor CLI", dir: "%LOCALAPPDATA%\\Programs\\cursor\\resources\\app\\bin", marker: "cursor.cmd" },
];
