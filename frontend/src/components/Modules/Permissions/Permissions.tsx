import { Plus, RefreshCw, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  PermissionApp,
  PermissionBlockEvent,
  PermissionCapability,
  PermissionCapabilityTarget,
  PermissionRule,
  PermissionRulesState,
} from "../../../../../types/permissions";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import {
  onPermissionsBlocked,
  permissionsActivity,
  permissionsDeleteRule,
  permissionsList,
  permissionsRules,
  permissionsSaveRule,
  permissionsSetApp,
  permissionsSetCapability,
} from "../../../lib/permissions-client";
import { Button } from "../../Button";
import { PermissionActivity } from "./PermissionActivity";
import { PermissionRules } from "./PermissionRules";
import { INPUT, accessLabel, fileName, isProgramPath, lastUsed, newRule, ruleLabel, sameProgram, slug } from "./permissions-format";

type View = "apps" | "rules" | "activity";

const REFRESH_MS = 4000;
const LOG_LIMIT = 200;

function ruleFor(rules: PermissionRule[], app: PermissionApp) {
  return rules.find((rule) =>
    rule.kind === app.kind && (app.kind === "packaged" ? rule.program === app.key : sameProgram(rule.program, app.path)),
  );
}

function matches(app: PermissionApp, needle: string) {
  return !needle || `${app.name} ${app.path}`.toLowerCase().includes(needle);
}

function AccessSwitch({
  id,
  label,
  allowed,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  allowed: boolean | null;
  disabled: boolean;
  onChange: (allowed: boolean) => void;
}) {
  const on = allowed !== false;
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={on}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className="flex items-center gap-2 rounded-md border border-zinc-700 px-2 py-1 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-40"
    >
      <span id={`${id}-track`} className={cn("relative h-4 w-7 rounded-full transition-colors", on ? "bg-emerald-600" : "bg-zinc-700")}>
        <span
          id={`${id}-thumb`}
          className={cn("absolute top-0.5 size-3 rounded-full bg-white transition-all", on ? "left-3.5" : "left-0.5")}
        />
      </span>
      <span id={`${id}-label`}>
        {label}: {on ? "On" : "Off"}
      </span>
    </button>
  );
}

export function Permissions() {
  const [capabilities, setCapabilities] = useState<PermissionCapability[] | null>(null);
  const [rulesState, setRulesState] = useState<PermissionRulesState | null>(null);
  const [events, setEvents] = useState<PermissionBlockEvent[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [view, setView] = useState<View>("apps");
  const [draft, setDraft] = useState<PermissionRule>(() => newRule());
  const [filter, setFilter] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);

  const refreshList = useCallback(async () => {
    const next = await permissionsList();
    setCapabilities(next);
    setSelectedId((current) => (current && next.some((entry) => entry.id === current) ? current : (next[0]?.id ?? "")));
  }, []);

  const load = useCallback(async () => {
    setBusy(true);
    try {
      const [, nextRules, nextEvents] = await Promise.all([refreshList(), permissionsRules(), permissionsActivity()]);
      setRulesState(nextRules);
      setEvents(nextEvents);
      setMessage(nextRules.error ? { text: nextRules.error, error: true } : null);
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }, [refreshList]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void refreshList().catch(() => undefined);
      }
    }, REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refreshList]);

  useEffect(() => {
    const stop = onPermissionsBlocked((event) => {
      setEvents((current) => [event, ...current].slice(0, LOG_LIMIT));
      setMessage({
        text:
          event.outcome === "closed"
            ? `Closed ${fileName(event.program)} when it used ${event.capabilityLabel.toLowerCase()}.`
            : `Couldn't close ${fileName(event.program)}: ${event.detail}`,
        error: event.outcome !== "closed",
      });
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, []);

  const rules = useMemo(() => rulesState?.rules ?? [], [rulesState]);
  const selected = capabilities?.find((entry) => entry.id === selectedId) ?? null;
  const needle = filter.trim().toLowerCase();
  const shownApps = useMemo(() => (selected?.apps ?? []).filter((app) => matches(app, needle)), [selected, needle]);
  const canSave = Boolean(rulesState?.settingsFolder);

  async function setCapability(capability: PermissionCapability, target: PermissionCapabilityTarget, allowed: boolean) {
    setBusy(true);
    try {
      await permissionsSetCapability(capability.id, target, allowed);
      await refreshList();
      const scope = target === "all" ? capability.label : `${capability.label} for desktop apps`;
      setMessage({ text: `${scope} is ${allowed ? "on" : "off"}.`, error: false });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function setApp(capability: PermissionCapability, app: PermissionApp, allowed: boolean) {
    setBusy(true);
    try {
      await permissionsSetApp(capability.id, app.key, allowed);
      await refreshList();
      setMessage({ text: `${app.name} is ${allowed ? "allowed" : "denied"} ${capability.label.toLowerCase()}.`, error: false });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function setDesktopApp(capability: PermissionCapability, app: PermissionApp, allowed: boolean) {
    const existing = ruleFor(rules, app);
    setBusy(true);
    try {
      if (allowed) {
        if (existing) {
          const remaining = existing.capabilities.filter((id) => id !== capability.id);
          setRulesState(
            remaining.length > 0
              ? await permissionsSaveRule({ ...existing, capabilities: remaining })
              : await permissionsDeleteRule(existing.id),
          );
        }
      } else {
        const capabilitiesList = existing?.capabilities.includes(capability.id)
          ? existing.capabilities
          : [...(existing?.capabilities ?? []), capability.id];
        setRulesState(
          await permissionsSaveRule(
            existing
              ? { ...existing, enabled: true, capabilities: capabilitiesList }
              : newRule("desktop", app.path, [capability.id]),
          ),
        );
      }
      await refreshList();
      setMessage({
        text: allowed
          ? `${app.name} is allowed ${capability.label.toLowerCase()}.`
          : `${app.name} is denied ${capability.label.toLowerCase()}. It is closed if it starts using it.`,
        error: false,
      });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  function block(capability: PermissionCapability, app: PermissionApp) {
    const existing = ruleFor(rules, app);
    if (existing) {
      const capabilitiesList = existing.capabilities.includes(capability.id)
        ? existing.capabilities
        : [...existing.capabilities, capability.id];
      setDraft({ ...existing, enabled: true, capabilities: capabilitiesList });
    } else {
      setDraft(newRule(app.kind, app.kind === "packaged" ? app.key : app.path, [capability.id]));
    }
    setView("rules");
  }

  function startRule() {
    setDraft(newRule());
    setView("rules");
  }

  async function saveRule(rule: PermissionRule) {
    setBusy(true);
    try {
      const before = new Set(rules.map((entry) => entry.id));
      const next = await permissionsSaveRule(rule);
      setRulesState(next);
      const savedRule = rule.id
        ? next.rules.find((entry) => entry.id === rule.id)
        : next.rules.find((entry) => !before.has(entry.id));
      if (savedRule) {
        setDraft(savedRule);
      }
      await refreshList();
      setMessage({ text: `${rule.id ? "Saved" : "Created"} ${savedRule ? ruleLabel(savedRule) : "the rule"}.`, error: false });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function deleteRule(id: string) {
    const label = rules.find((entry) => entry.id === id);
    setBusy(true);
    try {
      const next = await permissionsDeleteRule(id);
      setRulesState(next);
      setDraft(newRule());
      await refreshList();
      setMessage({ text: `Removed ${label ? ruleLabel(label) : "the rule"}.`, error: false });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  const tabs: { id: View; label: string }[] = [
    { id: "apps", label: "Apps" },
    { id: "rules", label: `Rules (${rules.length})` },
    { id: "activity", label: `Blocked (${events.length})` },
  ];

  return (
    <section id="permissions-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="permissions-header" className="flex flex-col gap-1 border-b border-zinc-800 px-4 py-3">
        <div id="permissions-heading" className="flex items-center gap-2">
          <ShieldCheck id="permissions-title-icon" className="size-4 text-zinc-400" aria-hidden="true" />
          <h1 id="permissions-title" className="text-base font-semibold text-zinc-100">
            Permissions
          </h1>
        </div>
        <p id="permissions-summary" className="text-sm text-zinc-400">
          Windows privacy permissions for your account, the apps that asked for each one, and rules that keep an app away
          from them.
        </p>
      </header>
      <div id="permissions-controls" className="flex flex-wrap items-center gap-2 border-b border-zinc-800 px-4 py-3">
        <div id="permissions-tabs" role="tablist" className="flex rounded-md border border-zinc-700 p-0.5">
          {tabs.map((tab) => (
            <button
              id={`permissions-tab-${tab.id}`}
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={view === tab.id}
              onClick={() => setView(tab.id)}
              className={cn(
                "rounded px-2.5 py-1 text-xs",
                view === tab.id ? "bg-zinc-700 text-zinc-100" : "text-zinc-400 hover:text-zinc-200",
              )}
            >
              {tab.label}
            </button>
          ))}
        </div>
        {view === "apps" ? (
          <>
            <label id="permissions-filter-label" htmlFor="permissions-filter" className="sr-only">
              Filter apps
            </label>
            <input
              id="permissions-filter"
              value={filter}
              placeholder="Filter apps by name or path"
              onChange={(event) => setFilter(event.target.value)}
              className={cn(INPUT, "w-72")}
            />
          </>
        ) : null}
        <Button id="permissions-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void load()}>
          <RefreshCw id="permissions-refresh-icon" className="size-3.5" aria-hidden="true" />
          Refresh
        </Button>
        <Button id="permissions-new-rule" variant="outline" size="sm" className="ml-auto" onClick={startRule}>
          <Plus id="permissions-new-rule-icon" className="size-3.5" aria-hidden="true" />
          New rule
        </Button>
      </div>
      {!canSave && rulesState ? (
        <p id="permissions-folder-note" className="border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200">
          Choose a settings folder to save rules. They are stored in permission-rules.json beside the settings file.
        </p>
      ) : null}
      {message ? (
        <p
          id="permissions-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}
      <div id="permissions-body" className="flex min-h-0 flex-1 gap-3 overflow-hidden px-4 py-3">
        {view === "rules" ? (
          <PermissionRules
            rules={rules}
            capabilities={capabilities ?? []}
            draft={draft}
            busy={busy}
            canSave={canSave}
            onDraft={setDraft}
            onSave={(rule) => void saveRule(rule)}
            onDelete={(id) => void deleteRule(id)}
            onError={(text) => setMessage({ text, error: true })}
          />
        ) : view === "activity" ? (
          <PermissionActivity events={events} />
        ) : (
          <>
            <nav id="permissions-capabilities" aria-label="Permissions" className="flex w-56 shrink-0 flex-col overflow-auto rounded-md border border-zinc-800">
              {capabilities === null ? (
                <p id="permissions-capabilities-loading" className="px-3 py-4 text-sm text-zinc-500">
                  {busy ? "Reading permissions." : "Couldn't read permissions."}
                </p>
              ) : capabilities.length === 0 ? (
                <p id="permissions-capabilities-empty" className="px-3 py-4 text-sm text-zinc-500">
                  Windows has no privacy permissions recorded.
                </p>
              ) : (
                capabilities.map((capability) => {
                  const inUse = capability.apps.filter((app) => app.inUse).length;
                  const active = capability.id === selectedId;
                  return (
                    <button
                      id={`permissions-capability-${slug(capability.id)}`}
                      key={capability.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setSelectedId(capability.id)}
                      className={cn(
                        "flex items-center gap-2 border-b border-zinc-800 px-3 py-2 text-left last:border-b-0",
                        active ? "bg-zinc-800" : "hover:bg-zinc-900",
                      )}
                    >
                      <span id={`permissions-capability-${slug(capability.id)}-copy`} className="min-w-0 flex-1">
                        <span id={`permissions-capability-${slug(capability.id)}-label`} className="block truncate text-sm text-zinc-100">
                          {capability.label}
                        </span>
                        <span id={`permissions-capability-${slug(capability.id)}-detail`} className="block truncate text-xs text-zinc-500">
                          {capability.allowed === false ? "Off" : "On"} · {capability.apps.length}{" "}
                          {capability.apps.length === 1 ? "app" : "apps"}
                        </span>
                      </span>
                      {inUse > 0 ? (
                        <span
                          id={`permissions-capability-${slug(capability.id)}-in-use`}
                          className="rounded bg-amber-900/60 px-1.5 py-0.5 text-[10px] text-amber-200"
                          title={`${inUse} in use now`}
                        >
                          {inUse} in use
                        </span>
                      ) : null}
                    </button>
                  );
                })
              )}
            </nav>
            <div id="permissions-apps" className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-hidden">
              {selected ? (
                <div id="permissions-apps-header" className="flex flex-wrap items-center gap-2">
                  <h2 id="permissions-apps-title" className="mr-auto text-sm font-medium text-zinc-100">
                    {selected.label}
                  </h2>
                  <AccessSwitch
                    id="permissions-switch-all"
                    label="All apps"
                    allowed={selected.allowed}
                    disabled={busy}
                    onChange={(allowed) => void setCapability(selected, "all", allowed)}
                  />
                  <AccessSwitch
                    id="permissions-switch-desktop"
                    label="Desktop apps"
                    allowed={selected.desktopAllowed}
                    disabled={busy}
                    onChange={(allowed) => void setCapability(selected, "desktop", allowed)}
                  />
                </div>
              ) : null}
              {selected?.apps.some((app) => app.kind === "desktop") ? (
                <p id="permissions-desktop-hint" className="text-xs text-zinc-500">
                  Windows has no switch for one desktop app. Denying a desktop app saves a rule, and the app is closed
                  when it starts using {selected.label.toLowerCase()}.
                </p>
              ) : null}
              <div id="permissions-apps-table-wrap" className="min-h-0 flex-1 overflow-auto rounded-md border border-zinc-800">
                <table id="permissions-apps-table" className="w-full min-w-[720px] text-left text-sm">
                  <thead id="permissions-apps-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
                    <tr id="permissions-apps-head-row">
                      <th id="permissions-apps-column-name" className="px-3 py-2 font-medium">
                        App
                      </th>
                      <th id="permissions-apps-column-type" className="w-20 px-3 py-2 font-medium">
                        Type
                      </th>
                      <th id="permissions-apps-column-access" className="w-36 px-3 py-2 font-medium">
                        Access
                      </th>
                      <th id="permissions-apps-column-used" className="w-36 px-3 py-2 font-medium">
                        Last used
                      </th>
                      <th id="permissions-apps-column-rule" className="w-40 px-3 py-2 font-medium">
                        Rule
                      </th>
                    </tr>
                  </thead>
                  <tbody id="permissions-apps-body">
                    {shownApps.length === 0 ? (
                      <tr id="permissions-apps-empty-row">
                        <td id="permissions-apps-empty" colSpan={5} className="px-3 py-6 text-sm text-zinc-500">
                          {!selected
                            ? "Choose a permission."
                            : needle
                              ? "No apps match the filter."
                              : "No app has asked for this permission yet."}
                        </td>
                      </tr>
                    ) : (
                      shownApps.map((app) => {
                        const key = slug(`${app.kind}-${app.key}`);
                        const rule = ruleFor(rules, app);
                        const blocked = Boolean(rule?.enabled && selected && rule.capabilities.includes(selected.id));
                        return (
                          <tr id={`permissions-app-${key}`} key={`${app.kind}-${app.key}`} className="border-t border-zinc-800">
                            <td id={`permissions-app-${key}-name`} className="max-w-72 px-3 py-2" title={app.path}>
                              <span id={`permissions-app-${key}-title`} className="flex items-center gap-2">
                                <span id={`permissions-app-${key}-label`} className="truncate text-zinc-100">
                                  {app.name}
                                </span>
                                {app.inUse ? (
                                  <span
                                    id={`permissions-app-${key}-in-use`}
                                    className="shrink-0 rounded bg-amber-900/60 px-1.5 py-0.5 text-[10px] text-amber-200"
                                  >
                                    In use
                                  </span>
                                ) : null}
                              </span>
                              <span id={`permissions-app-${key}-path`} className="block truncate text-xs text-zinc-500">
                                {app.path}
                              </span>
                            </td>
                            <td id={`permissions-app-${key}-type`} className="px-3 py-2 text-zinc-400">
                              {app.kind === "packaged" ? "Store" : "Desktop"}
                            </td>
                            <td id={`permissions-app-${key}-access`} className="px-3 py-2">
                              {app.kind === "packaged" && selected ? (
                                <select
                                  id={`permissions-app-${key}-access-select`}
                                  value={app.allowed === false ? "deny" : app.allowed === true ? "allow" : ""}
                                  disabled={busy}
                                  onChange={(event) => void setApp(selected, app, event.target.value === "allow")}
                                  className={cn(INPUT, "h-7 text-xs")}
                                >
                                  {app.allowed === null ? (
                                    <option id={`permissions-app-${key}-access-unset`} value="" disabled>
                                      Not set
                                    </option>
                                  ) : null}
                                  <option id={`permissions-app-${key}-access-allow`} value="allow">
                                    Allowed
                                  </option>
                                  <option id={`permissions-app-${key}-access-deny`} value="deny">
                                    Denied
                                  </option>
                                </select>
                              ) : selected && selected.allowed !== false && selected.desktopAllowed !== false && isProgramPath(app.path) ? (
                                <select
                                  id={`permissions-app-${key}-access-select`}
                                  value={blocked ? "deny" : "allow"}
                                  disabled={busy || !canSave}
                                  title={
                                    canSave
                                      ? "Windows has no switch for one desktop app. Denied closes the app when it starts using this."
                                      : "Choose a settings folder to save rules."
                                  }
                                  onChange={(event) => void setDesktopApp(selected, app, event.target.value === "allow")}
                                  className={cn(INPUT, "h-7 text-xs")}
                                >
                                  <option id={`permissions-app-${key}-access-allow`} value="allow">
                                    Allowed
                                  </option>
                                  <option id={`permissions-app-${key}-access-deny`} value="deny">
                                    Denied
                                  </option>
                                </select>
                              ) : (
                                <span
                                  id={`permissions-app-${key}-access-label`}
                                  className="text-xs text-zinc-400"
                                  title={
                                    selected?.allowed === false || selected?.desktopAllowed === false
                                      ? "The switch is off, so Windows denies every desktop app."
                                      : "This entry is not a program, so it follows the Desktop apps switch."
                                  }
                                >
                                  {selected?.allowed === false || selected?.desktopAllowed === false
                                    ? accessLabel(false)
                                    : accessLabel(selected?.desktopAllowed ?? null)}
                                </span>
                              )}
                            </td>
                            <td id={`permissions-app-${key}-used`} className="px-3 py-2 text-xs text-zinc-400">
                              {lastUsed(app)}
                            </td>
                            <td id={`permissions-app-${key}-rule`} className="px-3 py-2">
                              {blocked && rule ? (
                                <Button
                                  id={`permissions-app-${key}-open-rule`}
                                  variant="ghost"
                                  size="xs"
                                  onClick={() => {
                                    setDraft({ ...rule, capabilities: [...rule.capabilities] });
                                    setView("rules");
                                  }}
                                >
                                  {ruleLabel(rule)}
                                </Button>
                              ) : (
                                <Button
                                  id={`permissions-app-${key}-block`}
                                  variant="outline"
                                  size="xs"
                                  disabled={!selected}
                                  onClick={() => selected && block(selected, app)}
                                >
                                  Block
                                </Button>
                              )}
                            </td>
                          </tr>
                        );
                      })
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          </>
        )}
      </div>
    </section>
  );
}
