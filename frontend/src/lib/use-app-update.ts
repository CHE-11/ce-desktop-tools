import { relaunch } from "@tauri-apps/plugin-process";
import { LazyStore } from "@tauri-apps/plugin-store";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useRef, useState } from "react";
import { appRelease, appVersion } from "./app-client";
import { messageOf } from "./message";

const settingsStore = new LazyStore("settings.json");

export type UpdateDialogMode = "update" | "downloading" | "notes" | "current" | "error";

export type UpdateCheckStatus = "current" | "available" | "error";

type StoredUpdateCheck = {
  checkedAt: string;
  status: UpdateCheckStatus;
  detail: string;
};

function releaseVersion(value: string) {
  return value.trim().replace(/^v/i, "");
}

async function readSeenRelease() {
  const value = await settingsStore.get<string>("seenRelease");
  return typeof value === "string" && value.trim() ? releaseVersion(value) : null;
}

async function writeSeenRelease(version: string) {
  await settingsStore.set("seenRelease", releaseVersion(version));
  await settingsStore.save();
}

function isUpdateCheckStatus(value: unknown): value is UpdateCheckStatus {
  return value === "current" || value === "available" || value === "error";
}

async function readUpdateCheck() {
  const value = await settingsStore.get<StoredUpdateCheck>("updateCheck");
  if (!value || typeof value !== "object") {
    return null;
  }
  if (typeof value.checkedAt !== "string" || !value.checkedAt.trim() || !isUpdateCheckStatus(value.status)) {
    return null;
  }
  return {
    checkedAt: value.checkedAt,
    status: value.status,
    detail: typeof value.detail === "string" ? value.detail : "",
  };
}

async function writeUpdateCheck(check: StoredUpdateCheck) {
  await settingsStore.set("updateCheck", check);
  await settingsStore.save();
}

export function useAppUpdate() {
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState<UpdateDialogMode>("update");
  const [version, setVersion] = useState("");
  const [notes, setNotes] = useState("");
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [checkedAt, setCheckedAt] = useState<string | null>(null);
  const [checkStatus, setCheckStatus] = useState<UpdateCheckStatus | null>(null);
  const [checkDetail, setCheckDetail] = useState("");
  const updateRef = useRef<Update | null>(null);
  const recordedCheckRef = useRef(false);
  const notesVersionRef = useRef<string | null>(null);
  const checkingRef = useRef(false);
  const installingRef = useRef(false);

  const closeUpdate = useCallback(() => {
    const pending = updateRef.current;
    updateRef.current = null;
    if (pending) {
      void pending.close();
    }
  }, []);

  const showRelease = useCallback((next: Update) => {
    closeUpdate();
    updateRef.current = next;
    notesVersionRef.current = null;
    setAvailableVersion(releaseVersion(next.version));
    setVersion(releaseVersion(next.version));
    setNotes(next.body?.trim() ?? "");
    setError(null);
    setProgress(null);
    setMode("update");
    setOpen(true);
  }, [closeUpdate]);

  const showWhatsNew = useCallback(async (current: string) => {
    const seen = await readSeenRelease();
    if (seen === null) {
      await writeSeenRelease(current);
      return;
    }
    if (seen === current) {
      return;
    }
    const release = await appRelease();
    if (releaseVersion(release.version) !== current) {
      return;
    }
    closeUpdate();
    notesVersionRef.current = current;
    setVersion(current);
    setNotes(release.notes.trim());
    setError(null);
    setProgress(null);
    setMode("notes");
    setOpen(true);
  }, [closeUpdate]);

  const recordCheck = useCallback(async (status: UpdateCheckStatus, detail: string) => {
    const nextCheckedAt = new Date().toISOString();
    recordedCheckRef.current = true;
    setCheckedAt(nextCheckedAt);
    setCheckStatus(status);
    setCheckDetail(detail);
    try {
      await writeUpdateCheck({ checkedAt: nextCheckedAt, status, detail });
    } catch {
      // The status still shows for this session when the local store cannot be saved.
    }
  }, []);

  const checkForUpdate = useCallback(async (manual: boolean) => {
    if (import.meta.env.DEV) {
      if (manual) {
        closeUpdate();
        notesVersionRef.current = null;
        const message = "Updates run from an installed build.";
        setError(message);
        setMode("error");
        setOpen(true);
        await recordCheck("error", message);
      }
      return;
    }
    if (checkingRef.current || installingRef.current) {
      return;
    }
    checkingRef.current = true;
    setChecking(true);
    try {
      const next = await check();
      if (next) {
        if ((await readSeenRelease()) === null) {
          await writeSeenRelease(releaseVersion(next.currentVersion));
        }
        await recordCheck("available", releaseVersion(next.version));
        showRelease(next);
        return;
      }
      setAvailableVersion(null);
      const current = releaseVersion(await appVersion());
      await recordCheck("current", current);
      if (manual) {
        closeUpdate();
        notesVersionRef.current = null;
        setVersion(current);
        setError(null);
        setMode("current");
        setOpen(true);
        return;
      }
      await showWhatsNew(current);
    } catch (caught) {
      const message = messageOf(caught);
      await recordCheck("error", message);
      if (manual) {
        closeUpdate();
        notesVersionRef.current = null;
        setError(message);
        setMode("error");
        setOpen(true);
      }
    } finally {
      checkingRef.current = false;
      setChecking(false);
    }
  }, [closeUpdate, recordCheck, showRelease, showWhatsNew]);

  useEffect(() => {
    let cancelled = false;
    void readUpdateCheck()
      .then((stored) => {
        if (cancelled || !stored || recordedCheckRef.current) {
          return;
        }
        setCheckedAt(stored.checkedAt);
        setCheckStatus(stored.status);
        setCheckDetail(stored.detail);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    void checkForUpdate(false);
  }, [checkForUpdate]);

  const install = useCallback(async () => {
    const pending = updateRef.current;
    if (!pending || installingRef.current) {
      return;
    }
    installingRef.current = true;
    setMode("downloading");
    setError(null);
    setProgress(null);
    let downloaded = 0;
    let total = 0;
    try {
      await pending.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          downloaded = 0;
          setProgress(total > 0 ? 0 : null);
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            setProgress(Math.min(100, Math.round((downloaded / total) * 100)));
          }
        }
      }, { restartAfterInstall: true });
      await relaunch();
    } catch (caught) {
      installingRef.current = false;
      setError(messageOf(caught));
      setMode("error");
    }
  }, []);

  const dismiss = useCallback(() => {
    if (installingRef.current) {
      return;
    }
    const seen = notesVersionRef.current;
    if (mode === "notes" && seen) {
      notesVersionRef.current = null;
      void writeSeenRelease(seen);
    }
    setOpen(false);
  }, [mode]);

  const showPending = useCallback(() => {
    if (installingRef.current) {
      setOpen(true);
      return;
    }
    if (availableVersion && updateRef.current) {
      setMode("update");
      setError(null);
      setOpen(true);
    }
  }, [availableVersion]);

  return {
    open,
    mode,
    version,
    notes,
    progress,
    error,
    availableVersion,
    checking,
    checkedAt,
    checkStatus,
    checkDetail,
    installing: mode === "downloading",
    checkForUpdate: () => checkForUpdate(true),
    install,
    dismiss,
    showPending,
  };
}
