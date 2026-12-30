import { listen } from "@tauri-apps/api/event";
import { Cloud, CloudOff } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { messageOf } from "../../lib/message";
import { megaSyncRunning, megaSyncWatch, setMegaSyncWatch } from "../../lib/mega-sync-client";
import { Button } from "../Button";

export function CheckMegaRunning() {
  const [on, setOn] = useState(true);
  const [running, setRunning] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onRef = useRef(true);

  useEffect(() => {
    let current = true;
    const status = listen<boolean>("mega-sync", (event) => {
      if (onRef.current) {
        setRunning(event.payload);
      }
    });
    const failures = listen<string>("mega-sync-error", (event) => {
      setError(event.payload);
    });
    // The watch turns itself off when MEGA Sync is not installed.
    const watch = listen<boolean>("mega-sync-watch", (event) => {
      onRef.current = event.payload;
      setOn(event.payload);
      if (!event.payload) {
        setRunning(null);
      }
    });
    void megaSyncWatch()
      .then(async (enabled) => {
        if (!current) {
          return;
        }
        onRef.current = enabled;
        setOn(enabled);
        if (enabled) {
          setRunning(await megaSyncRunning());
        }
      })
      .catch((caught) => {
        if (current) {
          setError(messageOf(caught));
        }
      });
    return () => {
      current = false;
      void status.then((stop) => stop());
      void failures.then((stop) => stop());
      void watch.then((stop) => stop());
    };
  }, []);

  const toggle = useCallback(async () => {
    const next = !onRef.current;
    setBusy(true);
    setError(null);
    try {
      const enabled = await setMegaSyncWatch(next);
      onRef.current = enabled;
      setOn(enabled);
      if (!enabled) {
        setRunning(null);
      }
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(false);
    }
  }, []);

  const label = !on ? "Watch MEGA" : running ? "MEGA is running" : running === false ? "MEGA is stopped" : "Checking MEGA";

  return (
    <>
      {error ? (
        <p id="app-action-mega-sync-error" className="text-xs leading-4 text-red-300">
          {error}
        </p>
      ) : null}
      <Button
        id="app-action-mega-sync"
        variant={on && running === false ? "destructive" : on ? "primary" : "outline"}
        className="w-full"
        aria-pressed={on}
        disabled={busy}
        title="Every 5 minutes, check that MEGA Sync is running. If it is stopped, a desktop warning asks you to start it. If it is not installed, the check turns off on this computer until you press this button again."
        onClick={() => void toggle()}
      >
        {on && running === false ? (
          <CloudOff id="app-action-mega-sync-icon" className="size-4 shrink-0" aria-hidden="true" />
        ) : (
          <Cloud id="app-action-mega-sync-icon" className="size-4 shrink-0" aria-hidden="true" />
        )}
        <span id="app-action-mega-sync-label">{label}</span>
      </Button>
    </>
  );
}
