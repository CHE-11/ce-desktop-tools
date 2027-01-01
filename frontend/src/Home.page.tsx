import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useState } from "react";
import type { AppSettings } from "../../types/app";
import type { ExpansionHookHealth, ExpansionState, Snippet } from "../../types/expansion";
import { AppSidebar } from "./components/AppSidebar";
import { SettingsDialog } from "./components/Dialogs/Settings/SettingsDialog";
import { UpdateDialog } from "./components/Dialogs/UpdateDialog";
import { StatusBar } from "./components/StatusBar";
import { Toolbar } from "./components/Toolbar";
import { HomePage as HomeModules } from "./components/Modules/HomePage/HomePage";
import { TextExpansion } from "./components/Modules/TextExpansion/TextExpansion";
import { CommonMisspells } from "./components/Modules/CommonMisspells/CommonMisspells";
import { DateExpander } from "./components/Modules/DateExpander/DateExpander";
import { AsciiCodes } from "./components/Modules/AsciiCodes/AsciiCodes";
import { CalculatorUnits } from "./components/Modules/CalculatorUnits/CalculatorUnits";
import { Clipboard } from "./components/Modules/Clipboard/Clipboard";
import { ClipCleaner } from "./components/Modules/ClipCleaner/ClipCleaner";
import { KeyboardShortcuts } from "./components/Modules/KeyboardShortcuts/KeyboardShortcuts";
import { BatchRename } from "./components/Modules/BatchRename/BatchRename";
import { Pantherbar } from "./components/Modules/Pantherbar/Pantherbar";
import { AlwaysOnTop } from "./components/Modules/AlwaysOnTop/AlwaysOnTop";
import { FolderRules } from "./components/Modules/FolderRules/FolderRules";
import { Processes } from "./components/Modules/Processes/Processes";
import { SoundMixer } from "./components/Modules/SoundMixer/SoundMixer";
import { StartupApps } from "./components/Modules/StartupApps/StartupApps";
import { StorageOptimizer } from "./components/Modules/StorageOptimizer/StorageOptimizer";
import { BleachBit } from "./components/Modules/BleachBit/BleachBit";
import { RecycleBin } from "./components/Modules/RecycleBin/RecycleBin";
import { NetworkFirewall } from "./components/Modules/Network_Firewall/NetworkFirewall";
import { NetworkConnections } from "./components/Modules/Network_Connections/NetworkConnections";
import { NetworkDevices } from "./components/Modules/Network_Devices/NetworkDevices";
import { Permissions } from "./components/Modules/Permissions/Permissions";
import { FileTools } from "./components/Modules/FileTools/FileTools";
import { DeepSearch } from "./components/Modules/DeepSearch/DeepSearch";
import { AddToDesktop } from "./components/Modules/AddToDesktop/AddToDesktop";
import { FileAssociations } from "./components/Modules/FileAssociations/FileAssociations";
import { TerminalTool } from "./components/Modules/Terminal/Terminal";
import { applyUserThemeCss, normalizeColorMode, normalizeTheme, publishAppearance } from "./lib/appearance";
import { publishDensity, publishSidebarDensity } from "./lib/density";
import { publishFontFamily } from "./lib/font-family";
import { appSettings, themeCss } from "./lib/app-client";
import { useDevFeedback } from "./lib/dev-feedback";
import { expansionState, lockVault, saveExpansions, setExpansionEnabled, unlockVault, createVaultPin } from "./lib/expansion-client";
import { messageOf } from "./lib/message";
import { isToolId, TOOLS, type ToolId } from "./lib/tools";
import { publishHiddenModules, useHiddenModules } from "./lib/hidden-modules";
import { publishToolbarLabels, readToolbarLabels } from "./lib/toolbar-labels";
import { useAppUpdate } from "./lib/use-app-update";
import { alwaysOnTop, openAppWindow, setAlwaysOnTop } from "./lib/window-client";
import { publishSidebarZoom, publishZoom } from "./lib/zoom";
import { VaultLockDialog } from "./components/Dialogs/VaultLockDialog";
import { ColorPicker } from "./components/Modules/ColorPicker/ColorPicker";
import { Launcher } from "./components/Modules/Launcher/Launcher";
import { ScreenRuler } from "./components/Modules/ScreenRuler/ScreenRuler";
import { MegaClip } from "./components/Modules/MegaClip/MegaClip";
import { Present } from "./components/Modules/Present/Present";
import { Record } from "./components/Modules/Record/Record";
import { StepsRecorder } from "./components/Modules/StepsRecorder/StepsRecorder";
import { VirtualDesktops } from "./components/Modules/VirtualDesktops/VirtualDesktops";
import { ScreenDimmer } from "./components/Modules/ScreenDimmer/ScreenDimmer";
import { ShellMenuView } from "./components/Modules/ShellMenuView/ShellMenuView";
import { ShellExView } from "./components/Modules/ShellExView/ShellExView";
import { SymlinkCreator } from "./components/Modules/SymlinkCreator/SymlinkCreator";
import { EnvEditor } from "./components/Modules/EnvEditor/EnvEditor";
import { SystemOptimizer } from "./components/Modules/SystemOptimizer/SystemOptimizer";

const SIDEBAR_COLLAPSED_KEY = "ce-desktop-tools.sidebar-collapsed";

function readSidebarCollapsed() {
  try {
    return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "true";
  } catch {
    return false;
  }
}

function keepUnlockedSnippets(current: ExpansionState, next: ExpansionState): ExpansionState {
  if (!next.locked || next.snippets.length > 0) {
    return next;
  }
  const visible = current.snippets.filter((snippet) => !snippet.hidden);
  if (visible.length === 0) {
    return next;
  }
  return { ...next, snippets: visible };
}

function minimizeMainWindow() {
  return getCurrentWindow().minimize();
}

const EMPTY_EXPANSION: ExpansionState = {
  settingsFolder: "",
  snippets: [],
  enabled: true,
  locked: true,
  needsPin: false,
  error: null,
  lockSeconds: null,
};

export function HomePage() {
  const updates = useAppUpdate();
  const [tool, setTool] = useState<ToolId>("home");
  const [expansion, setExpansion] = useState<ExpansionState>(EMPTY_EXPANSION);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [snippetOpen, setSnippetOpen] = useState(false);
  const [labels, setLabels] = useState(readToolbarLabels);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(readSidebarCollapsed);
  const [showHidden, setShowHidden] = useState(false);
  const hidden = new Set(useHiddenModules());
  const hiddenCount = TOOLS.filter(({ id }) => id !== "home" && hidden.has(id)).length;
  const [pinned, setPinned] = useState(false);
  const [focusNonce, setFocusNonce] = useState(0);
  const [maximized, setMaximized] = useState(false);

  const [showVaultLockDialog, setShowVaultLockDialog] = useState(false);

  useEffect(() => {
    if (hiddenCount === 0) setShowHidden(false);
  }, [hiddenCount]);

  function toggleSidebar() {
    const next = !sidebarCollapsed;
    setSidebarCollapsed(next);
    try {
      localStorage.setItem(SIDEBAR_COLLAPSED_KEY, String(next));
    } catch {
      // The collapsed state still applies for this session.
    }
  }

  useEffect(() => {
    document.title = "ce-desktop-tools";
  }, []);

  const applySharedSettings = useCallback((next: AppSettings) => {
    if (!next.shared) {
      return;
    }
    publishAppearance(normalizeTheme(next.theme), normalizeColorMode(next.colorMode));
    publishDensity(next.density);
    publishZoom(next.fontZoom);
    publishFontFamily(next.fontFamily);
    publishSidebarZoom(next.sidebarZoom);
    publishSidebarDensity(next.sidebarDensity);
    publishToolbarLabels(next.toolbarLabels);
    publishHiddenModules(next.hiddenModules);
    setLabels(next.toolbarLabels);
  }, []);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [nextSettings, nextExpansion, css] = await Promise.all([
          appSettings(),
          expansionState(),
          themeCss().catch(() => ""),
        ]);
        if (cancelled) {
          return;
        }
        setExpansion(nextExpansion);
        applySharedSettings(nextSettings);
        applyUserThemeCss(css);
      } catch (caught) {
        if (!cancelled) {
          setError(messageOf(caught));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [applySharedSettings]);

  useEffect(() => {
    const subscriptions = [
      listen<ExpansionState>("expansion-changed", (event) => {
        setExpansion((current) => keepUnlockedSnippets(current, event.payload));
      }),
      listen<boolean>("expansion-enabled", (event) => {
        setExpansion((current) => ({ ...current, enabled: event.payload }));
      }),
      listen<ExpansionHookHealth>("expansion-hook-health", (event) => {
        setExpansion((current) => ({ ...current, hook: event.payload }));
      }),
      listen("expansion-unlock-request", () => {
        setTool("expansion");
        setFocusNonce((value) => value + 1);
      }),
      listen("pantherbar-open", () => {
        setTool("pantherbar");
      }),
      listen<string>("launcher-open-tool", (event) => {
        const id = event.payload === "units" ? "calculator" : event.payload === "cleaner" ? "storage" : event.payload;
        if (isToolId(id)) {
          setTool(id);
        }
      }),
      listen<boolean>("always-on-top", (event) => {
        if (getCurrentWindow().label === "main") {
          setPinned(event.payload);
        }
      }),
    ];
    return () => {
      void Promise.all(subscriptions).then((unlisten) => {
        for (const stop of unlisten) {
          stop();
        }
      });
    };
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void getCurrentWindow()
      .onFocusChanged(({ payload: focused }) => {
        if (!focused) {
          return;
        }
        void expansionState()
          .then((next) => setExpansion((current) => keepUnlockedSnippets(current, next)))
          .catch((caught) => setError(messageOf(caught)));
        void themeCss()
          .then((css) => applyUserThemeCss(css))
          .catch((caught) => setError(messageOf(caught)));
      })
      .then((stop) => {
        unlisten = stop;
      });
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    void alwaysOnTop()
      .then(setPinned)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    const appWindow = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    void appWindow.isMaximized().then(setMaximized).catch(() => undefined);
    void appWindow.onResized(() => {
      void appWindow.isMaximized().then(setMaximized).catch(() => undefined);
    }).then((stop) => {
      unlisten = stop;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const toggleMaximized = useCallback(async () => {
    const appWindow = getCurrentWindow();
    try {
      if (await appWindow.isMaximized()) {
        await appWindow.unmaximize();
      } else {
        await appWindow.maximize();
      }
      setMaximized(await appWindow.isMaximized());
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, []);

  const saveSnippets = useCallback(async (snippets: Snippet[]) => {
    setBusy(true);
    setError(null);
    try {
      setExpansion(await saveExpansions(snippets));
    } catch (caught) {
      setError(messageOf(caught));
      throw caught;
    } finally {
      setBusy(false);
    }
  }, []);

  const lock = useCallback(async () => {
    try {
      const next = await lockVault();
      setExpansion((current) => keepUnlockedSnippets(current, next));
      setFocusNonce((value) => value + 1);
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, []);

  const submitPin = useCallback(async (pin: string, create: boolean) => {
    setBusy(true);
    try {
      setExpansion(create ? await createVaultPin(pin) : await unlockVault(pin));
    } finally {
      setBusy(false);
    }
  }, []);

  const openWindow = useCallback(async () => {
    try {
      await openAppWindow();
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, []);

  const closeWindow = useCallback(() => {
    void getCurrentWindow().close().catch((caught) => setError(messageOf(caught)));
  }, []);

  const togglePinned = useCallback(async () => {
    try {
      setPinned(await setAlwaysOnTop(!pinned));
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, [pinned]);

  const toggleExpansion = useCallback(async () => {
    try {
      const enabled = await setExpansionEnabled(!expansion.enabled);
      setExpansion((current) => ({ ...current, enabled }));
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, [expansion.enabled]);

  useDevFeedback({
    tool,
    settingsFolder: expansion.settingsFolder,
    snippetCount: expansion.snippets.length,
    expansionEnabled: expansion.enabled,
    expansionLocked: expansion.locked,
    needsPin: expansion.needsPin,
    expansionError: expansion.error ?? error,
    expansionHook: expansion.hook ?? null,
    dialogs: {
      settings: settingsOpen,
      snippet: snippetOpen,
      update: updates.open,
    },
  });

  return (
    <div id="home-page" className="flex h-full min-h-0 flex-col bg-zinc-950 text-zinc-100">
      <Toolbar
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={toggleSidebar}
        hiddenCount={hiddenCount}
        showHidden={showHidden}
        onToggleHidden={() => setShowHidden((shown) => !shown)}
        labels={labels}
        enabled={expansion.enabled}
        pinned={pinned}
        canLock={expansion.settingsFolder.length > 0 && !expansion.locked}
        onToggleExpansion={() => void toggleExpansion()}
        onUnlock={() => setShowVaultLockDialog(true)}
        onTogglePin={() => void togglePinned()}
        onNewWindow={() => void openWindow()}
        onClose={closeWindow}
        onLock={() => void lock()}
        onSettings={() => setSettingsOpen(true)}
        onMinimize={() => void minimizeMainWindow()}
        onMaximize={() => void toggleMaximized()}
        maximized={maximized}
        goToHomePage={() => setTool("home")}
      />
      {error ? (
        <p id="home-error" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      <div id="app-body" className="flex min-h-0 flex-1">
        <AppSidebar
          collapsed={sidebarCollapsed}
          hidden={hidden}
          reveal={showHidden && hiddenCount > 0}
          tool={tool}
          locked={expansion.locked}
          lockSeconds={expansion.lockSeconds}
          onSelect={setTool}
        />
        <main id="tool-panel" className="flex min-h-0 min-w-0 flex-1 flex-col">
          {tool === "home" ? (
            <HomeModules
              locked={expansion.locked}
              needsPin={expansion.needsPin}
              busy={busy}
              focusNonce={focusNonce}
              settingsFolder={expansion.settingsFolder}
              lockSeconds={expansion.lockSeconds}
              onSelect={setTool}
              onOpenSettings={() => setSettingsOpen(true)}
              onCreatePin={(pin) => submitPin(pin, true)}
              onUnlock={(pin) => submitPin(pin, false)}
              onLock={lock}
            />
          ) : null}
          {tool === "expansion" ? (
            <TextExpansion
              settingsFolder={expansion.settingsFolder}
              snippets={expansion.snippets}
              enabled={expansion.enabled}
              error={expansion.error}
              busy={busy}
              locked={expansion.locked}
              needsPin={expansion.needsPin}
              focusNonce={focusNonce}
              onOpenSettings={() => setSettingsOpen(true)}
              onSave={saveSnippets}
              onCreatePin={(pin) => submitPin(pin, true)}
              onUnlock={(pin) => submitPin(pin, false)}
              onLock={lock}
              onEditorChange={setSnippetOpen}
            />
          ) : null}
          {tool === "misspell" ? <CommonMisspells onOpenSettings={() => setSettingsOpen(true)} /> : null}
          {tool === "date" ? <DateExpander onOpenSettings={() => setSettingsOpen(true)} /> : null}
          {tool === "ascii" ? <AsciiCodes onOpenSettings={() => setSettingsOpen(true)} /> : null}
          {tool === "calculator" ? <CalculatorUnits /> : null}
          {tool === "clipboard" ? (
            <Clipboard
              settingsFolder={expansion.settingsFolder}
              locked={expansion.locked}
              needsPin={expansion.needsPin}
              busy={busy}
              focusNonce={focusNonce}
              onOpenSettings={() => setSettingsOpen(true)}
              onCreatePin={(pin) => submitPin(pin, true)}
              onUnlock={(pin) => submitPin(pin, false)}
              onLock={lock}
            />
          ) : null}
          {tool === "clip-cleaner" ? <ClipCleaner /> : null}
          {tool === "app-shortcuts" ? <KeyboardShortcuts onOpenSettings={() => setSettingsOpen(true)} /> : null}
          {tool === "rename" ? <BatchRename /> : null}
          {tool === "pantherbar" ? <Pantherbar /> : null}
          {tool === "launcher" ? <Launcher /> : null}
          {tool === "always-on-top" ? <AlwaysOnTop /> : null}
          {tool === "virtual-desktops" ? <VirtualDesktops /> : null}
          {tool === "screen-ruler" ? <ScreenRuler /> : null}
          {tool === "color-picker" ? <ColorPicker /> : null}
          {tool === "record" ? <Record /> : null}
          {tool === "steps-recorder" ? <StepsRecorder /> : null}
          {tool === "present" ? <Present /> : null}
          {tool === "megaclip" ? <MegaClip /> : null}
          {tool === "screen-dimmer" ? <ScreenDimmer /> : null}
          {tool === "shell-menu-view" ? <ShellMenuView /> : null}
          {tool === "shellex-view" ? <ShellExView /> : null}
          {tool === "symlink-creator" ? <SymlinkCreator /> : null}
          {tool === "env-editor" ? <EnvEditor /> : null}
          {tool === "folder-rules" ? <FolderRules onOpenSettings={() => setSettingsOpen(true)} /> : null}
          {tool === "processes" ? <Processes /> : null}
          {tool === "sound-mixer" ? <SoundMixer /> : null}
          {tool === "startup-apps" ? <StartupApps /> : null}
          {tool === "system-optimizer" ? <SystemOptimizer /> : null}
          {tool === "storage" ? <StorageOptimizer /> : null}
          {tool === "bleachbit" ? <BleachBit /> : null}
          {tool === "recycle-bin" ? <RecycleBin /> : null}
          {tool === "network-explorer" ? <NetworkConnections /> : null}
          {tool === "network-firewall" ? <NetworkFirewall /> : null}
          {tool === "network-devices" ? <NetworkDevices /> : null}
          {tool === "permissions" ? <Permissions /> : null}
          {tool === "file-tools" ? <FileTools /> : null}
          <div id="deep-search-panel" className={tool === "deep-search" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
            <DeepSearch />
          </div>
          {tool === "add-to-desktop" ? <AddToDesktop /> : null}
          {tool === "file-associations" ? <FileAssociations onOpenSettings={() => setSettingsOpen(true)} /> : null}
          <div id="terminal-panel" className={tool === "terminal" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
            <TerminalTool active={tool === "terminal"} />
          </div>
        </main>
      </div>
      <StatusBar
        settingsFolder={expansion.settingsFolder}
        updateVersion={updates.availableVersion}
        onUpdate={updates.showPending}
      />
      <SettingsDialog
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        onSaved={(next) => {
          setLabels(next.toolbarLabels);
          void expansionState().then(setExpansion).catch((caught) => setError(messageOf(caught)));
          void themeCss().then(applyUserThemeCss).catch(() => undefined);
        }}
        onCheckForUpdates={() => void updates.checkForUpdate()}
        checkingUpdates={updates.checking}
        updateCheckedAt={updates.checkedAt}
        updateStatus={updates.checkStatus}
        updateDetail={updates.checkDetail}
      />
      <UpdateDialog
        open={updates.open}
        mode={updates.mode}
        version={updates.version}
        notes={updates.notes}
        progress={updates.progress}
        error={updates.error}
        onClose={updates.dismiss}
        onInstall={() => void updates.install()}
      />
      <VaultLockDialog
        open={showVaultLockDialog}
        onClose={() => setShowVaultLockDialog(false)}
        locked={expansion.locked}
        needsPin={expansion.needsPin}
        busy={busy}
        focusNonce={focusNonce}
        onCreatePin={async (pin) => {
          await submitPin(pin, true);
          setShowVaultLockDialog(false);
        }}
        onUnlock={async (pin) => {
          await submitPin(pin, false);
          setShowVaultLockDialog(false);
        }}
        onLock={lock}
      />
      {pinned ? (
        <div id="always-on-top-border" className="pointer-events-none fixed inset-0 z-[70] border-[3px] border-[#a855f7]" />
      ) : null}
    </div>
  );
}
