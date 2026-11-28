export const FONT_FAMILY_KEY = "ce-desktop-tools.font-family";
export const FONT_FAMILY_EVENT = "ce-desktop-tools-font-family";

export const DEFAULT_FONT_FAMILY = "Segoe UI";

export const FONT_FAMILY_OPTIONS = [
  { id: "Segoe UI", label: "Segoe UI" },
  { id: "Arial", label: "Arial" },
  { id: "Calibri", label: "Calibri" },
  { id: "Candara", label: "Candara" },
  { id: "Consolas", label: "Consolas" },
  { id: "Courier New", label: "Courier New" },
  { id: "Georgia", label: "Georgia" },
  { id: "Segoe UI Variable", label: "Segoe UI Variable" },
  { id: "Tahoma", label: "Tahoma" },
  { id: "Times New Roman", label: "Times New Roman" },
  { id: "Trebuchet MS", label: "Trebuchet MS" },
  { id: "Verdana", label: "Verdana" },
] as const;

export type FontFamilyId = (typeof FONT_FAMILY_OPTIONS)[number]["id"];

const FONT_FAMILY_STACK: Record<FontFamilyId, string> = {
  "Segoe UI": '"Segoe UI", ui-sans-serif, system-ui, sans-serif',
  Arial: "Arial, Helvetica, sans-serif",
  Calibri: 'Calibri, "Segoe UI", sans-serif',
  Candara: 'Candara, "Segoe UI", sans-serif',
  Consolas: 'Consolas, "Courier New", monospace',
  "Courier New": '"Courier New", Courier, monospace',
  Georgia: 'Georgia, "Times New Roman", serif',
  "Segoe UI Variable": '"Segoe UI Variable", "Segoe UI", ui-sans-serif, system-ui, sans-serif',
  Tahoma: 'Tahoma, "Segoe UI", sans-serif',
  "Times New Roman": '"Times New Roman", Times, serif',
  "Trebuchet MS": '"Trebuchet MS", "Segoe UI", sans-serif',
  Verdana: 'Verdana, Geneva, sans-serif',
};

export function normalizeFontFamily(value: string | null | undefined): FontFamilyId {
  if (typeof value !== "string") {
    return DEFAULT_FONT_FAMILY;
  }
  const trimmed = value.trim();
  const match = FONT_FAMILY_OPTIONS.find((option) => option.id.toLowerCase() === trimmed.toLowerCase());
  return match?.id ?? DEFAULT_FONT_FAMILY;
}

function readStored() {
  try {
    return localStorage.getItem(FONT_FAMILY_KEY);
  } catch {
    return null;
  }
}

export function readFontFamily() {
  return normalizeFontFamily(readStored());
}

export function applyFontFamily(family: string) {
  const next = normalizeFontFamily(family);
  const root = document.documentElement;
  root.dataset.fontFamily = next;
  root.style.setProperty("--app-font-family", FONT_FAMILY_STACK[next]);
}

function rememberFontFamily(family: FontFamilyId) {
  try {
    localStorage.setItem(FONT_FAMILY_KEY, family);
  } catch {
    // Ignore quota and private-mode failures; the font still applies for this session.
  }
  window.dispatchEvent(new CustomEvent(FONT_FAMILY_EVENT, { detail: family }));
}

export function publishFontFamily(value: string) {
  const next = normalizeFontFamily(value);
  applyFontFamily(next);
  rememberFontFamily(next);
  return next;
}
