import type { TerminalScriptExtension } from "../../../../../types/app";
import type { ShellKind } from "../../../../../types/terminal";

export type PasteMode = "lines" | "block";

const SMART_QUOTES: [RegExp, string][] = [
  [/[\u2018\u2019\u201A\u201B]/g, "'"],
  [/[\u201C\u201D\u201E\u201F]/g, '"'],
  [/[\u2013\u2014]/g, "-"],
  [/\u00A0/g, " "],
];

export function normalizePaste(text: string, stripSmartQuotes: boolean) {
  let next = text.replace(/\r\n?/g, "\n");
  if (stripSmartQuotes) {
    for (const [pattern, replacement] of SMART_QUOTES) {
      next = next.replace(pattern, replacement);
    }
  }
  return next;
}

export function hasSmartQuotes(text: string) {
  return SMART_QUOTES.some(([pattern]) => text.search(pattern) >= 0);
}

/** Lines to run, without the trailing blank lines a copied block usually ends with. */
export function pasteLines(text: string) {
  const lines = text.split("\n");
  while (lines.length > 0 && lines[lines.length - 1].trim() === "") {
    lines.pop();
  }
  return lines;
}

export function isMultiline(text: string) {
  return pasteLines(normalizePaste(text, false)).length > 1;
}

export function quotePath(path: string, shell: ShellKind) {
  if (shell === "cmd") {
    return /[\s&()^,;=!'+]/.test(path) ? `"${path}"` : path;
  }
  return /[\s'`$&(){}@;,]/.test(path) ? `'${path.replace(/'/g, "''")}'` : path;
}

/** Clears the line being typed (Escape) and changes to `folder`. */
export function changeDirectory(folder: string, shell: ShellKind) {
  if (shell === "cmd") {
    return `\x1bcd /d "${folder}"\r`;
  }
  return `\x1bSet-Location -LiteralPath '${folder.replace(/'/g, "''")}'\r`;
}

/**
 * One line that runs a staged script file in the current session.
 * Escape clears a half-typed command, then Enter runs this line.
 * The script text stays in the file.
 */
export function scriptInvocation(path: string, extension: TerminalScriptExtension, shell: ShellKind) {
  const quoted = quotePath(path, shell);
  const command =
    extension === "ps1"
      ? `Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force; & ${quoted}`
      : `call ${quoted}`;
  return `\x1b${command}\r`;
}

/**
 * The chunks to send for a paste. Each line ends in CR.
 * LF is Ctrl+Enter in PSReadLine, which inserts the next line above the previous one.
 * Bracketed-paste markers are not a paste here: PSReadLine does not handle them, so they show up as text.
 */
export function pasteChunks(text: string, mode: PasteMode, shell: ShellKind): string[] {
  const lines = pasteLines(text);
  if (lines.length === 0) {
    return [];
  }
  if (mode === "lines") {
    return lines.map((line) => `${line}\r`);
  }
  if (shell === "cmd") {
    const commands = lines.map((line) => line.trim()).filter(Boolean);
    return commands.length === 0 ? [] : [`${commands.join(" & ")}\r`];
  }
  return [`& {\r${lines.join("\r")}\r}\r`];
}
