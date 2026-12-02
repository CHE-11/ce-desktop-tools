import { Lock } from "lucide-react";
import { useEffect, useState, type KeyboardEvent, type RefObject } from "react";
import { unlockVaultAndSend } from "../../../lib/expansion-client";
import { messageOf } from "../../../lib/message";

type LauncherUnlockProps = {
  trigger: string;
  inputRef: RefObject<HTMLInputElement | null>;
  onDone: () => void;
  onCancel: () => void;
};

export function LauncherUnlock({ trigger, inputRef, onDone, onCancel }: LauncherUnlockProps) {
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    requestAnimationFrame(() => inputRef.current?.focus());
  }, [inputRef]);

  async function submit() {
    if (busy) {
      return;
    }
    if (pin.length < 4 || pin.length > 64 || /[\u0000-\u001f]/.test(pin)) {
      setError("Use a PIN of 4 to 64 characters.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await unlockVaultAndSend(pin);
      setPin("");
      onDone();
    } catch (caught) {
      setPin("");
      setError(messageOf(caught));
      requestAnimationFrame(() => inputRef.current?.focus());
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      setPin("");
      onCancel();
    }
  }

  return (
    <form
      id="launcher-unlock"
      className="flex min-h-0 flex-1 flex-col"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <div id="launcher-unlock-field" className="flex items-center gap-3 border-b border-zinc-800 px-4 py-3">
        <Lock id="launcher-unlock-icon" className="size-5 shrink-0 text-amber-300" aria-hidden="true" />
        <label id="launcher-pin-label" htmlFor="launcher-pin" className="sr-only">
          Vault PIN
        </label>
        <input
          id="launcher-pin"
          ref={inputRef}
          autoFocus
          type="password"
          value={pin}
          autoComplete="off"
          spellCheck={false}
          readOnly={busy}
          onChange={(event) => {
            setPin(event.target.value.slice(0, 64));
            setError(null);
          }}
          onKeyDown={onKeyDown}
          placeholder="Enter your PIN to unlock the vault"
          className="h-9 min-w-0 flex-1 bg-transparent text-lg tracking-widest text-zinc-100 outline-none placeholder:tracking-normal placeholder:text-zinc-500"
        />
      </div>
      {error ? (
        <p id="launcher-unlock-error" className="border-b border-zinc-800 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      <div id="launcher-unlock-body" className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
        <p id="launcher-unlock-title" className="text-sm text-zinc-200">
          <span id="launcher-unlock-trigger" className="font-mono text-sky-300">
            {trigger}
          </span>{" "}
          <span id="launcher-unlock-title-copy">is a hidden snippet.</span>
        </p>
        <p id="launcher-unlock-copy" className="max-w-sm text-xs leading-5 text-zinc-500">
          Unlock the vault and the replacement is typed where you left off.
        </p>
      </div>
      <footer id="launcher-unlock-footer" className="flex items-center gap-4 border-t border-zinc-800 px-4 py-2 text-xs text-zinc-500">
        <span id="launcher-unlock-footer-enter">{busy ? "Checking…" : "Enter unlocks and sends"}</span>
        <span id="launcher-unlock-footer-escape">Esc cancels</span>
      </footer>
    </form>
  );
}
