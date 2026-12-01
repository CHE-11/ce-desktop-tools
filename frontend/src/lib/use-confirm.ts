import { useEffect, useRef, useState } from "react";

const CONFIRM_MS = 3000;

/** Destructive buttons ask once more before they act. The second click has to come within three seconds. */
export function useConfirm() {
  const [armed, setArmed] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  return {
    armed,
    confirm(key: string, action: () => void) {
      if (armed === key) {
        window.clearTimeout(timer.current);
        setArmed(null);
        action();
        return;
      }
      setArmed(key);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setArmed(null), CONFIRM_MS);
    },
  };
}
