/** Floating toolbar scale. 1 is the normal size of the bar and its icons. */
export const TOOLBAR_SCALE_MIN = 0.75;
export const TOOLBAR_SCALE_MAX = 1.5;

/** A saved scale, or the scale injected into a toolbar window before settings load. */
export function toolbarScaleOf(scale: number) {
  if (knownToolbarScale(scale)) return scale;
  const injected = window.__TOOLBAR_SCALE__;
  if (typeof injected === "number" && knownToolbarScale(injected)) return injected;
  return 1;
}

function knownToolbarScale(scale: number) {
  return Number.isFinite(scale) && scale >= TOOLBAR_SCALE_MIN && scale <= TOOLBAR_SCALE_MAX;
}
