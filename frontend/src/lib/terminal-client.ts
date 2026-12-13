import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { TerminalSettings } from "../../../types/app";
import type {
  ShellInfo,
  ShellKind,
  TerminalExitEvent,
  TerminalOutputEvent,
  TerminalSession,
  TerminalSpawnResult,
} from "../../../types/terminal";

export function terminalShells() {
  return invoke<ShellInfo[]>("terminal_shells");
}

export function terminalSpawn(
  shell: ShellKind,
  cwd: string | null,
  cols: number,
  rows: number,
  admin = false,
) {
  return invoke<TerminalSpawnResult>("terminal_spawn", { shell, cwd, cols, rows, admin });
}

export function terminalOpenWindowsTerminalAdmin(cwd: string | null) {
  return invoke<void>("terminal_open_windows_terminal_admin", { cwd });
}

export function terminalOpenPowerShellAdmin(cwd: string | null) {
  return invoke<void>("terminal_open_powershell_admin", { cwd });
}

export function terminalWrite(id: string, data: string) {
  return invoke<void>("terminal_write", { id, data });
}

export function terminalPrepareScript(body: string, extension: string) {
  return invoke<string>("terminal_prepare_script", { body, extension });
}

export function terminalResize(id: string, cols: number, rows: number) {
  return invoke<void>("terminal_resize", { id, cols, rows });
}

export function terminalKill(id: string) {
  return invoke<void>("terminal_kill", { id });
}

export function terminalList() {
  return invoke<TerminalSession[]>("terminal_list");
}

export function terminalClipboardText() {
  return invoke<string>("terminal_clipboard_text");
}

export function terminalIsFolder(path: string) {
  return invoke<boolean>("terminal_is_folder", { path });
}

export function terminalSettings() {
  return invoke<TerminalSettings>("terminal_settings");
}

export function terminalSettingsSave(settings: TerminalSettings) {
  return invoke<TerminalSettings>("terminal_settings_save", { settings });
}

type OutputSink = (data: string) => void;
type ExitSink = (code: number | null) => void;

const outputSinks = new Map<string, OutputSink>();
const exitSinks = new Map<string, ExitSink>();
const pendingOutput = new Map<string, string[]>();
const readyWaiters = new Map<string, Array<() => void>>();
let started = false;

function wakeReady(id: string) {
  const waiters = readyWaiters.get(id);
  if (!waiters || waiters.length === 0) {
    return;
  }
  readyWaiters.delete(id);
  for (const wake of waiters) {
    wake();
  }
}

function ensureListening() {
  if (started) {
    return;
  }
  started = true;
  void listen<TerminalOutputEvent>("terminal-output", ({ payload }) => {
    const sink = outputSinks.get(payload.id);
    if (sink) {
      sink(payload.data);
    } else {
      const queued = pendingOutput.get(payload.id) ?? [];
      queued.push(payload.data);
      pendingOutput.set(payload.id, queued);
    }
    if (payload.data.length > 0) {
      wakeReady(payload.id);
    }
  });
  void listen<TerminalExitEvent>("terminal-exit", ({ payload }) => {
    exitSinks.get(payload.id)?.(payload.code);
  });
}

ensureListening();

/** Resolves once the session has printed something (prompt), or after `timeoutMs`. */
export function waitForTerminalOutput(id: string, timeoutMs = 3000) {
  ensureListening();
  if ((pendingOutput.get(id) ?? []).some((chunk) => chunk.length > 0)) {
    return Promise.resolve();
  }
  return new Promise<void>((resolve) => {
    const timer = window.setTimeout(() => {
      const list = readyWaiters.get(id);
      if (list) {
        const next = list.filter((wake) => wake !== finish);
        if (next.length > 0) {
          readyWaiters.set(id, next);
        } else {
          readyWaiters.delete(id);
        }
      }
      resolve();
    }, timeoutMs);
    function finish() {
      window.clearTimeout(timer);
      resolve();
    }
    const list = readyWaiters.get(id) ?? [];
    list.push(finish);
    readyWaiters.set(id, list);
  });
}

/** Routes a session's output to `onOutput`, including output that arrived before it attached. */
export function attachTerminal(id: string, onOutput: OutputSink, onExit: ExitSink) {
  outputSinks.set(id, onOutput);
  exitSinks.set(id, onExit);
  for (const data of pendingOutput.get(id) ?? []) {
    onOutput(data);
  }
  pendingOutput.delete(id);
  return () => {
    outputSinks.delete(id);
    exitSinks.delete(id);
  };
}
