import { Plus, RefreshCw, Shield, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { FirewallProfile, FirewallRule } from "../../../../../types/firewall";
import { firewallDelete, firewallRules, firewallSave } from "../../../lib/firewall-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { storageIsAdmin, storageRelaunchAdmin } from "../../../lib/storage-client";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { ProgramPicker } from "./ProgramPicker";

const INPUT =
  "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400";
const PROFILES: { id: FirewallProfile; label: string }[] = [
  { id: "domain", label: "Domain" },
  { id: "private", label: "Private" },
  { id: "public", label: "Public" },
];
const PROTOCOLS = ["Any", "TCP", "UDP", "ICMPv4", "ICMPv6"];
const ACTIONS = [
  { id: "allow", label: "Allow" },
  { id: "block", label: "Block" },
];

function newRule(): FirewallRule {
  return {
    name: "",
    displayName: "",
    description: "",
    enabled: true,
    direction: "outbound",
    action: "allow",
    profiles: ["domain", "private", "public"],
    program: "",
    protocol: "Any",
    localPort: "Any",
    remotePort: "Any",
    group: "ce-desktop-tools",
    groupLabel: "",
    groupKey: "",
  };
}

function ruleKey(name: string) {
  const slug = name.replace(/[^a-zA-Z0-9]+/g, "-").replace(/^-|-$/g, "");
  return slug || "rule";
}

function programLabel(program: string) {
  if (!program.trim()) {
    return "Any";
  }
  const parts = program.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? program;
}

function profileLabel(profiles: string[]) {
  if (profiles.length === 0 || profiles.length === PROFILES.length) {
    return "All";
  }
  return profiles
    .map((profile) => PROFILES.find((entry) => entry.id === profile)?.label ?? profile)
    .join(", ");
}

function portLabel(rule: FirewallRule) {
  if (rule.protocol !== "TCP" && rule.protocol !== "UDP") {
    return "—";
  }
  if (rule.localPort === "Any" && rule.remotePort === "Any") {
    return "Any";
  }
  return `${rule.localPort} / ${rule.remotePort}`;
}

function actionLabel(action: string) {
  return ACTIONS.find((entry) => entry.id === action)?.label ?? action;
}

function matches(rule: FirewallRule, needle: string) {
  if (!needle) {
    return true;
  }
  const haystack = [
    rule.displayName,
    rule.name,
    rule.group,
    rule.program,
    rule.protocol,
    rule.localPort,
    rule.remotePort,
    rule.direction,
    rule.action,
    rule.description,
  ]
    .join(" ")
    .toLowerCase();
  return haystack.includes(needle);
}

function compareRules(left: FirewallRule, right: FirewallRule) {
  return (
    left.displayName.localeCompare(right.displayName, undefined, { sensitivity: "base" }) ||
    left.name.localeCompare(right.name)
  );
}

export function NetworkFirewall() {
  const [rules, setRules] = useState<FirewallRule[] | null>(null);
  const [draft, setDraft] = useState<FirewallRule>(newRule);
  const [filter, setFilter] = useState("");
  const [isAdmin, setIsAdmin] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const { armed, confirm } = useConfirm();

  const load = useCallback(async () => {
    setBusy(true);
    try {
      const next = await firewallRules();
      next.sort(compareRules);
      setRules(next);
      setMessage(null);
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    void load();
    void storageIsAdmin()
      .then(setIsAdmin)
      .catch(() => setIsAdmin(false));
  }, [load]);

  const needle = filter.trim().toLowerCase();
  const shown = useMemo(() => (rules ?? []).filter((rule) => matches(rule, needle)), [rules, needle]);
  const portsOpen = draft.protocol === "TCP" || draft.protocol === "UDP";
  const protocolOptions = PROTOCOLS.includes(draft.protocol) ? PROTOCOLS : [...PROTOCOLS, draft.protocol];
  const actionOptions = ACTIONS.some((entry) => entry.id === draft.action)
    ? ACTIONS
    : [...ACTIONS, { id: draft.action, label: actionLabel(draft.action) }];
  const canWrite = isAdmin === true && !busy;

  function update(patch: Partial<FirewallRule>) {
    setDraft((current) => ({ ...current, ...patch }));
  }

  function toggleProfile(profile: FirewallProfile) {
    setDraft((current) => {
      const has = current.profiles.includes(profile);
      if (has && current.profiles.length === 1) {
        return current;
      }
      const profiles = has
        ? current.profiles.filter((item) => item !== profile)
        : [...current.profiles, profile];
      return { ...current, profiles };
    });
  }

  async function save() {
    setBusy(true);
    try {
      const saved = await firewallSave(draft);
      setRules((current) => {
        const list = (current ?? []).filter((rule) => rule.name !== draft.name && rule.name !== saved.name);
        list.push(saved);
        list.sort(compareRules);
        return list;
      });
      setDraft(saved);
      setMessage({
        text: draft.name ? `Saved ${saved.displayName}.` : `Created ${saved.displayName}.`,
        error: false,
      });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    const name = draft.name;
    const label = draft.displayName || name;
    setBusy(true);
    try {
      await firewallDelete(name);
      setRules((current) => (current ?? []).filter((rule) => rule.name !== name));
      setDraft(newRule());
      setMessage({ text: `Removed ${label}.`, error: false });
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function elevate() {
    try {
      await storageRelaunchAdmin();
    } catch (caught) {
      setMessage({ text: messageOf(caught), error: true });
    }
  }

  return (
    <section id="network-firewall-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="network-firewall-header" className="flex flex-col gap-1 border-b border-zinc-800 px-4 py-3">
        <div id="network-firewall-heading" className="flex items-center gap-2">
          <Shield id="network-firewall-title-icon" className="size-4 text-zinc-400" aria-hidden="true" />
          <h1 id="network-firewall-title" className="text-base font-semibold text-zinc-100">
            Network - Firewall
          </h1>
        </div>
        <p id="network-firewall-summary" className="text-sm text-zinc-400">
          Windows Firewall rules on this computer. Creating, editing, and deleting a rule needs an administrator.
        </p>
      </header>
      <div id="firewall-panel" className="flex min-h-0 flex-1 flex-col">
      {isAdmin === false ? (
        <div
          id="firewall-admin"
          className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200"
        >
          <ShieldAlert id="firewall-admin-icon" className="size-4 shrink-0" aria-hidden="true" />
          <span id="firewall-admin-text" className="flex-1">
            You can read the rules. Creating, editing, and deleting a rule needs an administrator.
          </span>
          <Button id="firewall-admin-restart" variant="outline" size="sm" onClick={() => void elevate()}>
            Restart as administrator
          </Button>
        </div>
      ) : null}
      <div id="firewall-controls" className="flex flex-wrap items-center gap-2 border-b border-zinc-800 px-4 py-3">
        <label id="firewall-filter-label" htmlFor="firewall-filter" className="sr-only">
          Filter firewall rules
        </label>
        <input
          id="firewall-filter"
          value={filter}
          placeholder="Filter by name, program, port, or group"
          onChange={(event) => setFilter(event.target.value)}
          className={cn(INPUT, "w-80")}
        />
        <span id="firewall-count" className="text-xs text-zinc-500">
          {rules ? `${shown.length} of ${rules.length} rules` : busy ? "Loading" : "Couldn't load"}
        </span>
        <Button id="firewall-refresh" variant="outline" size="sm" disabled={busy} onClick={() => void load()}>
          <RefreshCw id="firewall-refresh-icon" className="size-3.5" aria-hidden="true" />
          Refresh
        </Button>
        <Button id="firewall-new" variant="outline" size="sm" className="ml-auto" onClick={() => setDraft(newRule())}>
          <Plus id="firewall-new-icon" className="size-3.5" aria-hidden="true" />
          New rule
        </Button>
      </div>
      {message ? (
        <p
          id="firewall-message"
          className={cn(
            "border-b px-4 py-2 text-sm",
            message.error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
          )}
        >
          {message.text}
        </p>
      ) : null}
      <div id="firewall-body" className="flex min-h-0 flex-1 gap-3 overflow-hidden px-4 py-3">
        <div id="firewall-table-wrap" className="min-h-0 min-w-0 flex-1 overflow-auto rounded-md border border-zinc-800">
          <table id="firewall-table" className="w-full min-w-[880px] text-left text-sm">
            <thead id="firewall-table-head" className="sticky top-0 z-10 bg-zinc-900 text-xs text-zinc-500">
              <tr id="firewall-table-head-row">
                <th id="firewall-column-enabled" className="w-14 px-3 py-2 font-medium">
                  On
                </th>
                <th id="firewall-column-name" className="px-3 py-2 font-medium">
                  Name
                </th>
                <th id="firewall-column-direction" className="w-24 px-3 py-2 font-medium">
                  Direction
                </th>
                <th id="firewall-column-action" className="w-20 px-3 py-2 font-medium">
                  Action
                </th>
                <th id="firewall-column-profiles" className="w-36 px-3 py-2 font-medium">
                  Profiles
                </th>
                <th id="firewall-column-program" className="px-3 py-2 font-medium">
                  Program
                </th>
                <th id="firewall-column-protocol" className="w-20 px-3 py-2 font-medium">
                  Protocol
                </th>
                <th id="firewall-column-ports" className="w-36 px-3 py-2 font-medium">
                  Ports
                </th>
                <th id="firewall-column-group" className="px-3 py-2 font-medium">
                  Group
                </th>
              </tr>
            </thead>
            <tbody id="firewall-table-body">
              {shown.length === 0 ? (
                <tr id="firewall-empty-row">
                  <td id="firewall-empty" colSpan={9} className="px-3 py-6 text-sm text-zinc-500">
                    {rules === null
                      ? "Loading firewall rules."
                      : needle
                        ? "Nothing matches the filter."
                        : "No firewall rules."}
                  </td>
                </tr>
              ) : (
                shown.map((rule) => {
                  const key = ruleKey(rule.name);
                  const selected = draft.name !== "" && draft.name === rule.name;
                  return (
                    <tr
                      id={`firewall-rule-${key}`}
                      key={rule.name}
                      aria-selected={selected}
                      onClick={() => setDraft({ ...rule })}
                      className={cn(
                        "cursor-pointer border-t border-zinc-800",
                        selected ? "bg-zinc-800" : "hover:bg-zinc-900",
                      )}
                    >
                      <td id={`firewall-rule-${key}-enabled`} className="px-3 py-2 text-xs text-zinc-300">
                        {rule.enabled ? "Yes" : "No"}
                      </td>
                      <td id={`firewall-rule-${key}-name`} className="max-w-48 truncate px-3 py-2 text-zinc-100" title={rule.displayName}>
                        {rule.displayName || rule.name}
                      </td>
                      <td id={`firewall-rule-${key}-direction`} className="px-3 py-2 capitalize text-zinc-300">
                        {rule.direction}
                      </td>
                      <td id={`firewall-rule-${key}-action`} className="px-3 py-2 text-zinc-300">
                        {actionLabel(rule.action)}
                      </td>
                      <td id={`firewall-rule-${key}-profiles`} className="truncate px-3 py-2 text-zinc-400">
                        {profileLabel(rule.profiles)}
                      </td>
                      <td
                        id={`firewall-rule-${key}-program`}
                        className="max-w-40 truncate px-3 py-2 text-zinc-400"
                        title={rule.program || "Any program"}
                      >
                        {programLabel(rule.program)}
                      </td>
                      <td id={`firewall-rule-${key}-protocol`} className="px-3 py-2 text-zinc-300">
                        {rule.protocol}
                      </td>
                      <td id={`firewall-rule-${key}-ports`} className="truncate px-3 py-2 font-mono text-xs text-zinc-400">
                        {portLabel(rule)}
                      </td>
                      <td
                        id={`firewall-rule-${key}-group`}
                        className="max-w-40 truncate px-3 py-2 text-zinc-400"
                        title={rule.groupKey && rule.groupKey !== rule.group ? rule.groupKey : rule.group}
                      >
                        {rule.group}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
        <form
          id="firewall-form"
          className="flex w-80 shrink-0 flex-col gap-3 overflow-auto rounded-md border border-zinc-800 bg-zinc-950/40 p-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (canWrite) {
              void save();
            }
          }}
        >
          <div id="firewall-form-heading" className="flex flex-col gap-1">
            <h2 id="firewall-form-title" className="text-sm font-medium text-zinc-100">
              {draft.name ? "Edit rule" : "New rule"}
            </h2>
            {draft.name ? (
              <p id="firewall-form-id" className="truncate font-mono text-[10px] text-zinc-500" title={draft.name}>
                {draft.name}
              </p>
            ) : (
              <p id="firewall-form-id" className="text-xs text-zinc-500">
                This creates a rule in the Windows firewall.
              </p>
            )}
          </div>
          <label id="firewall-name-label" htmlFor="firewall-name" className="flex flex-col gap-1 text-xs text-zinc-400">
            Name
            <input
              id="firewall-name"
              value={draft.displayName}
              onChange={(event) => update({ displayName: event.target.value })}
              className={INPUT}
              required
            />
          </label>
          <label id="firewall-enabled-label" className="flex items-center gap-2 text-sm text-zinc-300">
            <input
              id="firewall-enabled"
              type="checkbox"
              checked={draft.enabled}
              onChange={(event) => update({ enabled: event.target.checked })}
            />
            Enabled
          </label>
          <div id="firewall-direction-action" className="grid grid-cols-2 gap-2">
            <label id="firewall-direction-label" htmlFor="firewall-direction" className="flex flex-col gap-1 text-xs text-zinc-400">
              Direction
              <select
                id="firewall-direction"
                value={draft.direction}
                onChange={(event) => update({ direction: event.target.value })}
                className={INPUT}
              >
                <option id="firewall-direction-inbound" value="inbound">
                  Inbound
                </option>
                <option id="firewall-direction-outbound" value="outbound">
                  Outbound
                </option>
              </select>
            </label>
            <label id="firewall-action-label" htmlFor="firewall-action" className="flex flex-col gap-1 text-xs text-zinc-400">
              Action
              <select
                id="firewall-action"
                value={draft.action}
                onChange={(event) => update({ action: event.target.value })}
                className={INPUT}
              >
                {actionOptions.map((entry) => (
                  <option id={`firewall-action-${entry.id}`} key={entry.id} value={entry.id}>
                    {entry.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <fieldset id="firewall-profiles" className="flex flex-col gap-1">
            <legend id="firewall-profiles-legend" className="text-xs text-zinc-400">
              Profiles
            </legend>
            <div id="firewall-profiles-options" className="flex flex-wrap gap-3">
              {PROFILES.map((profile) => (
                <label
                  id={`firewall-profile-${profile.id}-label`}
                  key={profile.id}
                  className="flex items-center gap-1.5 text-sm text-zinc-300"
                >
                  <input
                    id={`firewall-profile-${profile.id}`}
                    type="checkbox"
                    checked={draft.profiles.includes(profile.id)}
                    onChange={() => toggleProfile(profile.id)}
                  />
                  {profile.label}
                </label>
              ))}
            </div>
          </fieldset>
          <div id="firewall-program-field" className="flex flex-col gap-1">
            <label id="firewall-program-label" htmlFor="firewall-program" className="text-xs text-zinc-400">
              Program
            </label>
            <ProgramPicker
              id="firewall-program"
              program={draft.program}
              onChange={(program) => update({ program })}
              onError={(text) => setMessage({ text, error: true })}
            />
          </div>
          <label id="firewall-protocol-label" htmlFor="firewall-protocol" className="flex flex-col gap-1 text-xs text-zinc-400">
            Protocol
            <select
              id="firewall-protocol"
              value={draft.protocol}
              onChange={(event) => update({ protocol: event.target.value })}
              className={INPUT}
            >
              {protocolOptions.map((protocol) => (
                <option id={`firewall-protocol-${protocol}`} key={protocol} value={protocol}>
                  {protocol}
                </option>
              ))}
            </select>
          </label>
          <div id="firewall-ports" className="grid grid-cols-2 gap-2">
            <label id="firewall-local-port-label" htmlFor="firewall-local-port" className="flex flex-col gap-1 text-xs text-zinc-400">
              Local port
              <input
                id="firewall-local-port"
                value={draft.localPort}
                disabled={!portsOpen}
                placeholder="Any"
                onChange={(event) => update({ localPort: event.target.value })}
                className={INPUT}
              />
            </label>
            <label id="firewall-remote-port-label" htmlFor="firewall-remote-port" className="flex flex-col gap-1 text-xs text-zinc-400">
              Remote port
              <input
                id="firewall-remote-port"
                value={draft.remotePort}
                disabled={!portsOpen}
                placeholder="Any"
                onChange={(event) => update({ remotePort: event.target.value })}
                className={INPUT}
              />
            </label>
          </div>
          <label id="firewall-group-label" htmlFor="firewall-group" className="flex flex-col gap-1 text-xs text-zinc-400">
            Group
            <input
              id="firewall-group"
              value={draft.group}
              onChange={(event) => update({ group: event.target.value })}
              className={INPUT}
            />
            {draft.name ? (
              <span id="firewall-group-hint" className="text-[11px] text-zinc-500">
                An existing rule keeps its group.
              </span>
            ) : null}
          </label>
          <label id="firewall-description-label" htmlFor="firewall-description" className="flex flex-col gap-1 text-xs text-zinc-400">
            Description
            <textarea
              id="firewall-description"
              value={draft.description}
              rows={3}
              onChange={(event) => update({ description: event.target.value })}
              className="rounded-md border border-zinc-700 bg-zinc-950 px-2 py-1.5 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400"
            />
          </label>
          <div id="firewall-form-actions" className="mt-auto flex items-center gap-2">
            <Button id="firewall-save" type="submit" variant="primary" size="sm" disabled={!canWrite}>
              {draft.name ? "Save" : "Create"}
            </Button>
            {draft.name ? (
              <Button
                id="firewall-delete"
                variant={armed === "firewall-delete" ? "destructive" : "outline"}
                size="sm"
                disabled={!canWrite}
                onClick={() => confirm("firewall-delete", () => void remove())}
              >
                {armed === "firewall-delete" ? "Confirm" : "Delete"}
              </Button>
            ) : null}
          </div>
        </form>
      </div>
    </div>
    </section>
  );
}
