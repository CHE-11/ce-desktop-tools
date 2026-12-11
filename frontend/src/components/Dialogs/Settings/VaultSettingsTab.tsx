import { ExternalLink, FolderSearch, Loader2, RefreshCcw, Trash2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import { openUrl } from "../../../lib/app-client";
import { childPath, messageOf } from "../../../lib/message";
import type { UpdateCheckStatus } from "../../../lib/use-app-update";
import { MAX_VAULT_LOCK_MINUTES, MIN_VAULT_LOCK_MINUTES, clampVaultLockMinutes } from "../../../lib/vault-lock";
import { Button } from "../../Button";
import { ChangePin } from "./ChangePin";

const RELEASE_NOTES_URL = "https://github.com/CHE-11/ce-desktop-tools/releases";

type VaultSettingsTabProps = {
  busy: boolean;
  exePath: string;
  version: string;
  folder: string;
  runAtStartup: boolean;
  vaultLockMinutes: number;
  vaultLocked: boolean;
  warning: string | null;
  onFolderChange: (folder: string) => void;
  onFolderCommit: () => void;
  onRunAtStartupChange: (runAtStartup: boolean) => void;
  onVaultLockMinutesChange: (minutes: number) => void;
  onBrowse: () => void;
  onClearFolder: () => void;
  onRevealExe: () => void;
  onCheckForUpdates: () => void;
  checkingUpdates: boolean;
  updateCheckedAt: string | null;
  updateStatus: UpdateCheckStatus | null;
  updateDetail: string;
  onSubmit: () => void;
};

export function VaultSettingsTab({
  busy,
  exePath,
  version,
  folder,
  runAtStartup,
  vaultLockMinutes,
  vaultLocked,
  warning,
  onFolderChange,
  onFolderCommit,
  onRunAtStartupChange,
  onVaultLockMinutesChange,
  onBrowse,
  onClearFolder,
  onRevealExe,
  onCheckForUpdates,
  checkingUpdates,
  updateCheckedAt,
  updateStatus,
  updateDetail,
  onSubmit,
}: VaultSettingsTabProps) {
  const [releaseNotesError, setReleaseNotesError] = useState<string | null>(null);
  const settingsFile = folder.trim() ? childPath(folder.trim(), "ce-desktop-tools.json") : "";
  const versionLabel = version.trim().replace(/^v/i, "");

  const openReleaseNotes = async () => {
    try {
      await openUrl(RELEASE_NOTES_URL);
      setReleaseNotesError(null);
    } catch (caught) {
      setReleaseNotesError(messageOf(caught));
    }
  };

  return (
    <form
      id="settings-panel-vault"
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <p id="vault-settings-intro" className="text-sm leading-5 text-zinc-400">
        The settings folder holds ce-desktop-tools.json and the encrypted expansion vault. Leave it blank to keep appearance on this computer only.
      </p>

      <SettingsSection id="vault-settings-application" title="Application">
        <div id="vault-settings-application-fields" className="mt-3 flex flex-col gap-4">
          <div id="vault-settings-version-block" className="flex items-center justify-between gap-4">
            <div id="vault-settings-version-copy" className="min-w-0 flex-1">
              <p id="vault-settings-version-label" className="text-xs font-medium text-zinc-400">
                App version
              </p>
              <div id="vault-settings-version-row" className="mt-1 flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
                <p id="vault-settings-version" className="font-mono text-sm leading-5 text-zinc-200 tabular-nums">
                  {versionLabel ? `v${versionLabel}` : "Unavailable"}
                </p>
                <Button
                  id="vault-settings-release-notes"
                  type="button"
                  variant="link"
                  size="xs"
                  className="shrink-0"
                  disabled={busy}
                  title="Open release notes on GitHub"
                  onClick={() => void openReleaseNotes()}
                >
                  <span id="vault-settings-release-notes-label">Release notes</span>
                  <ExternalLink id="vault-settings-release-notes-icon" className="size-3" aria-hidden="true" />
                </Button>
              </div>
              {releaseNotesError ? (
                <p id="vault-settings-release-notes-error" className="mt-1 text-xs leading-5 text-amber-300">
                  {releaseNotesError}
                </p>
              ) : null}
              {updateCheckedAt && updateStatus ? (
                <UpdateCheckStatusLine checkedAt={updateCheckedAt} status={updateStatus} detail={updateDetail} />
              ) : null}
            </div>
            <Button
              id="vault-settings-check-updates"
              type="button"
              size="sm"
              variant="outline"
              className={checkingUpdates ? "shrink-0 disabled:opacity-100" : "shrink-0"}
              disabled={busy || checkingUpdates}
              aria-busy={checkingUpdates}
              onClick={onCheckForUpdates}
            >
              {checkingUpdates ? (
                <Loader2 id="vault-settings-check-updates-spinner" className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <RefreshCcw id="vault-settings-check-updates-icon" className="size-3.5" aria-hidden="true" />
              )}
              <span id="vault-settings-check-updates-label">{checkingUpdates ? "Checking…" : "Check for updates"}</span>
            </Button>
          </div>

          <div id="vault-settings-exe-block">
            <p id="vault-settings-exe-label" className="mb-1.5 text-xs font-medium text-zinc-400">
              Install location
            </p>
            <div id="vault-settings-exe-row" className="flex min-w-0 items-center gap-2">
              <p
                id="vault-settings-exe"
                className="min-w-0 flex-1 truncate rounded-md border border-zinc-700 bg-zinc-950 px-3 py-1.5 font-mono text-xs leading-5 text-zinc-200 select-all"
                title={exePath}
              >
                {exePath || "Looking up this application…"}
              </p>
              <Button
                id="vault-settings-exe-reveal"
                type="button"
                size="sm"
                variant="outline"
                className="shrink-0"
                title="Show in File Explorer"
                disabled={busy || exePath.length === 0}
                onClick={onRevealExe}
              >
                <FolderSearch id="vault-settings-exe-reveal-icon" className="size-3.5" aria-hidden="true" />
              </Button>
            </div>
          </div>
        </div>
      </SettingsSection>

      <SettingsSection id="vault-settings-startup" title="Startup">
        <label id="vault-settings-startup-option" className="mt-3 flex items-start gap-2 text-sm text-zinc-200">
          <input
            id="vault-settings-startup-input"
            type="checkbox"
            checked={runAtStartup}
            disabled={busy}
            onChange={(event) => onRunAtStartupChange(event.target.checked)}
            className="mt-0.5 size-4 accent-sky-500 disabled:opacity-50"
          />
          <span id="vault-settings-startup-copy">
            <span id="vault-settings-startup-text" className="block">
              Run when Windows starts
            </span>
            <span id="vault-settings-startup-hint" className="mt-0.5 block text-xs leading-5 text-zinc-500">
              Starts in the tray when you sign in, so text expansion is available without opening the window.
            </span>
          </span>
        </label>
      </SettingsSection>

      <SettingsSection
        id="vault-settings-location"
        title="Settings folder"
        hint="A folder stores ce-desktop-tools.json and expansion.json together. Clear the folder to stop using those files without deleting them."
      >
        <label id="vault-settings-folder-label" htmlFor="vault-settings-folder-input" className="mb-1 block text-xs font-medium text-zinc-400">
          Folder
        </label>
        <div id="vault-settings-folder-row" className="flex items-center gap-2">
          <div id="vault-settings-folder-field" className="relative min-w-0 flex-1">
            <input
              id="vault-settings-folder-input"
              value={folder}
              onChange={(event) => onFolderChange(event.target.value)}
              onBlur={(event) => {
                const next = event.relatedTarget;
                if (next instanceof HTMLElement && (next.id === "vault-settings-browse" || next.id === "vault-settings-clear")) {
                  return;
                }
                onFolderCommit();
              }}
              autoComplete="off"
              spellCheck={false}
              disabled={busy}
              placeholder="\\\\server\\share\\ce-desktop-tools"
              className="h-8 w-full rounded-md border border-zinc-700 bg-zinc-950 pr-20 pl-3 font-mono text-sm text-zinc-100 outline-none focus:border-sky-500 disabled:opacity-50"
            />
            <Button
              id="vault-settings-clear"
              type="button"
              variant="ghost"
              size="xs"
              className="absolute top-1/2 right-1 -translate-y-1/2"
              onClick={onClearFolder}
              disabled={busy || folder.trim().length === 0}
            >
              <Trash2 id="vault-settings-clear-icon" className="size-3.5" aria-hidden="true" />
              <span id="vault-settings-clear-label">Clear</span>
            </Button>
          </div>
          <Button id="vault-settings-browse" type="button" onClick={onBrowse} disabled={busy}>
            <FolderSearch id="vault-settings-browse-icon" className="size-3.5" aria-hidden="true" />
            <span id="vault-settings-browse-label">Browse</span>
          </Button>
        </div>
        <p id="vault-settings-folder-file" className="mt-2 truncate font-mono text-xs text-zinc-500" title={settingsFile || undefined}>
          {settingsFile ? `Settings file: ${settingsFile}` : "Settings file: on this computer"}
        </p>
      </SettingsSection>

      <SettingsSection
        id="vault-settings-lock-time"
        title="Lock time"
        hint={
          vaultLocked
            ? "Unlock the vault to change how long it stays open."
            : "After you unlock, the vault locks itself once this many minutes pass. Closing the window leaves it unlocked."
        }
      >
        <label id="vault-settings-lock-minutes-label" htmlFor="vault-settings-lock-minutes" className="mb-1 block text-xs font-medium text-zinc-400">
          Minutes
        </label>
        <input
          id="vault-settings-lock-minutes"
          type="number"
          inputMode="numeric"
          min={MIN_VAULT_LOCK_MINUTES}
          max={MAX_VAULT_LOCK_MINUTES}
          step={1}
          value={vaultLockMinutes}
          disabled={busy || vaultLocked}
          onChange={(event) => onVaultLockMinutesChange(clampVaultLockMinutes(Number(event.target.value)))}
          className="h-8 w-28 rounded-md border border-zinc-700 bg-zinc-950 px-3 text-sm text-zinc-100 tabular-nums outline-none focus:border-sky-500 disabled:opacity-50"
        />
      </SettingsSection>

      <ChangePin busy={busy} />

      {warning ? (
        <p id="vault-settings-warning" className="text-sm text-amber-300">
          {warning}
        </p>
      ) : null}
    </form>
  );
}

function UpdateCheckStatusLine({ checkedAt, status, detail }: { checkedAt: string; status: UpdateCheckStatus; detail: string }) {
  const when = formatCheckedAt(checkedAt);
  const label = updateStatusLabel(status, detail);

  return (
    <p id="vault-settings-update-status" className="mt-1 flex min-w-0 items-center gap-1.5 text-xs leading-5" title={status === "error" ? detail : undefined}>
      <span id="vault-settings-update-checked" className="shrink-0 text-zinc-500">
        {when ? `Last checked ${when}` : "Last checked"}
      </span>
      <span id="vault-settings-update-status-sep" className="shrink-0 text-zinc-600" aria-hidden="true">
        ·
      </span>
      <span id="vault-settings-update-status-label" className={`min-w-0 truncate ${updateStatusTone(status)}`}>
        {label}
      </span>
    </p>
  );
}

function formatCheckedAt(iso: string) {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return "";
  }
  const now = new Date();
  const sameDay = date.getFullYear() === now.getFullYear() && date.getMonth() === now.getMonth() && date.getDate() === now.getDate();
  const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(date);
  if (sameDay) {
    return time;
  }
  const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }).format(date);
  return `${day}, ${time}`;
}

function updateStatusTone(status: UpdateCheckStatus) {
  if (status === "current") {
    return "text-emerald-400";
  }
  if (status === "available") {
    return "text-sky-300";
  }
  return "text-amber-300";
}

function updateStatusLabel(status: UpdateCheckStatus, detail: string) {
  if (status === "current") {
    return "Up to date";
  }
  if (status === "available") {
    const version = detail.trim().replace(/^v/i, "");
    return version ? `Update available (v${version})` : "Update available";
  }
  return detail.trim() || "Couldn't check";
}

function SettingsSection({ id, title, hint, children }: { id: string; title: string; hint?: string; children: ReactNode }) {
  return (
    <section id={id} className="rounded-lg border border-zinc-800 bg-zinc-950/60 px-3 py-3">
      <h3 id={`${id}-heading`} className="text-[11px] font-semibold tracking-wide text-zinc-400 uppercase">
        {title}
      </h3>
      {hint ? (
        <p id={`${id}-hint`} className="mt-1 mb-3 text-xs leading-5 text-zinc-500">
          {hint}
        </p>
      ) : null}
      {children}
    </section>
  );
}
