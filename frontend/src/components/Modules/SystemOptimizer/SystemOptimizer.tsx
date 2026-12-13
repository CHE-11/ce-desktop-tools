import { Copy, RefreshCw, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { LeakTestStatus, SystemSnapshot } from "../../../../../types/system-optimizer";
import { copyText } from "../../../lib/ascii-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { storageRelaunchAdmin } from "../../../lib/storage-client";
import {
  onSystemOptimizerLeakProgress,
  systemOptimizerLeakTestCancel,
  systemOptimizerLeakTestStart,
  systemOptimizerLeakTestStatus,
  systemOptimizerSnapshot,
} from "../../../lib/system-optimizer-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { AssistantTab } from "./AssistantTab";
import { EventsTab } from "./EventsTab";
import { LeaksTab } from "./LeaksTab";
import { OverviewTab } from "./OverviewTab";
import { SoftwareTab } from "./SoftwareTab";
import { SpeedTab } from "./SpeedTab";
import { reportText } from "./system-optimizer-format";

type Tab = "overview" | "leaks" | "speed" | "software" | "events" | "assistant";

const TABS: { id: Tab; label: string }[] = [
  { id: "overview", label: "Overview" },
  { id: "leaks", label: "Leaks" },
  { id: "speed", label: "Speed" },
  { id: "software", label: "Software" },
  { id: "events", label: "Events" },
  { id: "assistant", label: "Assistant" },
];

export function SystemOptimizer() {
  const [tab, setTab] = useState<Tab>("overview");
  const [snapshot, setSnapshot] = useState<SystemSnapshot | null>(null);
  const [leak, setLeak] = useState<LeakTestStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [count, setCount] = useState(1000);
  const [settleSeconds, setSettleSeconds] = useState(30);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const confirm = useConfirm();

  const report = useCallback((text: string, error = false) => setMessage({ text, error }), []);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      const next = await systemOptimizerSnapshot();
      setSnapshot(next);
      report(`Checked at ${new Date(next.collectedAt * 1000).toLocaleTimeString()}.`);
    } catch (error) {
      report(messageOf(error), true);
    } finally {
      setBusy(false);
    }
  }, [report]);

  useEffect(() => {
    void refresh();
    void systemOptimizerLeakTestStatus()
      .then(setLeak)
      .catch(() => undefined);
    let unlisten: (() => void) | undefined;
    void onSystemOptimizerLeakProgress((status) => setLeak(status)).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, [refresh]);

  const copyReport = async () => {
    if (!snapshot) {
      return;
    }
    try {
      await copyText(reportText(snapshot, leak));
      report("Copied the diagnostic report.");
    } catch (error) {
      report(messageOf(error), true);
    }
  };

  const startLeakTest = () => {
    confirm.confirm("leak-test", () => {
      void systemOptimizerLeakTestStart(count, settleSeconds)
        .then((status) => {
          setLeak(status);
          report(status.message || "Leak test started.");
        })
        .catch((error) => report(messageOf(error), true));
    });
  };

  const elevate = async () => {
    try {
      await storageRelaunchAdmin();
    } catch (error) {
      report(messageOf(error), true);
    }
  };

  return (
    <section id="system-optimizer-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="system-optimizer-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="system-optimizer-heading" className="flex items-start gap-3">
          <div id="system-optimizer-heading-text" className="min-w-0 flex-1">
            <h1 id="system-optimizer-title" className="text-base font-semibold text-zinc-100">
              System Optimizer
            </h1>
            <p id="system-optimizer-summary" className="mt-1 text-sm text-zinc-400">
              Check for leaked process objects, memory pressure, handle bloat, driver errors, and software that slows
              the computer. The leak test starts short-lived cmd.exe processes and asks you to click twice.
            </p>
          </div>
          {snapshot?.isAdmin ? (
            <span
              id="system-optimizer-admin-badge"
              className="flex shrink-0 items-center gap-1 rounded-md bg-emerald-950 px-2 py-1 text-xs text-emerald-300"
            >
              <ShieldCheck id="system-optimizer-admin-badge-icon" className="size-3.5" aria-hidden="true" />
              Administrator
            </span>
          ) : (
            <Button id="system-optimizer-elevate" variant="outline" size="sm" onClick={() => void elevate()}>
              <ShieldCheck id="system-optimizer-elevate-icon" className="size-3.5" aria-hidden="true" />
              Restart as administrator
            </Button>
          )}
        </div>
        <div id="system-optimizer-toolbar" className="flex flex-wrap items-center gap-2">
          <nav id="system-optimizer-tabs" role="tablist" aria-label="System Optimizer views" className="flex gap-1">
            {TABS.map((entry) => (
              <button
                id={`system-optimizer-tab-${entry.id}`}
                key={entry.id}
                type="button"
                role="tab"
                aria-selected={tab === entry.id}
                onClick={() => setTab(entry.id)}
                className={cn(
                  "rounded-md px-3 py-1.5 text-sm",
                  tab === entry.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:bg-zinc-800",
                )}
              >
                {entry.label}
              </button>
            ))}
          </nav>
          <div id="system-optimizer-actions" className="ml-auto flex items-center gap-2">
            <Button id="system-optimizer-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void refresh()}>
              <RefreshCw id="system-optimizer-refresh-icon" className={cn("size-3.5", busy && "animate-spin")} aria-hidden="true" />
              {busy ? "Checking..." : "Refresh"}
            </Button>
            <Button id="system-optimizer-copy" variant="outline" size="sm" disabled={!snapshot} onClick={() => void copyReport()}>
              <Copy id="system-optimizer-copy-icon" className="size-3.5" aria-hidden="true" />
              Copy report
            </Button>
          </div>
        </div>
      </header>
      {message ? (
        <p
          id="system-optimizer-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}
      <div id="system-optimizer-body" className="flex min-h-0 flex-1 flex-col overflow-hidden px-4 py-3">
        {!snapshot && busy ? (
          <p id="system-optimizer-loading" className="text-sm text-zinc-400">
            Collecting diagnostics...
          </p>
        ) : null}
        {snapshot && tab === "overview" ? <OverviewTab snapshot={snapshot} /> : null}
        {snapshot && tab === "leaks" ? (
          <LeaksTab
            snapshot={snapshot}
            leak={leak}
            count={count}
            settleSeconds={settleSeconds}
            armed={confirm.armed === "leak-test"}
            onCountChange={setCount}
            onSettleChange={setSettleSeconds}
            onStart={startLeakTest}
            onCancel={() => {
              void systemOptimizerLeakTestCancel()
                .then(setLeak)
                .catch((error) => report(messageOf(error), true));
            }}
          />
        ) : null}
        {snapshot && tab === "speed" ? <SpeedTab snapshot={snapshot} /> : null}
        {snapshot && tab === "software" ? <SoftwareTab snapshot={snapshot} /> : null}
        {snapshot && tab === "events" ? <EventsTab snapshot={snapshot} /> : null}
        <div
          id="system-optimizer-assistant-host"
          className={cn("min-h-0 flex-1 flex-col", tab === "assistant" ? "flex" : "hidden")}
        >
          <AssistantTab snapshot={snapshot} />
        </div>
      </div>
    </section>
  );
}
