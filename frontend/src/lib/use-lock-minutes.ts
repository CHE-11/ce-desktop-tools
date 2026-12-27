import { useEffect, useState } from "react";

const MINUTE_MS = 60_000;

/**
 * Whole minutes until the vault locks, or null while it is locked or has no lock time.
 * It wakes only when the number changes, because the vault can stay unlocked all day.
 */
export function useLockMinutes(locked: boolean, lockSeconds: number | null) {
  const [minutes, setMinutes] = useState<number | null>(null);

  useEffect(() => {
    if (locked || lockSeconds == null) {
      setMinutes(null);
      return;
    }
    const endsAt = Date.now() + lockSeconds * 1000;
    let timer: number | undefined;
    const tick = () => {
      const left = endsAt - Date.now();
      setMinutes(left <= 0 ? 1 : Math.ceil(left / MINUTE_MS));
      // The last minute reads 1 until the vault reports that it locked.
      if (left > MINUTE_MS) {
        timer = window.setTimeout(tick, left % MINUTE_MS || MINUTE_MS);
      }
    };
    tick();
    return () => window.clearTimeout(timer);
  }, [locked, lockSeconds]);

  return minutes;
}
