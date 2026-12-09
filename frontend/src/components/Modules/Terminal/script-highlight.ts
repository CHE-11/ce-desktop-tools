import type { TerminalScriptExtension } from "../../../../../types/app";

export type ScriptTokenKind =
  | "text"
  | "comment"
  | "string"
  | "keyword"
  | "command"
  | "variable"
  | "number"
  | "parameter"
  | "type"
  | "label"
  | "operator"
  | "escape";

export type ScriptToken = {
  text: string;
  kind: ScriptTokenKind;
};

const HIGHLIGHT_LIMIT = 100_000;

const PS_KEYWORDS = new Set([
  "begin",
  "break",
  "catch",
  "class",
  "continue",
  "data",
  "default",
  "do",
  "dynamicparam",
  "else",
  "elseif",
  "end",
  "enum",
  "exit",
  "filter",
  "finally",
  "for",
  "foreach",
  "from",
  "function",
  "hidden",
  "if",
  "in",
  "inlinescript",
  "parallel",
  "param",
  "process",
  "return",
  "sequence",
  "static",
  "switch",
  "throw",
  "trap",
  "try",
  "until",
  "using",
  "var",
  "while",
  "workflow",
]);

const PS_OPERATORS = new Set([
  "eq",
  "ne",
  "gt",
  "ge",
  "lt",
  "le",
  "like",
  "notlike",
  "match",
  "notmatch",
  "contains",
  "notcontains",
  "in",
  "notin",
  "replace",
  "split",
  "join",
  "and",
  "or",
  "not",
  "xor",
  "band",
  "bor",
  "bxor",
  "bnot",
  "shl",
  "shr",
  "is",
  "isnot",
  "as",
  "f",
  "ceq",
  "cne",
  "cgt",
  "cge",
  "clt",
  "cle",
  "clike",
  "cnotlike",
  "cmatch",
  "cnotmatch",
  "creplace",
  "ccontains",
  "cnotcontains",
  "cin",
  "cnotin",
  "ieq",
  "ine",
  "igt",
  "ige",
  "ilt",
  "ile",
  "ilike",
  "inotlike",
  "imatch",
  "inotmatch",
  "ireplace",
  "icontains",
  "inotcontains",
  "iin",
  "inotin",
]);

const PS_VERBS = new Set([
  "add",
  "approve",
  "backup",
  "block",
  "build",
  "checkpoint",
  "clear",
  "close",
  "compare",
  "complete",
  "compress",
  "confirm",
  "connect",
  "convert",
  "convertfrom",
  "convertto",
  "copy",
  "debug",
  "deny",
  "disable",
  "disconnect",
  "dismount",
  "edit",
  "enable",
  "enter",
  "exit",
  "expand",
  "export",
  "find",
  "foreach",
  "format",
  "get",
  "grant",
  "group",
  "hide",
  "import",
  "initialize",
  "install",
  "invoke",
  "join",
  "limit",
  "lock",
  "measure",
  "merge",
  "mount",
  "move",
  "new",
  "open",
  "optimize",
  "out",
  "pop",
  "protect",
  "publish",
  "push",
  "read",
  "receive",
  "register",
  "remove",
  "rename",
  "repair",
  "request",
  "reset",
  "resize",
  "resolve",
  "restart",
  "restore",
  "resume",
  "revoke",
  "save",
  "search",
  "select",
  "send",
  "set",
  "show",
  "sort",
  "split",
  "start",
  "step",
  "stop",
  "submit",
  "suspend",
  "switch",
  "sync",
  "tee",
  "test",
  "trace",
  "unblock",
  "undo",
  "uninstall",
  "unlock",
  "unprotect",
  "unpublish",
  "unregister",
  "update",
  "use",
  "wait",
  "watch",
  "where",
  "write",
]);

const PS_ALIASES = new Set([
  "cat",
  "cd",
  "chdir",
  "cls",
  "copy",
  "cp",
  "curl",
  "del",
  "dir",
  "echo",
  "erase",
  "fl",
  "ft",
  "fw",
  "gal",
  "gc",
  "gci",
  "gcm",
  "gi",
  "gl",
  "gm",
  "gp",
  "gps",
  "gv",
  "history",
  "icm",
  "iex",
  "ii",
  "irm",
  "iwr",
  "kill",
  "ls",
  "man",
  "md",
  "mi",
  "move",
  "mv",
  "ni",
  "oh",
  "popd",
  "ps",
  "pushd",
  "pwd",
  "rd",
  "ren",
  "ri",
  "rm",
  "rni",
  "sal",
  "select",
  "si",
  "sl",
  "sleep",
  "sls",
  "sort",
  "sp",
  "start",
  "sv",
  "tee",
  "type",
  "wget",
  "where",
  "write",
]);

const CMD_KEYWORDS = new Set([
  "call",
  "else",
  "endlocal",
  "exit",
  "goto",
  "setlocal",
  "shift",
]);

const CMD_IF_WORDS = new Set(["cmdextversion", "defined", "errorlevel", "exist", "not"]);

const CMD_IF_ARGS = new Set(["cmdextversion", "defined", "errorlevel", "exist"]);

const CMD_COMPARISONS = new Set(["equ", "neq", "lss", "leq", "gtr", "geq"]);

const CMD_COMMANDS = new Set([
  "assoc",
  "attrib",
  "cd",
  "certutil",
  "chcp",
  "chdir",
  "choice",
  "clip",
  "cls",
  "cmd",
  "color",
  "copy",
  "curl",
  "date",
  "del",
  "dir",
  "echo",
  "erase",
  "explorer",
  "fc",
  "find",
  "findstr",
  "ftype",
  "git",
  "hostname",
  "ipconfig",
  "md",
  "mkdir",
  "mklink",
  "more",
  "move",
  "net",
  "netstat",
  "node",
  "notepad",
  "npm",
  "nslookup",
  "path",
  "pause",
  "ping",
  "pnpm",
  "popd",
  "powershell",
  "prompt",
  "pushd",
  "pwsh",
  "py",
  "python",
  "rd",
  "reg",
  "ren",
  "rename",
  "rmdir",
  "robocopy",
  "sc",
  "schtasks",
  "set",
  "sort",
  "start",
  "systeminfo",
  "tar",
  "taskkill",
  "tasklist",
  "timeout",
  "title",
  "type",
  "ver",
  "vol",
  "where",
  "whoami",
  "winget",
  "wmic",
  "xcopy",
]);

const PS_ASSIGN = new Set(["+=", "-=", "*=", "/=", "%=", "++", "--", "&&", "||", "..", ">>"]);

export function highlightScript(source: string, extension: TerminalScriptExtension): ScriptToken[] {
  if (!source) {
    return [];
  }
  if (source.length > HIGHLIGHT_LIMIT) {
    return [{ kind: "text", text: source }];
  }
  try {
    const tokens = extension === "ps1" ? highlightPowerShell(source) : highlightCmd(source);
    if (!covers(tokens, source)) {
      return [{ kind: "text", text: source }];
    }
    return tokens;
  } catch {
    return [{ kind: "text", text: source }];
  }
}

function covers(tokens: ScriptToken[], source: string) {
  let size = 0;
  for (const token of tokens) {
    size += token.text.length;
  }
  if (size !== source.length) {
    return false;
  }
  let out = "";
  for (const token of tokens) {
    out += token.text;
  }
  return out === source;
}

function push(tokens: ScriptToken[], kind: ScriptTokenKind, text: string) {
  if (!text) {
    return;
  }
  const last = tokens.at(-1);
  if (last && last.kind === kind) {
    last.text += text;
    return;
  }
  tokens.push({ kind, text });
}

function isDigit(ch: string | undefined) {
  return ch !== undefined && ch >= "0" && ch <= "9";
}

function isIdentStart(ch: string | undefined) {
  return ch !== undefined && ((ch >= "A" && ch <= "Z") || (ch >= "a" && ch <= "z") || ch === "_");
}

function isIdent(ch: string | undefined) {
  return isIdentStart(ch) || isDigit(ch);
}

function highlightPowerShell(source: string) {
  const tokens: ScriptToken[] = [];
  scanPowerShell(source, 0, tokens, source.length);
  return tokens;
}

function scanPowerShell(source: string, start: number, tokens: ScriptToken[], end: number) {
  let i = start;
  while (i < end) {
    const next = readPowerShell(source, i, tokens, end);
    if (next <= i) {
      push(tokens, "text", source[i] ?? "");
      i += 1;
    } else {
      i = next;
    }
  }
}

function readPowerShell(source: string, i: number, tokens: ScriptToken[], end: number) {
  if (source.startsWith("<#", i)) {
    const close = source.indexOf("#>", i + 2);
    const stop = close === -1 || close >= end ? end : close + 2;
    push(tokens, "comment", source.slice(i, stop));
    return stop;
  }
  if (source[i] === "#") {
    let j = i + 1;
    while (j < end && source[j] !== "\n" && source[j] !== "\r") {
      j += 1;
    }
    push(tokens, "comment", source.slice(i, j));
    return j;
  }
  if (isHereString(source, i, end)) {
    return scanHereString(source, i, tokens, end);
  }
  if (source[i] === "@") {
    const next = source[i + 1];
    if (next === "(" || next === "{") {
      push(tokens, "operator", `@${next}`);
      return i + 2;
    }
    if (isIdentStart(next)) {
      let j = i + 2;
      while (j < end && isIdent(source[j])) {
        j += 1;
      }
      push(tokens, "variable", source.slice(i, j));
      return j;
    }
    push(tokens, "text", "@");
    return i + 1;
  }
  if (source[i] === '"' || source[i] === "'") {
    return scanInterpolated(source, i, tokens, end, source[i] as '"' | "'");
  }
  if (source[i] === "$") {
    if (source[i + 1] === "(" && i + 1 < end) {
      push(tokens, "operator", "$(");
      return i + 2;
    }
    return scanVariable(source, i, tokens, end);
  }
  if (source[i] === "[") {
    return scanBracket(source, i, tokens, end);
  }
  if (source[i] === "`") {
    const stop = Math.min(end, i + (i + 1 < end ? 2 : 1));
    push(tokens, "escape", source.slice(i, stop));
    return stop;
  }
  if (source.startsWith("--%", i)) {
    let j = i + 3;
    while (j < end && source[j] !== "\n" && source[j] !== "\r") {
      j += 1;
    }
    push(tokens, "operator", "--%");
    push(tokens, "text", source.slice(i + 3, j));
    return j;
  }
  const pair = source.slice(i, i + 2);
  if (PS_ASSIGN.has(pair) && i + 2 <= end) {
    push(tokens, "operator", pair);
    return i + 2;
  }
  if (source[i] === "-" && isIdentStart(source[i + 1])) {
    let j = i + 2;
    while (j < end && isIdent(source[j])) {
      j += 1;
    }
    const word = source.slice(i + 1, j);
    if (PS_OPERATORS.has(word.toLowerCase())) {
      push(tokens, "operator", source.slice(i, j));
      return j;
    }
    if (source[j] === ":") {
      j += 1;
    }
    push(tokens, "parameter", source.slice(i, j));
    return j;
  }
  if (source[i] === "-" && (isDigit(source[i + 1]) || (source[i + 1] === "." && isDigit(source[i + 2])))) {
    const stop = scanNumberEnd(source, i, end);
    if (stop > i) {
      push(tokens, "number", source.slice(i, stop));
      return stop;
    }
  }
  if (isDigit(source[i]) || (source[i] === "." && isDigit(source[i + 1]))) {
    const stop = scanNumberEnd(source, i, end);
    if (stop > i) {
      push(tokens, "number", source.slice(i, stop));
      return stop;
    }
  }
  if (isIdentStart(source[i])) {
    return scanPsWord(source, i, tokens, end);
  }
  push(tokens, PS_PUNCT.has(source[i] ?? "") ? "operator" : "text", source[i] ?? "");
  return i + 1;
}

const PS_PUNCT = new Set(["(", ")", "{", "}", "]", ",", ";", "|", "&", "<", ">", "=", "+", "*", "/", "%", "!", ".", "?", ":"]);

function isHereString(source: string, i: number, end: number) {
  if (i + 3 > end || source[i] !== "@") {
    return false;
  }
  const quote = source[i + 1];
  if (quote !== '"' && quote !== "'") {
    return false;
  }
  let j = i + 2;
  if (source[j] === "\r") {
    j += 1;
  }
  return j < end && source[j] === "\n";
}

function scanHereString(source: string, i: number, tokens: ScriptToken[], end: number) {
  const quote = source[i + 1];
  let openerEnd = i + 2;
  if (source[openerEnd] === "\r") {
    openerEnd += 1;
  }
  if (source[openerEnd] === "\n") {
    openerEnd += 1;
  }
  const closer = `${quote}@`;
  let closeAt = end;
  for (let k = openerEnd; k < end; k += 1) {
    const atLine = k === openerEnd || source[k - 1] === "\n";
    if (atLine && source.startsWith(closer, k)) {
      closeAt = k;
      break;
    }
  }
  push(tokens, "string", source.slice(i, openerEnd));
  if (quote === "'") {
    push(tokens, "string", source.slice(openerEnd, closeAt));
  } else {
    scanInterpolated(source, openerEnd, tokens, closeAt, null);
  }
  if (closeAt < end) {
    const after = Math.min(end, closeAt + 2);
    push(tokens, "string", source.slice(closeAt, after));
    return after;
  }
  return end;
}

function scanInterpolated(source: string, i: number, tokens: ScriptToken[], end: number, closing: '"' | "'" | null) {
  const expandable = closing !== "'";
  let j = closing === null ? i : i + 1;
  let chunk = i;
  const flush = (to: number) => {
    if (to > chunk) {
      push(tokens, "string", source.slice(chunk, to));
    }
    chunk = to;
  };
  while (j < end) {
    const ch = source[j];
    if (closing !== null && ch === closing) {
      if (closing === "'" && source[j + 1] === "'") {
        flush(j);
        push(tokens, "escape", "''");
        j += 2;
        chunk = j;
        continue;
      }
      flush(j + 1);
      return j + 1;
    }
    if (expandable && ch === "`") {
      flush(j);
      const stop = Math.min(end, j + (j + 1 < end ? 2 : 1));
      push(tokens, "escape", source.slice(j, stop));
      j = stop;
      chunk = j;
      continue;
    }
    if (expandable && ch === "$" && isDollarExpr(source, j, end)) {
      flush(j);
      j = scanDollar(source, j, tokens, end);
      chunk = j;
      continue;
    }
    j += 1;
  }
  flush(j);
  return j;
}

function isDollarExpr(source: string, i: number, end: number) {
  const next = source[i + 1];
  if (i + 1 >= end || next === undefined) {
    return false;
  }
  return next === "(" || next === "{" || next === "$" || next === "?" || next === "^" || isIdentStart(next);
}

function scanDollar(source: string, i: number, tokens: ScriptToken[], end: number) {
  if (source[i + 1] === "(" && i + 1 < end) {
    const close = matchingParen(source, i + 1, end);
    if (close < end && source[close] === ")") {
      push(tokens, "operator", "$(");
      scanPowerShell(source, i + 2, tokens, close);
      push(tokens, "operator", ")");
      return close + 1;
    }
    push(tokens, "operator", "$(");
    return i + 2;
  }
  return scanVariable(source, i, tokens, end);
}

function scanVariable(source: string, i: number, tokens: ScriptToken[], end: number) {
  const next = source[i + 1];
  if (i + 1 >= end || next === undefined) {
    push(tokens, "text", "$");
    return i + 1;
  }
  if (next === "{") {
    const close = source.indexOf("}", i + 2);
    const stop = close === -1 || close >= end ? end : close + 1;
    push(tokens, "variable", source.slice(i, stop));
    return stop;
  }
  if (next === "$" || next === "?" || next === "^") {
    push(tokens, "variable", source.slice(i, i + 2));
    return i + 2;
  }
  if (isIdentStart(next)) {
    let j = i + 2;
    while (j < end && isIdent(source[j])) {
      j += 1;
    }
    if (source[j] === ":" && isIdentStart(source[j + 1])) {
      j += 1;
      while (j < end && isIdent(source[j])) {
        j += 1;
      }
    }
    push(tokens, "variable", source.slice(i, j));
    return j;
  }
  push(tokens, "text", "$");
  return i + 1;
}

function scanBracket(source: string, i: number, tokens: ScriptToken[], end: number) {
  const typeEnd = matchSimpleType(source, i, end);
  if (typeEnd > i) {
    push(tokens, "type", source.slice(i, typeEnd));
    return typeEnd;
  }
  let j = i + 1;
  if (isIdentStart(source[j])) {
    while (j < end && /[A-Za-z0-9_.]/.test(source[j] ?? "")) {
      j += 1;
    }
    let k = j;
    while (k < end && source[k] === " ") {
      k += 1;
    }
    if (source[k] === "(") {
      push(tokens, "type", source.slice(i, j));
      return j;
    }
  }
  push(tokens, "operator", "[");
  return i + 1;
}

function matchSimpleType(source: string, i: number, end: number) {
  let j = i + 1;
  if (!isIdentStart(source[j])) {
    return -1;
  }
  while (j < end && /[A-Za-z0-9_.]/.test(source[j] ?? "")) {
    j += 1;
  }
  if (source[j] === "[") {
    let k = j + 1;
    while (k < end && /[A-Za-z0-9_.\s]/.test(source[k] ?? "")) {
      k += 1;
    }
    if (source[k] !== "]") {
      return -1;
    }
    j = k + 1;
  }
  while (j < end && source[j] === " ") {
    j += 1;
  }
  if (source[j] !== "]") {
    return -1;
  }
  return j + 1;
}

function scanPsWord(source: string, i: number, tokens: ScriptToken[], end: number) {
  let j = i + 1;
  while (j < end && isIdent(source[j])) {
    j += 1;
  }
  while (source[j] === "-" && isIdentStart(source[j + 1])) {
    j += 1;
    while (j < end && isIdent(source[j])) {
      j += 1;
    }
  }
  const word = source.slice(i, j);
  const lower = word.toLowerCase();
  if (!word.includes("-") && PS_KEYWORDS.has(lower)) {
    push(tokens, "keyword", word);
  } else if (isCmdlet(word)) {
    push(tokens, "command", word);
  } else if (!word.includes("-") && PS_ALIASES.has(lower)) {
    push(tokens, "command", word);
  } else {
    push(tokens, "text", word);
  }
  return j;
}

function isCmdlet(word: string) {
  const dash = word.indexOf("-");
  if (dash <= 0 || dash !== word.lastIndexOf("-") || dash === word.length - 1) {
    return false;
  }
  const verb = word.slice(0, dash);
  const noun = word.slice(dash + 1);
  if (!isIdentStart(verb[0]) || !isIdentStart(noun[0])) {
    return false;
  }
  return PS_VERBS.has(verb.toLowerCase());
}

function scanNumberEnd(source: string, i: number, end: number) {
  let j = i;
  if (source[j] === "-" || source[j] === "+") {
    j += 1;
  }
  if (j + 1 < end && source[j] === "0" && (source[j + 1] === "x" || source[j + 1] === "X")) {
    let k = j + 2;
    const hex = k;
    while (k < end && /[0-9a-fA-F]/.test(source[k] ?? "")) {
      k += 1;
    }
    if (k > hex) {
      return withUnit(source, k);
    }
  }
  let sawDigit = false;
  while (j < end && isDigit(source[j])) {
    sawDigit = true;
    j += 1;
  }
  if (j < end && source[j] === ".") {
    let k = j + 1;
    let fraction = false;
    while (k < end && isDigit(source[k])) {
      fraction = true;
      k += 1;
    }
    if (fraction) {
      sawDigit = true;
      j = k;
    }
  }
  if (!sawDigit) {
    return i;
  }
  if (j < end && (source[j] === "e" || source[j] === "E")) {
    let k = j + 1;
    if (source[k] === "+" || source[k] === "-") {
      k += 1;
    }
    const exp = k;
    while (k < end && isDigit(source[k])) {
      k += 1;
    }
    if (k > exp) {
      j = k;
    }
  }
  return withUnit(source, j);
}

function withUnit(source: string, j: number) {
  const unit = source.slice(j, j + 2).toLowerCase();
  if ((unit === "kb" || unit === "mb" || unit === "gb" || unit === "tb" || unit === "pb") && !isIdent(source[j + 2])) {
    return j + 2;
  }
  return j;
}

function matchingParen(source: string, open: number, end: number) {
  let depth = 1;
  let i = open + 1;
  while (i < end) {
    if (source.startsWith("<#", i)) {
      const close = source.indexOf("#>", i + 2);
      i = close === -1 || close >= end ? end : close + 2;
      continue;
    }
    if (source[i] === "#") {
      i += 1;
      while (i < end && source[i] !== "\n" && source[i] !== "\r") {
        i += 1;
      }
      continue;
    }
    if (isHereString(source, i, end)) {
      const next = skipHereString(source, i, end);
      i = next > i ? next : i + 1;
      continue;
    }
    const ch = source[i];
    if (ch === '"' || ch === "'") {
      const next = skipPsString(source, i, end);
      i = next > i ? next : i + 1;
      continue;
    }
    if (ch === "`") {
      i = Math.min(end, i + 2);
      continue;
    }
    if (ch === "(") {
      depth += 1;
    } else if (ch === ")") {
      depth -= 1;
      if (depth === 0) {
        return i;
      }
    }
    i += 1;
  }
  return end;
}

function skipPsString(source: string, i: number, end: number) {
  const quote = source[i];
  if ((quote !== '"' && quote !== "'") || i >= end) {
    return Math.min(end, i + 1);
  }
  let j = i + 1;
  while (j < end) {
    if (quote === '"' && source[j] === "`") {
      j = Math.min(end, j + 2);
      continue;
    }
    if (quote === "'" && source[j] === "'" && source[j + 1] === "'") {
      j += 2;
      continue;
    }
    if (quote === '"' && source[j] === "$" && source[j + 1] === "(") {
      const close = matchingParen(source, j + 1, end);
      j = close < end ? close + 1 : end;
      continue;
    }
    if (source[j] === quote) {
      return j + 1;
    }
    j += 1;
  }
  return end;
}

function skipHereString(source: string, i: number, end: number) {
  const quote = source[i + 1];
  let j = i + 2;
  if (source[j] === "\r") {
    j += 1;
  }
  if (source[j] === "\n") {
    j += 1;
  }
  const body = j;
  const closer = `${quote}@`;
  while (j < end) {
    const atLine = j === body || source[j - 1] === "\n";
    if (atLine && source.startsWith(closer, j)) {
      return Math.min(end, j + 2);
    }
    j += 1;
  }
  return end;
}

function highlightCmd(source: string) {
  const tokens: ScriptToken[] = [];
  let i = 0;
  let command: boolean = true;
  let lineStart: boolean = true;
  let forDepth = 0;
  let expectEcho: boolean = false;
  let expectIf: boolean = false;
  let afterParen: boolean = false;
  let ifPhase: "no" | "cond" | "arg" | "rhs" = "no";
  let commandAfter: boolean = false;
  let continued: boolean = false;

  const dropLead = () => {
    command = false;
    lineStart = false;
    expectEcho = false;
    expectIf = false;
    afterParen = false;
  };

  const endsOperand = (index: number) => {
    const next = source[index];
    return (
      next === undefined ||
      next === " " ||
      next === "\t" ||
      next === "\r" ||
      next === "\n" ||
      next === "(" ||
      next === ")" ||
      next === "&" ||
      next === "|" ||
      next === ">" ||
      next === "<"
    );
  };

  const finishOperandAt = (index: number) => {
    if ((ifPhase === "arg" || ifPhase === "rhs") && endsOperand(index)) {
      ifPhase = "no";
      commandAfter = true;
    }
  };

  const advanceIfWord = (name: string) => {
    if (ifPhase !== "cond") {
      return;
    }
    if (name === "not") {
      return;
    }
    if (CMD_IF_ARGS.has(name)) {
      ifPhase = "arg";
      return;
    }
    if (CMD_COMPARISONS.has(name)) {
      ifPhase = "rhs";
    }
  };

  while (i < source.length) {
    const ch = source[i] ?? "";
    if (ch === "\r" || ch === "\n") {
      let j = i;
      if (source[j] === "\r") {
        j += 1;
      }
      if (source[j] === "\n") {
        j += 1;
      }
      push(tokens, "text", source.slice(i, j));
      i = j;
      if (continued) {
        continued = false;
      } else {
        command = true;
        lineStart = true;
        expectEcho = false;
        expectIf = false;
        afterParen = false;
        ifPhase = "no";
        commandAfter = false;
      }
      continue;
    }
    if (ch === " " || ch === "\t") {
      let j = i + 1;
      while (source[j] === " " || source[j] === "\t") {
        j += 1;
      }
      push(tokens, "text", source.slice(i, j));
      i = j;
      continue;
    }
    if (ch === "^") {
      const next = source[i + 1];
      if (next === "\r" || next === "\n" || next === undefined) {
        push(tokens, "escape", "^");
        i += 1;
        continued = next === "\r" || next === "\n";
        continue;
      }
      push(tokens, "escape", source.slice(i, i + 2));
      i += 2;
      dropLead();
      continue;
    }
    if (ch === ":" && lineStart) {
      let j = i + 1;
      while (j < source.length && source[j] !== "\n" && source[j] !== "\r") {
        j += 1;
      }
      push(tokens, source[i + 1] === ":" ? "comment" : "label", source.slice(i, j));
      i = j;
      dropLead();
      continue;
    }
    if (command && startsWithWord(source, i, "rem")) {
      let j = i;
      while (j < source.length && source[j] !== "\n" && source[j] !== "\r") {
        j += 1;
      }
      push(tokens, "comment", source.slice(i, j));
      i = j;
      dropLead();
      continue;
    }
    if (ch === "@" && command) {
      push(tokens, "operator", "@");
      i += 1;
      lineStart = false;
      continue;
    }
    if (ch === '"') {
      i = scanCmdString(source, i, tokens);
      dropLead();
      finishOperandAt(i);
      continue;
    }
    const variable = readCmdVariable(source, i);
    if (variable !== null) {
      push(tokens, "variable", source.slice(i, variable));
      i = variable;
      dropLead();
      finishOperandAt(i);
      continue;
    }
    const redirect = isDigit(ch) && (source[i + 1] === ">" || source[i + 1] === "<");
    if (redirect || ch === "&" || ch === "|" || ch === ">" || ch === "<" || ch === "(" || ch === ")") {
      const op = readCmdOperator(source, i);
      if (op) {
        push(tokens, "operator", source.slice(i, op.end));
        i = op.end;
        command = op.command;
        lineStart = false;
        expectEcho = false;
        expectIf = false;
        afterParen = source[op.end - 1] === ")";
        if (op.command) {
          ifPhase = "no";
          commandAfter = false;
        } else {
          finishOperandAt(i);
        }
        continue;
      }
    }
    if (ch === "=") {
      const eq = source[i + 1] === "=";
      push(tokens, "operator", eq ? "==" : "=");
      i += eq ? 2 : 1;
      dropLead();
      if (eq && ifPhase === "cond") {
        ifPhase = "rhs";
      } else {
        finishOperandAt(i);
      }
      continue;
    }
    if (ch === "/" && /[A-Za-z?]/.test(source[i + 1] ?? "")) {
      let j = i + 2;
      while (/[A-Za-z0-9?]/.test(source[j] ?? "")) {
        j += 1;
      }
      push(tokens, "parameter", source.slice(i, j));
      i = j;
      dropLead();
      continue;
    }
    if (ch === ":" && isIdentStart(source[i + 1])) {
      let j = i + 1;
      while (/[A-Za-z0-9_-]/.test(source[j] ?? "")) {
        j += 1;
      }
      push(tokens, "label", source.slice(i, j));
      i = j;
      dropLead();
      continue;
    }
    if (isIdentStart(ch)) {
      if (commandAfter) {
        command = true;
        commandAfter = false;
      }
      let j = i + 1;
      while (isIdent(source[j])) {
        j += 1;
      }
      let dotted = false;
      if (source.slice(i, j).toLowerCase() === "echo" && source[j] === ".") {
        j += 1;
        dotted = true;
      }
      const word = source.slice(i, j);
      const name = word.toLowerCase();
      let kind: ScriptTokenKind = "text";
      if (expectEcho && (name === "on" || name === "off")) {
        kind = "keyword";
      } else if (command && name === "for") {
        kind = "keyword";
        forDepth += 1;
      } else if (forDepth > 0 && (name === "in" || name === "do")) {
        kind = "keyword";
        if (name === "do") {
          forDepth -= 1;
          commandAfter = true;
        }
      } else if ((command || afterParen) && name === "else") {
        kind = "keyword";
        ifPhase = "no";
      } else if ((command || expectIf) && name === "if") {
        kind = "keyword";
        ifPhase = "cond";
        commandAfter = false;
      } else if (ifPhase === "cond" && CMD_IF_WORDS.has(name)) {
        kind = "keyword";
      } else if (ifPhase === "cond" && CMD_COMPARISONS.has(name)) {
        kind = "operator";
      } else if (command && CMD_KEYWORDS.has(name)) {
        kind = "keyword";
      } else if (command && (dotted || CMD_COMMANDS.has(dotted ? "echo" : name))) {
        kind = "command";
      }
      push(tokens, kind, word);
      i = j;
      command = false;
      lineStart = false;
      afterParen = false;
      expectIf = kind === "keyword" && name === "else";
      expectEcho = kind === "command" && name === "echo" && !dotted;
      const phaseBefore: "no" | "cond" | "arg" | "rhs" = ifPhase;
      advanceIfWord(name);
      if (phaseBefore === ifPhase) {
        finishOperandAt(j);
      }
      continue;
    }
    if (isDigit(ch)) {
      let j = i + 1;
      while (isDigit(source[j])) {
        j += 1;
      }
      if (isIdentStart(source[j])) {
        while (isIdent(source[j])) {
          j += 1;
        }
        push(tokens, "text", source.slice(i, j));
      } else {
        push(tokens, "number", source.slice(i, j));
      }
      i = j;
      dropLead();
      finishOperandAt(i);
      continue;
    }
    push(tokens, "text", ch);
    i += 1;
    dropLead();
    finishOperandAt(i);
  }
  return tokens;
}

function startsWithWord(source: string, i: number, word: string) {
  if (source.slice(i, i + word.length).toLowerCase() !== word) {
    return false;
  }
  return !isIdent(source[i + word.length]);
}

function scanCmdString(source: string, i: number, tokens: ScriptToken[]) {
  let j = i + 1;
  let chunk = i;
  const flush = (to: number) => {
    if (to > chunk) {
      push(tokens, "string", source.slice(chunk, to));
    }
    chunk = to;
  };
  while (j < source.length && source[j] !== '"' && source[j] !== "\n" && source[j] !== "\r") {
    if (source[j] === "^" && j + 1 < source.length && source[j + 1] !== "\n" && source[j + 1] !== "\r") {
      flush(j);
      push(tokens, "escape", source.slice(j, j + 2));
      j += 2;
      chunk = j;
      continue;
    }
    const variable = readCmdVariable(source, j);
    if (variable !== null && variable > j) {
      flush(j);
      push(tokens, "variable", source.slice(j, variable));
      j = variable;
      chunk = j;
      continue;
    }
    j += 1;
  }
  if (source[j] === '"') {
    j += 1;
  }
  flush(j);
  return j;
}

function readCmdVariable(source: string, i: number) {
  if (source[i] === "%") {
    return matchPercent(source, i);
  }
  if (source[i] === "!") {
    return matchBang(source, i);
  }
  return null;
}

function matchPercent(source: string, i: number) {
  const next = source[i + 1];
  if (next === "%") {
    if (source[i + 2] === "~") {
      let j = i + 3;
      while (/[A-Za-z]/.test(source[j] ?? "")) {
        j += 1;
      }
      return j > i + 3 ? j : null;
    }
    if (/[A-Za-z0-9*]/.test(source[i + 2] ?? "")) {
      return i + 3;
    }
    return null;
  }
  if (next === "~") {
    let j = i + 2;
    while (/[A-Za-z]/.test(source[j] ?? "")) {
      j += 1;
    }
    if (/[0-9*]/.test(source[j] ?? "")) {
      return j + 1;
    }
    return null;
  }
  if (/[0-9*]/.test(next ?? "")) {
    return i + 2;
  }
  if (!isIdentStart(next)) {
    return null;
  }
  let j = i + 2;
  while (isIdent(source[j])) {
    j += 1;
  }
  if (source[j] === "%" && j > i + 1) {
    return j + 1;
  }
  return null;
}

function matchBang(source: string, i: number) {
  if (!isIdentStart(source[i + 1])) {
    return null;
  }
  let j = i + 2;
  while (isIdent(source[j])) {
    j += 1;
  }
  if (source[j] === "!" && j - i < 128) {
    return j + 1;
  }
  return null;
}

function readCmdOperator(source: string, i: number) {
  const two = source.slice(i, i + 2);
  if (two === "&&" || two === "||") {
    return { end: i + 2, command: true };
  }
  let j = i;
  if (isDigit(source[j]) && (source[j + 1] === ">" || source[j + 1] === "<")) {
    j += 1;
  }
  if (source[j] === ">" || source[j] === "<") {
    j += 1;
    if (source[j] === ">" || source[j] === "<") {
      j += 1;
    }
    if (source[j] === "&" && isDigit(source[j + 1])) {
      j += 2;
    }
    return { end: j, command: false };
  }
  const ch = source[i];
  if (ch === "&" || ch === "|") {
    return { end: i + 1, command: true };
  }
  if (ch === "(") {
    return { end: i + 1, command: true };
  }
  if (ch === ")") {
    return { end: i + 1, command: false };
  }
  return null;
}
