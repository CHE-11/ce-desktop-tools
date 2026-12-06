import { Plus } from "lucide-react";
import { useMemo } from "react";
import type { PermissionAppKind, PermissionCapability, PermissionRule } from "../../../../../types/permissions";
import { cn } from "../../../lib/cn";
import { useConfirm } from "../../../lib/use-confirm";
import { Button } from "../../Button";
import { ProgramPicker } from "../Network_Firewall/ProgramPicker";
import { INPUT, newRule, packageName, programLabel, ruleLabel, slug } from "./permissions-format";

type PermissionRulesProps = {
  rules: PermissionRule[];
  capabilities: PermissionCapability[];
  draft: PermissionRule;
  busy: boolean;
  canSave: boolean;
  onDraft: (rule: PermissionRule) => void;
  onSave: (rule: PermissionRule) => void;
  onDelete: (id: string) => void;
  onError: (text: string) => void;
};

const KINDS: { id: PermissionAppKind; label: string }[] = [
  { id: "desktop", label: "Desktop program" },
  { id: "packaged", label: "Store app" },
];

export function PermissionRules({
  rules,
  capabilities,
  draft,
  busy,
  canSave,
  onDraft,
  onSave,
  onDelete,
  onError,
}: PermissionRulesProps) {
  const { armed, confirm } = useConfirm();
  const saved = rules.some((rule) => rule.id === draft.id);

  const packages = useMemo(() => {
    const byKey = new Map<string, string>();
    for (const capability of capabilities) {
      for (const app of capability.apps) {
        if (app.kind === "packaged" && !byKey.has(app.key)) {
          byKey.set(app.key, app.name);
        }
      }
    }
    if (draft.kind === "packaged" && draft.program && !byKey.has(draft.program)) {
      byKey.set(draft.program, packageName(draft.program));
    }
    return [...byKey.entries()]
      .map(([key, name]) => ({ key, name }))
      .sort((left, right) => left.name.localeCompare(right.name, undefined, { sensitivity: "base" }));
  }, [capabilities, draft.kind, draft.program]);

  const choices = useMemo(() => {
    const known = capabilities.map((capability) => ({ id: capability.id, label: capability.label }));
    const extra = draft.capabilities
      .filter((id) => !known.some((entry) => entry.id === id))
      .map((id) => ({ id, label: id }));
    return [...known, ...extra];
  }, [capabilities, draft.capabilities]);

  function update(patch: Partial<PermissionRule>) {
    onDraft({ ...draft, ...patch });
  }

  function toggleCapability(id: string) {
    const has = draft.capabilities.includes(id);
    update({
      capabilities: has ? draft.capabilities.filter((item) => item !== id) : [...draft.capabilities, id],
    });
  }

  return (
    <div id="permissions-rules" className="flex min-h-0 flex-1 gap-3 overflow-hidden">
      <div id="permissions-rules-list-wrap" className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-zinc-800">
        <div id="permissions-rules-list-header" className="flex items-center gap-2 border-b border-zinc-800 bg-zinc-900 px-3 py-2">
          <h2 id="permissions-rules-list-title" className="flex-1 text-xs font-medium text-zinc-400">
            {rules.length === 1 ? "1 rule" : `${rules.length} rules`}
          </h2>
          <Button id="permissions-rules-new" variant="ghost" size="xs" onClick={() => onDraft(newRule())}>
            <Plus id="permissions-rules-new-icon" className="size-3.5" aria-hidden="true" />
            New rule
          </Button>
        </div>
        <ul id="permissions-rules-list" className="min-h-0 flex-1 overflow-auto">
          {rules.length === 0 ? (
            <li id="permissions-rules-empty" className="px-3 py-6 text-sm text-zinc-500">
              No rules yet. Pick a permission, then choose Block next to an app, or create a rule here.
            </li>
          ) : (
            rules.map((rule) => {
              const key = slug(rule.id);
              const selected = rule.id === draft.id;
              return (
                <li id={`permissions-rule-${key}`} key={rule.id} className="border-b border-zinc-800 last:border-b-0">
                  <button
                    id={`permissions-rule-${key}-open`}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => onDraft({ ...rule, capabilities: [...rule.capabilities] })}
                    className={cn(
                      "flex w-full flex-col gap-1 px-3 py-2 text-left",
                      selected ? "bg-zinc-800" : "hover:bg-zinc-900",
                    )}
                  >
                    <span id={`permissions-rule-${key}-heading`} className="flex items-center gap-2">
                      <span id={`permissions-rule-${key}-name`} className="min-w-0 flex-1 truncate text-sm text-zinc-100">
                        {ruleLabel(rule)}
                      </span>
                      <span
                        id={`permissions-rule-${key}-state`}
                        className={cn("text-[11px]", rule.enabled ? "text-emerald-400" : "text-zinc-500")}
                      >
                        {rule.enabled ? "On" : "Off"}
                      </span>
                    </span>
                    <span id={`permissions-rule-${key}-program`} className="truncate text-xs text-zinc-500" title={rule.program}>
                      {rule.kind === "packaged" ? "Store app" : "Desktop"} · {programLabel(rule.kind, rule.program)}
                    </span>
                    <span id={`permissions-rule-${key}-capabilities`} className="flex flex-wrap gap-1">
                      {rule.capabilities.map((id) => (
                        <span
                          id={`permissions-rule-${key}-capability-${slug(id)}`}
                          key={id}
                          className="rounded bg-red-950/60 px-1.5 py-0.5 text-[10px] text-red-300"
                        >
                          {capabilities.find((capability) => capability.id === id)?.label ?? id}
                        </span>
                      ))}
                    </span>
                  </button>
                </li>
              );
            })
          )}
        </ul>
      </div>
      <form
        id="permissions-rule-form"
        className="flex w-80 shrink-0 flex-col gap-3 overflow-auto rounded-md border border-zinc-800 bg-zinc-950/40 p-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (canSave && !busy) {
            onSave(draft);
          }
        }}
      >
        <div id="permissions-rule-form-heading" className="flex flex-col gap-1">
          <h2 id="permissions-rule-form-title" className="text-sm font-medium text-zinc-100">
            {saved ? "Edit rule" : "New rule"}
          </h2>
          <p id="permissions-rule-form-note" className="text-xs text-zinc-500">
            {draft.kind === "packaged"
              ? "Windows denies the permission to this Store app until the rule is turned off or deleted."
              : "Windows can't deny one desktop program, so this app closes the program when it starts using a blocked permission."}
          </p>
        </div>
        <label id="permissions-rule-name-label" htmlFor="permissions-rule-name" className="flex flex-col gap-1 text-xs text-zinc-400">
          Name
          <input
            id="permissions-rule-name"
            value={draft.name}
            placeholder={programLabel(draft.kind, draft.program)}
            onChange={(event) => update({ name: event.target.value })}
            className={INPUT}
          />
        </label>
        <label id="permissions-rule-enabled-label" className="flex items-center gap-2 text-sm text-zinc-300">
          <input
            id="permissions-rule-enabled"
            type="checkbox"
            checked={draft.enabled}
            onChange={(event) => update({ enabled: event.target.checked })}
          />
          Enabled
        </label>
        <fieldset id="permissions-rule-kind" className="flex flex-col gap-1">
          <legend id="permissions-rule-kind-legend" className="text-xs text-zinc-400">
            App type
          </legend>
          <div id="permissions-rule-kind-options" className="flex gap-3">
            {KINDS.map((kind) => (
              <label id={`permissions-rule-kind-${kind.id}-label`} key={kind.id} className="flex items-center gap-1.5 text-sm text-zinc-300">
                <input
                  id={`permissions-rule-kind-${kind.id}`}
                  type="radio"
                  name="permissions-rule-kind"
                  checked={draft.kind === kind.id}
                  onChange={() => update({ kind: kind.id, program: "" })}
                />
                {kind.label}
              </label>
            ))}
          </div>
        </fieldset>
        {draft.kind === "desktop" ? (
          <div id="permissions-rule-program-field" className="flex flex-col gap-1">
            <label id="permissions-rule-program-label" htmlFor="permissions-rule-program" className="text-xs text-zinc-400">
              Program
            </label>
            <ProgramPicker
              id="permissions-rule-program"
              program={draft.program}
              allowAny={false}
              onChange={(program) => update({ program })}
              onError={onError}
            />
          </div>
        ) : (
          <label id="permissions-rule-package-label" htmlFor="permissions-rule-package" className="flex flex-col gap-1 text-xs text-zinc-400">
            Store app
            <select
              id="permissions-rule-package"
              value={draft.program}
              onChange={(event) => update({ program: event.target.value })}
              className={INPUT}
            >
              <option id="permissions-rule-package-none" value="">
                Choose a Store app
              </option>
              {packages.map((entry) => (
                <option id={`permissions-rule-package-${slug(entry.key)}`} key={entry.key} value={entry.key}>
                  {entry.name}
                </option>
              ))}
            </select>
            {draft.program ? (
              <span id="permissions-rule-package-family" className="truncate font-mono text-[10px] text-zinc-500" title={draft.program}>
                {draft.program}
              </span>
            ) : null}
          </label>
        )}
        <fieldset id="permissions-rule-capabilities" className="flex min-h-0 flex-col gap-1">
          <legend id="permissions-rule-capabilities-legend" className="text-xs text-zinc-400">
            Block these permissions
          </legend>
          <div id="permissions-rule-capabilities-options" className="grid grid-cols-2 gap-x-3 gap-y-1">
            {choices.map((choice) => (
              <label
                id={`permissions-rule-capability-${slug(choice.id)}-label`}
                key={choice.id}
                className="flex items-center gap-1.5 truncate text-sm text-zinc-300"
                title={choice.label}
              >
                <input
                  id={`permissions-rule-capability-${slug(choice.id)}`}
                  type="checkbox"
                  checked={draft.capabilities.includes(choice.id)}
                  onChange={() => toggleCapability(choice.id)}
                />
                {choice.label}
              </label>
            ))}
          </div>
        </fieldset>
        <div id="permissions-rule-form-actions" className="mt-auto flex items-center gap-2">
          <Button id="permissions-rule-save" type="submit" variant="primary" size="sm" disabled={!canSave || busy}>
            {saved ? "Save" : "Create"}
          </Button>
          {saved ? (
            <Button
              id="permissions-rule-delete"
              variant={armed === "permissions-rule-delete" ? "destructive" : "outline"}
              size="sm"
              disabled={busy}
              onClick={() => confirm("permissions-rule-delete", () => onDelete(draft.id))}
            >
              {armed === "permissions-rule-delete" ? "Confirm" : "Delete"}
            </Button>
          ) : null}
        </div>
      </form>
    </div>
  );
}
