import type { TerminalScriptExtension } from "../../../../../types/app";

export function toggleScriptComment(value: string, from: number, to: number, extension: TerminalScriptExtension) {
  const ps = extension === "ps1";
  const selected = from !== to;
  // A selection ending at column zero excludes the following line.
  const last = selected && value[to - 1] === "\n" ? to - 1 : to;
  let start = value.lastIndexOf("\n", from - 1) + 1;
  if (from === 0) start = 0;
  const newline = value.indexOf("\n", last);
  const end = newline < 0 ? value.length : newline;
  // Selecting the tail of a PowerShell command leaves its prefix executable.
  if (ps && selected && last === end && !value.slice(from, end).includes("\n") &&
      /\S/.test(value.slice(start, from)) && /\s/.test(value[from - 1])) {
    start = from;
  }
  const source = value.slice(start, end);
  let text: string;
  if (ps && source.startsWith("<#\n") && source.endsWith("\n#>") && !source.slice(3, -3).includes("#>")) {
    text = source.slice(3, -3);
  } else if (ps && source.includes("\n") && !source.includes("#>") && !source.includes("<#")) {
    text = `<#\n${source}\n#>`;
  } else {
    const marker = ps ? /^(\s*)# ?/ : /^(\s*)rem(?:[ \t]|$)/i;
    const lines = source.split("\n");
    const remove = lines.every((line) => marker.test(line));
    text = lines.map((line) => remove
      ? line.replace(marker, "$1")
      : line.replace(/^\s*/, ps ? "$&# " : "$&REM "),
    ).join("\n");
  }
  const caret = Math.max(start, from + text.length - source.length);
  return { start, end, text, anchor: selected ? start : caret, focus: selected ? start + text.length : caret };
}
