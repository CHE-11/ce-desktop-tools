import { useMemo, useState } from "react";
import { cn } from "../../../lib/cn";
import { TOOL_ICONS } from "../../../lib/tool-icons";
import { TOOLS, type ToolId } from "../../../lib/tools";
import { Button } from "../../Button";
import { Switch } from "../../Switch";

type ModuleId = Exclude<ToolId, "home">;

type ModuleGroup = {
  id: string;
  label: string;
  modules: readonly ModuleId[];
};

const MODULE_GROUPS: readonly ModuleGroup[] = [
  {
    id: "typing",
    label: "Typing",
    modules: ["expansion", "misspell", "date", "ascii", "app-shortcuts", "calculator"],
  },
  {
    id: "clipboard",
    label: "Clipboard",
    modules: ["clipboard", "clip-cleaner", "megaclip", "pantherbar"],
  },
  {
    id: "files",
    label: "Files & folders",
    modules: ["deep-search", "file-tools", "rename", "folder-rules", "file-associations", "add-to-desktop", "symlink-creator"],
  },
  {
    id: "system",
    label: "System",
    modules: ["launcher", "terminal", "processes", "sound-mixer", "startup-apps", "system-optimizer", "shell-menu-view", "shellex-view", "env-editor", "permissions", "storage", "recycle-bin", "bleachbit"],
  },
  {
    id: "network",
    label: "Network",
    modules: ["network-explorer", "network-firewall", "network-devices"],
  },
  {
    id: "screen",
    label: "Screen & capture",
    modules: ["always-on-top", "screen-dimmer", "screen-ruler", "color-picker", "record", "steps-recorder", "present"],
  },
  {
    id: "ai",
    label: "AI",
    modules: ["ai-usage"],
  },
];

const NESTED_UNDER_EXPANSION = new Set<ModuleId>(["misspell", "date", "ascii"]);
const TOOL_BY_ID = new Map(TOOLS.map((entry) => [entry.id, entry]));
const LISTED = new Set<ModuleId>(MODULE_GROUPS.flatMap((group) => group.modules));

function moduleGroups(): ModuleGroup[] {
  const other = TOOLS.flatMap((entry) => (entry.id !== "home" && !LISTED.has(entry.id) ? [entry.id] : []));
  if (other.length === 0) {
    return [...MODULE_GROUPS];
  }
  return [...MODULE_GROUPS, { id: "other", label: "Other", modules: other }];
}

type ModulesSettingsTabProps = {
  busy: boolean;
  hiddenModules: readonly string[];
  onHiddenModulesChange: (hiddenModules: string[]) => void;
  onSubmit: () => void;
};

export function ModulesSettingsTab({ busy, hiddenModules, onHiddenModulesChange, onSubmit }: ModulesSettingsTabProps) {
  const [query, setQuery] = useState("");
  const hidden = useMemo(() => new Set(hiddenModules), [hiddenModules]);
  const groups = useMemo(() => moduleGroups(), []);
  const knownIds = useMemo(() => groups.flatMap((group) => group.modules), [groups]);
  const needle = query.trim().toLowerCase();
  const visibleGroups = groups
    .map((group) => ({
      ...group,
      modules: group.modules.filter((id) => {
        if (!needle) {
          return true;
        }
        const label = TOOL_BY_ID.get(id)?.label ?? id;
        return `${label} ${id}`.toLowerCase().includes(needle);
      }),
    }))
    .filter((group) => group.modules.length > 0);
  const shown = knownIds.filter((id) => !hidden.has(id)).length;
  const allShown = knownIds.every((id) => !hidden.has(id));
  const allHidden = knownIds.length > 0 && knownIds.every((id) => hidden.has(id));

  const showModules = (ids: readonly string[]) => {
    const drop = new Set(ids);
    onHiddenModulesChange(hiddenModules.filter((id) => !drop.has(id)));
  };

  const hideModules = (ids: readonly string[]) => {
    const next = [...hiddenModules];
    for (const id of ids) {
      if (!hidden.has(id)) {
        next.push(id);
      }
    }
    onHiddenModulesChange(next);
  };

  return (
    <form
      id="settings-panel-modules"
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <p id="modules-settings-intro" className="text-sm leading-5 text-zinc-400">
        Choose which modules appear in the sidebar. On shows the module there. Common misspells, Date expander, and ASCII codes stay under Text Expansion. Hidden modules stay on the Home page. The sidebar updates as you toggle. Save keeps the choice.
      </p>

      <div id="modules-settings-toolbar" className="flex flex-wrap items-center gap-2">
        <input
          id="modules-settings-search"
          type="search"
          value={query}
          disabled={busy}
          placeholder="Search modules"
          aria-label="Search modules"
          onChange={(event) => setQuery(event.target.value)}
          className="h-8 min-w-0 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2.5 text-sm text-zinc-100 placeholder:text-zinc-500 disabled:opacity-50"
        />
        <Button id="modules-settings-show-all" variant="outline" size="sm" disabled={busy || allShown} onClick={() => showModules(knownIds)}>
          <span id="modules-settings-show-all-label">Show all</span>
        </Button>
        <Button id="modules-settings-hide-all" variant="outline" size="sm" disabled={busy || allHidden} onClick={() => hideModules(knownIds)}>
          <span id="modules-settings-hide-all-label">Hide all</span>
        </Button>
      </div>

      <p id="modules-settings-count" className="text-xs text-zinc-500">
        {shown} of {knownIds.length} shown in the sidebar
      </p>

      {visibleGroups.length === 0 ? (
        <p id="modules-settings-empty" className="text-sm text-zinc-400">
          No modules match that search.
        </p>
      ) : (
        <div id="modules-settings-groups" className="flex flex-col gap-4">
          {visibleGroups.map((group) => (
            <section id={`modules-settings-group-${group.id}`} key={group.id}>
              <h3 id={`modules-settings-group-${group.id}-heading`} className="mb-1 text-[11px] font-semibold tracking-wide text-zinc-400 uppercase">
                {group.label}
              </h3>
              <div id={`modules-settings-group-${group.id}-rows`} className="flex flex-col">
                {group.modules.map((id) => {
                  const entry = TOOL_BY_ID.get(id);
                  const label = entry?.label ?? id;
                  const Icon = TOOL_ICONS[id];
                  const visible = !hidden.has(id);
                  const nested = NESTED_UNDER_EXPANSION.has(id);
                  return (
                    <div
                      id={`modules-settings-row-${id}`}
                      key={id}
                      className={cn(
                        "flex items-center gap-2 rounded-md py-1 pr-1 hover:bg-zinc-950/80",
                        nested ? "pl-7" : "pl-1",
                      )}
                    >
                      <Icon id={`modules-settings-icon-${id}`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
                      <label id={`modules-settings-name-${id}`} htmlFor={`modules-settings-toggle-${id}`} className="min-w-0 flex-1 truncate text-sm text-zinc-200">
                        {label}
                      </label>
                      <Switch
                        id={`modules-settings-toggle-${id}`}
                        checked={visible}
                        disabled={busy}
                        label={`Show ${label} in the sidebar`}
                        onChange={(checked) => (checked ? showModules([id]) : hideModules([id]))}
                      />
                    </div>
                  );
                })}
              </div>
            </section>
          ))}
        </div>
      )}
    </form>
  );
}
