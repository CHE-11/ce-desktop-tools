const DRIVE = /^[a-zA-Z]:$/;

export type SearchChip = {
  raw: string;
  kind: "word" | "folder" | "file";
  parts: string[];
};

export function parseSearch(input: string): SearchChip[] {
  return tokenize(input).flatMap((raw) => {
    const chip = classify(raw);
    return chip ? [chip] : [];
  });
}

export function canSearch(chips: SearchChip[]) {
  return chips.some((chip) => chip.kind === "word" || chip.kind === "folder" || chip.kind === "file");
}

/** A leading `!` is an ignore rule. Those belong in the Ignore panel. */
export function ignoreInSearch(input: string) {
  return tokenize(input).some((raw) => raw.startsWith("!") || raw.startsWith(":!"));
}

export function searchWords(chips: SearchChip[]) {
  return chips.filter((chip) => chip.kind === "word").map((chip) => chip.parts[0] ?? chip.raw);
}

export function folderParts(chips: SearchChip[]) {
  return chips.filter((chip) => chip.kind === "folder").flatMap((chip) => chip.parts);
}

export function gitPath(path: string) {
  return path.replace(/\\/g, "/");
}

export function splitHighlights(text: string, words: string[]) {
  const needles = words.map((word) => word.trim()).filter((word) => word.length > 0);
  if (needles.length === 0 || text.length === 0) {
    return [{ text, hit: false }];
  }
  const lower = text.toLowerCase();
  const marks: { start: number; end: number }[] = [];
  for (const needle of needles) {
    const target = needle.toLowerCase();
    let from = 0;
    while (from < lower.length) {
      const found = lower.indexOf(target, from);
      if (found < 0) {
        break;
      }
      marks.push({ start: found, end: found + target.length });
      from = found + target.length;
    }
  }
  marks.sort((left, right) => left.start - right.start || left.end - right.end);
  const merged: { start: number; end: number }[] = [];
  for (const mark of marks) {
    const last = merged[merged.length - 1];
    if (last && mark.start <= last.end) {
      last.end = Math.max(last.end, mark.end);
    } else {
      merged.push({ ...mark });
    }
  }
  const parts: { text: string; hit: boolean }[] = [];
  let cursor = 0;
  for (const mark of merged) {
    if (mark.start > cursor) {
      parts.push({ text: text.slice(cursor, mark.start), hit: false });
    }
    parts.push({ text: text.slice(mark.start, mark.end), hit: true });
    cursor = mark.end;
  }
  if (cursor < text.length) {
    parts.push({ text: text.slice(cursor), hit: false });
  }
  return parts.length > 0 ? parts : [{ text, hit: false }];
}

function tokenize(input: string) {
  const tokens: string[] = [];
  let index = 0;
  while (index < input.length) {
    while (index < input.length && /\s/.test(input[index] ?? "")) {
      index += 1;
    }
    if (index >= input.length) {
      break;
    }
    if (input[index] === '"') {
      const end = input.indexOf('"', index + 1);
      if (end < 0) {
        const word = input.slice(index + 1).trim();
        if (word) {
          tokens.push(word);
        }
        break;
      }
      const word = input.slice(index + 1, end).trim();
      if (word) {
        tokens.push(word);
      }
      index = end + 1;
      continue;
    }
    let end = index;
    while (end < input.length && !/\s/.test(input[end] ?? "")) {
      end += 1;
    }
    tokens.push(input.slice(index, end));
    index = end;
  }
  return tokens;
}

function classify(raw: string): SearchChip | null {
  if (!raw || raw.startsWith("!") || raw.startsWith(":!")) {
    return null;
  }
  if (raw.includes("*") || raw.includes("?")) {
    return { raw, kind: "file", parts: fileParts(raw) };
  }
  if (raw.includes("/") || raw.includes("\\")) {
    const parts = pathParts(raw);
    if (parts.length === 0) {
      return null;
    }
    return { raw, kind: "folder", parts };
  }
  return { raw, kind: "word", parts: [raw] };
}

function pathParts(token: string) {
  return token.split(/[\\/]/).filter((part) => part && part !== "." && !DRIVE.test(part));
}

function fileParts(token: string) {
  return token.replace(/\\/g, "/").split("/").filter((part) => part && part !== "." && !DRIVE.test(part));
}
