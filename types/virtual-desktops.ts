export type VirtualDesktopsEdge = "top" | "bottom" | "left" | "right";

export type VirtualDesktopsSettings = {
  enabled: boolean;
  taskbarScroll: boolean;
  winScroll: boolean;
  reverseScroll: boolean;
  moveWindow: boolean;
  movePreviousHotkey: string;
  moveNextHotkey: string;
  dragMenu: boolean;
  dragEdge: VirtualDesktopsEdge;
  /** Percent along the edge, from the top or the left. */
  dragPosition: number;
};

export type VirtualDesktopsState = {
  settings: VirtualDesktopsSettings;
  desktopCount: number | null;
  moveError: string | null;
};
