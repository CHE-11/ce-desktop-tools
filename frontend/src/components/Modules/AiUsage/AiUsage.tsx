import { Gauge, RefreshCw, Settings2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { AiToolId, AiUsageRange, AiUsageSettings as Settings, AiUsageSnapshot } from "../../../../../types/ai-usage";
import {
  aiUsageOpenFolder,
  aiUsageRefreshLimits,
  aiUsageSettings,
  aiUsageSettingsSave,
  aiUsageSnapshot,
  onAiUsageLimits,
} from "../../../lib/ai-usage-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { Button } from "../../Button";
import { AiUsageSettings } from "./AiUsageSettings";
import { RANGES, formatAgo } from "./ai-usage-format";
import { LimitsPanel } from "./LimitsPanel";
import { UsageBreakdown } from "./UsageBreakdown";
import { Toggle, UsageChart, type ChartGroup, type ChartMetric } from "./UsageChart";
import { UsageTotals } from "./UsageTotals";

const REFRESH_MS = 30_000;

export function AiUsage() {
  const [range, setRange] = useState<AiUsageRange>("7d");
  const [snapshot, setSnapshot] = useState<AiUsageSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [live, setLive] = useState(true);
  const [now, setNow] = useState(() => Date.now());
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [metric, setMetric] = useState<ChartMetric>("tokens");
  const [group, setGroup] = useState<ChartGroup>("tool");
  const request = useRef(0);

  const refresh = useCallback(async () => {
    const ticket = ++request.current;
    setLoading(true);
    try {
      const next = await aiUsageSnapshot(range);
      if (ticket === request.current) {
        setSnapshot(next);
        setNow(Date.now());
        setError(null);
      }
    } catch (caught) {
      if (ticket === request.current) {
        setError(messageOf(caught));
      }
    } finally {
      if (ticket === request.current) {
        setLoading(false);
      }
    }
  }, [range]);

  useEffect(() => {
    void refresh();
    if (!live) {
      return;
    }
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void refresh();
      }
    }, REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [live, refresh]);

  useEffect(() => {
    const stop = onAiUsageLimits(() => void refresh());
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [refresh]);

  useEffect(() => {
    aiUsageSettings()
      .then(setSettings)
      .catch((caught) => setError(messageOf(caught)));
  }, []);

  const changeSettings = useCallback(
    async (next: Settings) => {
      setSettings(next);
      setSaving(true);
      try {
        setSettings(await aiUsageSettingsSave(next));
        setError(null);
        await refresh();
      } catch (caught) {
        setError(messageOf(caught));
      } finally {
        setSaving(false);
      }
    },
    [refresh],
  );

  const checkLimits = useCallback(async () => {
    try {
      await aiUsageRefreshLimits();
      await refresh();
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, [refresh]);

  const openFolder = useCallback(async (tool: AiToolId) => {
    try {
      await aiUsageOpenFolder(tool);
    } catch (caught) {
      setError(messageOf(caught));
    }
  }, []);

  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  const rangeLabel = RANGES.find((entry) => entry.id === range)?.label ?? range;

  return (
    <section id="ai-usage-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="ai-usage-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="ai-usage-heading" className="flex items-center gap-2">
          <Gauge id="ai-usage-title-icon" className="size-4 text-zinc-400" aria-hidden="true" />
          <h1 id="ai-usage-title" className="text-base font-semibold text-zinc-100">
            AI Usage
          </h1>
        </div>
        <p id="ai-usage-summary" className="text-sm text-zinc-400">
          Tokens, estimated cost, sessions, and plan limits for your AI coding tools, read from their logs on this
          computer. Prompts and replies are never read into this app.
        </p>
        <div id="ai-usage-controls" className="flex flex-wrap items-center gap-2">
          <Toggle
            id="ai-usage-range"
            options={RANGES.map((entry) => ({ id: entry.id, label: entry.label }))}
            value={range}
            onChange={(value) => setRange(value as AiUsageRange)}
          />
          <span id="ai-usage-updated" className="text-xs text-zinc-500">
            {snapshot ? `Updated ${formatAgo(snapshot.generatedAt, now)}` : error ? "Couldn't load" : "Reading logs…"}
          </span>
          <label id="ai-usage-live-label" className="ml-auto flex items-center gap-1.5 text-sm text-zinc-300">
            <input id="ai-usage-live" type="checkbox" checked={live} onChange={(event) => setLive(event.target.checked)} />
            Refresh every 30 seconds
          </label>
          <Button id="ai-usage-refresh" variant="outline" size="sm" disabled={loading} onClick={() => void refresh()}>
            <RefreshCw id="ai-usage-refresh-icon" className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
            Refresh
          </Button>
          <div id="ai-usage-settings-anchor" className="relative">
            <Button
              id="ai-usage-settings-button"
              variant="outline"
              size="sm"
              aria-expanded={settingsOpen}
              disabled={!settings}
              onClick={() => setSettingsOpen((open) => !open)}
            >
              <Settings2 id="ai-usage-settings-icon" className="size-3.5" aria-hidden="true" />
              Settings
            </Button>
            {settingsOpen && settings ? (
              <AiUsageSettings
                settings={settings}
                saving={saving}
                onChange={(next) => void changeSettings(next)}
                onClose={closeSettings}
              />
            ) : null}
          </div>
        </div>
      </header>
      {error ? (
        <p id="ai-usage-message" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      <div id="ai-usage-body" className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto px-4 py-3">
        {snapshot ? (
          <>
            <UsageTotals totals={snapshot.totals} rangeLabel={rangeLabel} />
            <LimitsPanel
              limits={snapshot.limits}
              fetchedAt={snapshot.limitsFetchedAt}
              liveLimits={snapshot.liveLimits}
              refreshing={snapshot.refreshing}
              onRefresh={() => void checkLimits()}
            />
            <UsageChart
              daily={snapshot.daily}
              dailyModels={snapshot.dailyModels}
              metric={metric}
              group={group}
              onMetric={setMetric}
              onGroup={setGroup}
            />
            <UsageBreakdown snapshot={snapshot} now={now} onOpenFolder={(tool) => void openFolder(tool)} />
          </>
        ) : (
          <p id="ai-usage-loading" className="py-16 text-center text-sm text-zinc-500">
            {error ? "AI usage couldn't be read." : "Reading AI tool logs. The first read can take a few seconds."}
          </p>
        )}
      </div>
    </section>
  );
}
