/// <reference types="vite/client" />

interface Window {
  __PANTHERBAR__?: boolean;
  __LAUNCHER__?: boolean;
  __SCREEN_RULER__?: boolean;
  __COLOR_PICKER__?: boolean;
  __RECORD_CONTROLS__?: boolean;
  __RECORD_CAMERA__?: boolean;
  __RECORD_DRAW__?: boolean;
  __STEPS_CONTROLS__?: boolean;
  __PRESENT_STAGE__?: number;
  __PRESENT_PALETTE__?: boolean;
  /** Injected into a Present or Record toolbar window. 1 is the normal size. */
  __TOOLBAR_SCALE__?: number;
}
