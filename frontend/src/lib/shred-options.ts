export const PASS_OPTIONS = [
  { value: 1, label: "1 pass", hint: "Random bytes" },
  { value: 3, label: "3 passes", hint: "Zeros, ones, random" },
  { value: 7, label: "7 passes", hint: "Alternating, then random" },
] as const;

export const DEFAULT_PASSES = 3;
