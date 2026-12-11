import { listen } from "@tauri-apps/api/event";
import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { AppSettings } from "../../../../../types/app";
import type { ExpansionState } from "../../../../../types/expansion";
import {
  applyAppearance,
  normalizeColorMode,
  normalizeTheme,
  publishAppearance,
  readAppearance,
  type ColorMode,
  type ThemeId,
} from "../../../lib/appearance";
import { appExecutable, appSettings, appVersion, previewAppSettings, revealPath, saveAppSettings } from "../../../lib/app-client";
import { expansionState } from "../../../lib/expansion-client";
import { cn } from "../../../lib/cn";
import { messageOf, pickedFolderPath } from "../../../lib/message";
import { normalizeDensity, publishDensity, publishSidebarDensity, readDensity, readSidebarDensity } from "../../../lib/density";
import { normalizeFontFamily, publishFontFamily, readFontFamily, type FontFamilyId } from "../../../lib/font-family";
import { normalizeHiddenModules, publishHiddenModules, readHiddenModules, sameHiddenModules } from "../../../lib/hidden-modules";
import { publishToolbarLabels, readToolbarLabels } from "../../../lib/toolbar-labels";
import { clampZoom, publishSidebarZoom, publishZoom, readSidebarZoom, readZoom } from "../../../lib/zoom";
import { Button } from "../../Button";
import { Dialog } from "../Dialog";
import { AppearanceSettingsTab } from "./AppearanceSettingsTab";
import { clampVaultLockMinutes } from "../../../lib/vault-lock";
import { ModulesSettingsTab } from "./ModulesSettingsTab";
import type { UpdateCheckStatus } from "../../../lib/use-app-update";
import { VaultSettingsTab } from "./VaultSettingsTab";

type SettingsDialogProps = {
  open: boolean;
  onClose: () => void;
  onSaved: (settings: AppSettings) => void;
  onCheckForUpdates: () => void;
  checkingUpdates: boolean;
  updateCheckedAt: string | null;
  updateStatus: UpdateCheckStatus | null;
  updateDetail: string;
};

type SettingsTab = "vault" | "appearance" | "modules";

type SettingsSnapshot = {
  folder: string;
  zoom: number;
  density: number;
  fontFamily: FontFamilyId;
  sidebarZoom: number;
  sidebarDensity: number;
  theme: ThemeId;
  colorMode: ColorMode;
  toolbarLabels: boolean;
  runAtStartup: boolean;
  vaultLockMinutes: number;
  hiddenModules: string[];
};

const TABS: { id: SettingsTab; label: string }[] = [
  { id: "vault", label: "Vault Settings" },
  { id: "appearance", label: "Appearance" },
  { id: "modules", label: "Modules" },
];

function sameSettings(left: SettingsSnapshot, right: SettingsSnapshot) {
  return (
    left.folder === right.folder &&
    left.zoom === right.zoom &&
    left.density === right.density &&
    left.fontFamily === right.fontFamily &&
    left.sidebarZoom === right.sidebarZoom &&
    left.sidebarDensity === right.sidebarDensity &&
    left.theme === right.theme &&
    left.colorMode === right.colorMode &&
    left.toolbarLabels === right.toolbarLabels &&
    left.runAtStartup === right.runAtStartup &&
    left.vaultLockMinutes === right.vaultLockMinutes &&
    sameHiddenModules(left.hiddenModules, right.hiddenModules)
  );
}

export function SettingsDialog({
  open,
  onClose,
  onSaved,
  onCheckForUpdates,
  checkingUpdates,
  updateCheckedAt,
  updateStatus,
  updateDetail,
}: SettingsDialogProps) {
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [tab, setTab] = useState<SettingsTab>("vault");
  const [exePath, setExePath] = useState("");
  const [version, setVersion] = useState("");
  const [folder, setFolder] = useState("");
  const [zoom, setZoom] = useState(readZoom);
  const [density, setDensity] = useState(readDensity);
  const [fontFamily, setFontFamily] = useState<FontFamilyId>(readFontFamily);
  const [sidebarZoom, setSidebarZoom] = useState(readSidebarZoom);
  const [sidebarDensity, setSidebarDensity] = useState(readSidebarDensity);
  const [theme, setTheme] = useState<ThemeId>(readAppearance().theme);
  const [colorMode, setColorMode] = useState<ColorMode>(readAppearance().colorMode);
  const [toolbarLabels, setToolbarLabels] = useState(readToolbarLabels);
  const [runAtStartup, setRunAtStartup] = useState(false);
  const [vaultLockMinutes, setVaultLockMinutes] = useState(clampVaultLockMinutes(12 * 60));
  const [hiddenModules, setHiddenModules] = useState(readHiddenModules);
  const [vaultLocked, setVaultLocked] = useState(true);
  const [warning, setWarning] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<SettingsSnapshot | null>(null);
  const opened = useRef({
    theme: readAppearance().theme,
    colorMode: readAppearance().colorMode,
    zoom: readZoom(),
    density: readDensity(),
    fontFamily: readFontFamily(),
    sidebarZoom: readSidebarZoom(),
    sidebarDensity: readSidebarDensity(),
    toolbarLabels: readToolbarLabels(),
    hiddenModules: readHiddenModules(),
  });

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    setLoaded(null);
    setError(null);
    setTab("vault");
    const appearance = readAppearance();
    opened.current = {
      theme: appearance.theme,
      colorMode: appearance.colorMode,
      zoom: readZoom(),
      density: readDensity(),
      fontFamily: readFontFamily(),
      sidebarZoom: readSidebarZoom(),
      sidebarDensity: readSidebarDensity(),
      toolbarLabels: readToolbarLabels(),
      hiddenModules: readHiddenModules(),
    };
    void (async () => {
      try {
        const [settings, executable, currentVersion] = await Promise.all([
          appSettings(),
          appExecutable().catch(() => ""),
          appVersion().catch(() => ""),
        ]);
        if (cancelled) {
          return;
        }
        const snapshot: SettingsSnapshot = settings.shared
          ? {
              folder: settings.settingsFolder,
              zoom: settings.fontZoom,
              density: normalizeDensity(settings.density),
              fontFamily: normalizeFontFamily(settings.fontFamily),
              sidebarZoom: clampZoom(settings.sidebarZoom),
              sidebarDensity: normalizeDensity(settings.sidebarDensity),
              theme: normalizeTheme(settings.theme),
              colorMode: normalizeColorMode(settings.colorMode),
              toolbarLabels: settings.toolbarLabels,
              runAtStartup: settings.runAtStartup,
              vaultLockMinutes: clampVaultLockMinutes(settings.vaultLockMinutes),
              hiddenModules: normalizeHiddenModules(settings.hiddenModules),
            }
          : {
              folder: settings.settingsFolder,
              zoom: readZoom(),
              density: readDensity(),
              fontFamily: readFontFamily(),
              sidebarZoom: readSidebarZoom(),
              sidebarDensity: readSidebarDensity(),
              theme: appearance.theme,
              colorMode: appearance.colorMode,
              toolbarLabels: readToolbarLabels(),
              runAtStartup: settings.runAtStartup,
              vaultLockMinutes: clampVaultLockMinutes(settings.vaultLockMinutes),
              hiddenModules: readHiddenModules(),
            };
        setFolder(snapshot.folder);
        setWarning(settings.warning);
        setExePath(executable);
        setVersion(currentVersion);
        setRunAtStartup(snapshot.runAtStartup);
        setTheme(snapshot.theme);
        setColorMode(snapshot.colorMode);
        setZoom(snapshot.zoom);
        setDensity(snapshot.density);
        setFontFamily(snapshot.fontFamily);
        setSidebarZoom(snapshot.sidebarZoom);
        setSidebarDensity(snapshot.sidebarDensity);
        setToolbarLabels(snapshot.toolbarLabels);
        setVaultLockMinutes(snapshot.vaultLockMinutes);
        setHiddenModules(snapshot.hiddenModules);
        setLoaded(snapshot);
        if (settings.shared) {
          publishAppearance(snapshot.theme, snapshot.colorMode);
          publishZoom(snapshot.zoom);
          publishDensity(snapshot.density);
          publishFontFamily(snapshot.fontFamily);
          publishSidebarZoom(snapshot.sidebarZoom);
          publishSidebarDensity(snapshot.sidebarDensity);
          publishToolbarLabels(snapshot.toolbarLabels);
          publishHiddenModules(snapshot.hiddenModules);
        }
      } catch (caught) {
        if (!cancelled) {
          setError(messageOf(caught));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open]);

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    setVaultLocked(true);
    void expansionState()
      .then((state) => {
        if (!cancelled) {
          setVaultLocked(state.locked);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setVaultLocked(true);
        }
      });
    void listen<ExpansionState>("expansion-changed", (event) => {
      setVaultLocked(event.payload.locked);
    }).then((stop) => {
      if (cancelled) {
        stop();
        return;
      }
      unlisten = stop;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [open]);

  useEffect(() => {
    if (vaultLocked && loaded) {
      setVaultLockMinutes(loaded.vaultLockMinutes);
    }
  }, [vaultLocked, loaded]);

  const restore = () => {
    publishAppearance(opened.current.theme, opened.current.colorMode);
    publishZoom(opened.current.zoom);
    publishDensity(opened.current.density);
    publishFontFamily(opened.current.fontFamily);
    publishSidebarZoom(opened.current.sidebarZoom);
    publishSidebarDensity(opened.current.sidebarDensity);
    publishToolbarLabels(opened.current.toolbarLabels);
    publishHiddenModules(opened.current.hiddenModules);
    applyAppearance(opened.current.theme, opened.current.colorMode);
  };

  const requestClose = () => {
    if (saving) {
      return;
    }
    restore();
    onClose();
  };

  const commitFolder = async (nextFolder: string) => {
    const trimmed = nextFolder.trim();
    if (!trimmed) {
      setWarning(null);
      return;
    }
    try {
      const preview = await previewAppSettings(trimmed);
      setWarning(preview.warning);
      setError(null);
    } catch (caught) {
      setError(messageOf(caught));
    }
  };

  const browse = async () => {
    const picked = await openFolder({ directory: true, multiple: false, title: "Choose the settings folder" });
    const next = pickedFolderPath(picked);
    if (!next) {
      return;
    }
    setFolder(next);
    await commitFolder(next);
  };

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const saved = await saveAppSettings({
        settingsFolder: folder.trim(),
        fontZoom: zoom,
        density: String(density),
        fontFamily,
        sidebarZoom,
        sidebarDensity: String(sidebarDensity),
        theme,
        colorMode,
        toolbarLabels,
        runAtStartup,
        vaultLockMinutes,
        hiddenModules,
      });
      publishAppearance(saved.theme, saved.colorMode);
      publishZoom(saved.fontZoom);
      publishDensity(saved.density);
      publishFontFamily(saved.fontFamily);
      publishSidebarZoom(saved.sidebarZoom);
      publishSidebarDensity(saved.sidebarDensity);
      publishToolbarLabels(saved.toolbarLabels);
      publishHiddenModules(saved.hiddenModules);
      onSaved(saved);
      onClose();
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setSaving(false);
    }
  };

  const busy = loading || saving;
  const dirty =
    loaded !== null &&
    !sameSettings(loaded, {
      folder,
      zoom,
      density,
      fontFamily,
      sidebarZoom,
      sidebarDensity,
      theme,
      colorMode,
      toolbarLabels,
      runAtStartup,
      vaultLockMinutes,
      hiddenModules,
    });

  const tabs = (
    <div id="settings-tabs" role="tablist" aria-label="Settings sections" className="flex gap-1">
      {TABS.map((entry) => {
        const selected = tab === entry.id;
        return (
          <button
            id={`settings-tab-${entry.id}`}
            key={entry.id}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={`settings-panel-${entry.id}`}
            disabled={busy}
            onClick={() => setTab(entry.id)}
            className={cn(
              "-mb-px border-b-2 px-3 py-3 text-sm disabled:opacity-50",
              selected
                ? "border-sky-500 text-zinc-100"
                : "border-transparent text-zinc-400 hover:text-zinc-200",
            )}
          >
            <span id={`settings-tab-${entry.id}-label`}>{entry.label}</span>
          </button>
        );
      })}
    </div>
  );

  return (
    <Dialog
      id="settings-dialog"
      ariaLabel="Settings"
      open={open}
      onClose={requestClose}
      panelClassName="max-w-3xl"
      header={tabs}
      headerActions={
        <>
          {dirty ? (
            <>
              <Button id="app-settings-cancel" variant="ghost" onClick={requestClose} disabled={saving}>
                <span id="app-settings-cancel-label">Cancel</span>
              </Button>
              <Button id="app-settings-save" variant="primary" onClick={() => void save()} disabled={busy}>
                <span id="app-settings-save-label">{saving ? "Saving…" : "Save"}</span>
              </Button>
            </>
          ) : null}
          <Button id="app-settings-close" variant="ghost" size="sm" aria-label="Close settings" title="Close" onClick={requestClose} disabled={saving}>
            <X id="app-settings-close-icon" className="size-4" aria-hidden="true" />
          </Button>
        </>
      }
    >
      {loading ? (
        <p id="settings-loading" className="text-sm text-zinc-400">
          Loading settings…
        </p>
      ) : (
        <>
          {tab === "vault" ? (
            <VaultSettingsTab
              busy={busy}
              exePath={exePath}
              version={version}
              folder={folder}
              runAtStartup={runAtStartup}
              vaultLockMinutes={vaultLockMinutes}
              vaultLocked={vaultLocked}
              warning={warning}
              onFolderChange={setFolder}
              onFolderCommit={() => void commitFolder(folder)}
              onRunAtStartupChange={setRunAtStartup}
              onVaultLockMinutesChange={setVaultLockMinutes}
              onBrowse={() => void browse()}
              onClearFolder={() => {
                setFolder("");
                setWarning(null);
              }}
              onRevealExe={() => void revealPath(exePath).catch((caught) => setError(messageOf(caught)))}
              onCheckForUpdates={onCheckForUpdates}
              checkingUpdates={checkingUpdates}
              updateCheckedAt={updateCheckedAt}
              updateStatus={updateStatus}
              updateDetail={updateDetail}
              onSubmit={() => void save()}
            />
          ) : null}
          {tab === "appearance" ? (
            <AppearanceSettingsTab
              busy={busy}
              folder={folder}
              zoom={zoom}
              density={density}
              fontFamily={fontFamily}
              sidebarZoom={sidebarZoom}
              sidebarDensity={sidebarDensity}
              theme={theme}
              colorMode={colorMode}
              toolbarLabels={toolbarLabels}
              onZoomChange={(next) => setZoom(publishZoom(next))}
              onDensityChange={(next) => setDensity(publishDensity(next))}
              onFontFamilyChange={(next) => setFontFamily(publishFontFamily(next))}
              onSidebarZoomChange={(next) => setSidebarZoom(publishSidebarZoom(next))}
              onSidebarDensityChange={(next) => setSidebarDensity(publishSidebarDensity(next))}
              onThemeChange={(next) => {
                setTheme(next);
                publishAppearance(next, colorMode);
              }}
              onColorModeChange={(next) => {
                setColorMode(next);
                publishAppearance(theme, next);
              }}
              onToolbarLabelsChange={(next) => setToolbarLabels(publishToolbarLabels(next))}
              onSubmit={() => void save()}
            />
          ) : null}
          {tab === "modules" ? (
            <ModulesSettingsTab
              busy={busy}
              hiddenModules={hiddenModules}
              onHiddenModulesChange={(next) => setHiddenModules(publishHiddenModules(next))}
              onSubmit={() => void save()}
            />
          ) : null}

          {error ? (
            <p id="settings-error" className="mt-3 text-sm text-red-400">
              {error}
            </p>
          ) : null}
        </>
      )}
    </Dialog>
  );
}
