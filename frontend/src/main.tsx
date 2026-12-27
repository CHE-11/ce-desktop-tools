import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";
import { applyAppearance, readAppearance } from "./lib/appearance";
import { installDevConsole } from "./lib/dev-feedback";
import { applyFontFamily, readFontFamily } from "./lib/font-family";
import { applySidebarZoom, applyZoom, readSidebarZoom, readZoom } from "./lib/zoom";
import { LauncherWindow } from "./components/Modules/Launcher/LauncherWindow";
import { PantherbarBar } from "./components/Modules/Pantherbar/PantherbarBar";
import "./index.css";
import { applyDensity, applySidebarDensity, readDensity, readSidebarDensity } from "./lib/density";
import { ColorEditorWindow } from "./components/Modules/ColorPicker/ColorEditorWindow";
import { RulerToolbar } from "./components/Modules/ScreenRuler/RulerToolbar";
import { PresentPalette } from "./components/Modules/Present/PresentPalette";
import { PresentStageWindow } from "./components/Modules/Present/PresentStageWindow";
import { RecordCamera } from "./components/Modules/Record/RecordCamera";
import { RecordControls } from "./components/Modules/Record/RecordControls";
import { RecordDraw } from "./components/Modules/Record/RecordDraw";
import { StepsControls } from "./components/Modules/StepsRecorder/StepsControls";

// The launcher, Pantherbar and overlay windows share this entry. Every tool page is
// behind this import, so those windows do not hold a copy of the whole app.
const HomePage = lazy(() => import("./Home.page").then((page) => ({ default: page.HomePage })));

if (import.meta.env.DEV) {
  installDevConsole();
}

const appearance = readAppearance();
applyAppearance(appearance.theme, appearance.colorMode);
applyDensity(readDensity());
applySidebarDensity(readSidebarDensity());
applyZoom(readZoom());
applySidebarZoom(readSidebarZoom());
applyFontFamily(readFontFamily());
installNoInputSuggestions();

const pantherbarWindow = window.__PANTHERBAR__ === true;
const launcherWindow = window.__LAUNCHER__ === true;
const screenRulerWindow = window.__SCREEN_RULER__ === true;
const colorPickerWindow = window.__COLOR_PICKER__ === true;
const recordControlsWindow = window.__RECORD_CONTROLS__ === true;
const recordCameraWindow = window.__RECORD_CAMERA__ === true;
const recordDrawWindow = window.__RECORD_DRAW__ === true;
const stepsControlsWindow = window.__STEPS_CONTROLS__ === true;
const presentStage = typeof window.__PRESENT_STAGE__ === "number" ? window.__PRESENT_STAGE__ : null;
const presentPaletteWindow = window.__PRESENT_PALETTE__ === true;
if (recordControlsWindow || recordCameraWindow || recordDrawWindow || stepsControlsWindow) {
  document.documentElement.dataset.window = "record";
} else if (presentStage !== null || presentPaletteWindow) {
  document.documentElement.dataset.window = "present";
} else if (pantherbarWindow) {
  document.documentElement.dataset.window = "pantherbar";
} else if (launcherWindow) {
  document.documentElement.dataset.window = "launcher";
} else if (screenRulerWindow) {
  document.documentElement.dataset.window = "screen-ruler";
} else if (colorPickerWindow) {
  document.documentElement.dataset.window = "color-picker";
}

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element is missing");
}

function WindowContent() {
  if (recordControlsWindow) {
    return <RecordControls />;
  }
  if (recordCameraWindow) {
    return <RecordCamera />;
  }
  if (recordDrawWindow) {
    return <RecordDraw />;
  }
  if (stepsControlsWindow) {
    return <StepsControls />;
  }
  if (presentStage !== null) {
    return <PresentStageWindow monitor={presentStage} />;
  }
  if (presentPaletteWindow) {
    return <PresentPalette />;
  }
  if (pantherbarWindow) {
    return <PantherbarBar />;
  }
  if (launcherWindow) {
    return <LauncherWindow />;
  }
  if (screenRulerWindow) {
    return <RulerToolbar />;
  }
  if (colorPickerWindow) {
    return <ColorEditorWindow />;
  }
  return <HomePage />;
}

createRoot(root).render(
  <StrictMode>
    <Suspense fallback={null}>
      <WindowContent />
    </Suspense>
  </StrictMode>,
);

const SUGGESTION_SKIP = new Set(["button", "checkbox", "color", "file", "hidden", "image", "radio", "range", "reset", "submit"]);

function installNoInputSuggestions() {
  const silence = (node: Node) => {
    if (!(node instanceof Element)) {
      return;
    }
    const fields: Element[] = [];
    if (node.matches("input, textarea, form")) {
      fields.push(node);
    }
    fields.push(...node.querySelectorAll("input, textarea, form"));
    for (const field of fields) {
      if (field instanceof HTMLFormElement) {
        field.autocomplete = "off";
        continue;
      }
      if (!(field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement)) {
        continue;
      }
      if (field instanceof HTMLInputElement && SUGGESTION_SKIP.has(field.type)) {
        continue;
      }
      field.autocomplete = "off";
      field.spellcheck = false;
      field.autocapitalize = "off";
      field.setAttribute("autocorrect", "off");
    }
  };

  silence(document.documentElement);
  const observer = new MutationObserver((mutations) => {
    for (const mutation of mutations) {
      mutation.addedNodes.forEach(silence);
    }
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });
}
