import { ChevronRight, FolderOpen } from "lucide-react";
import { useState, type ReactNode } from "react";
import type {
  AiToolId,
  AiUsageSnapshot,
  ModelUsage,
  ProjectUsage,
  SourceState,
  TokenCounts,
  ToolUsage,
} from "../../../../../types/ai-usage";
import { cn } from "../../../lib/cn";
import { Button } from "../../Button";
import {
  cacheHitRate,
  formatAgo,
  formatCost,
  formatPercent,
  formatTokens,
  slug,
  toolColor,
  toolLabel,
} from "./ai-usage-format";
import { SessionsTable } from "./SessionsTable";

type Tab = "tools" | "models" | "projects" | "sessions";

const TABS: { id: Tab; label: string }[] = [
  { id: "tools", label: "Tools" },
  { id: "models", label: "Models" },
  { id: "projects", label: "Projects" },
  { id: "sessions", label: "Sessions" },
];

const SOURCE_LABELS: Record<SourceState, { label: string; className: string }> = {
  ok: { label: "Tracking", className: "text-emerald-300" },
  noData: { label: "No usage yet", className: "text-zinc-400" },
  notInstalled: { label: "Not found", className: "text-zinc-500" },
  error: { label: "Problem", className: "text-red-300" },
};

type UsageBreakdownProps = {
  snapshot: AiUsageSnapshot;
  now: number;
  onOpenFolder: (tool: AiToolId) => void;
};

export function UsageBreakdown({ snapshot, now, onOpenFolder }: UsageBreakdownProps) {
  const [tab, setTab] = useState<Tab>("tools");
  const counts: Record<Tab, number> = {
    tools: snapshot.tools.length,
    models: snapshot.models.length,
    projects: snapshot.projects.length,
    sessions: snapshot.sessions.length,
  };

  return (
    <section id="ai-usage-breakdown" className="flex flex-col rounded-lg border border-zinc-800 bg-zinc-900/40">
      <div id="ai-usage-tabs" role="tablist" aria-label="Breakdown" className="flex gap-1 border-b border-zinc-800 px-3">
        {TABS.map((entry) => {
          const selected = tab === entry.id;
          return (
            <button
              id={`ai-usage-tab-${entry.id}`}
              key={entry.id}
              type="button"
              role="tab"
              aria-selected={selected}
              aria-controls={`ai-usage-panel-${entry.id}`}
              onClick={() => setTab(entry.id)}
              className={cn(
                "-mb-px flex items-center gap-1.5 border-b-2 px-2 py-2 text-sm",
                selected ? "border-sky-500 text-zinc-100" : "border-transparent text-zinc-400 hover:text-zinc-200",
              )}
            >
              <span id={`ai-usage-tab-${entry.id}-label`}>{entry.label}</span>
              <span id={`ai-usage-tab-${entry.id}-count`} className="text-xs text-zinc-500 tabular-nums">
                {counts[entry.id]}
              </span>
            </button>
          );
        })}
      </div>
      <div id={`ai-usage-panel-${tab}`} role="tabpanel" className="p-3">
        {tab === "tools" ? <ToolList tools={snapshot.tools} now={now} onOpenFolder={onOpenFolder} /> : null}
        {tab === "models" ? <ModelList models={snapshot.models} now={now} /> : null}
        {tab === "projects" ? <ProjectList projects={snapshot.projects} now={now} /> : null}
        {tab === "sessions" ? <SessionsTable sessions={snapshot.sessions} now={now} /> : null}
      </div>
    </section>
  );
}

function useExpanded() {
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const toggle = (key: string) =>
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }
      return next;
    });
  return [expanded, toggle] as const;
}

type RowProps = {
  id: string;
  open: boolean;
  onToggle: () => void;
  name: ReactNode;
  share: number;
  color: string;
  tokens: number;
  cost: string;
  extra: string;
  last: string;
  children: ReactNode;
};

/** One expandable row: name, share bar, tokens, cost, a third column, and last activity. */
function Row({ id, open, onToggle, name, share, color, tokens, cost, extra, last, children }: RowProps) {
  return (
    <li id={id} className="flex flex-col">
      <button
        id={`${id}-toggle`}
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className="grid grid-cols-[minmax(0,1fr)_6rem_5rem_6rem_6rem] items-center gap-3 rounded-md px-1 py-1.5 text-left text-xs hover:bg-zinc-800/50"
      >
        <span id={`${id}-name`} className="flex min-w-0 items-center gap-2">
          <ChevronRight
            id={`${id}-chevron`}
            className={cn("size-3.5 shrink-0 text-zinc-500 transition-transform", open && "rotate-90")}
            aria-hidden="true"
          />
          {name}
        </span>
        <span id={`${id}-share`} className="flex items-center gap-2">
          <span id={`${id}-share-track`} className="h-1.5 flex-1 overflow-hidden rounded-full bg-zinc-800">
            <span
              id={`${id}-share-fill`}
              className="block h-full rounded-full"
              style={{ width: `${Math.max(share, share > 0 ? 2 : 0)}%`, backgroundColor: color }}
            />
          </span>
          <span id={`${id}-tokens`} className="w-10 text-right text-zinc-200 tabular-nums">
            {formatTokens(tokens)}
          </span>
        </span>
        <span id={`${id}-cost`} className="text-right text-zinc-300 tabular-nums">
          {cost}
        </span>
        <span id={`${id}-extra`} className="truncate text-right text-zinc-400 tabular-nums">
          {extra}
        </span>
        <span id={`${id}-last`} className="text-right text-zinc-500 tabular-nums">
          {last}
        </span>
      </button>
      {open ? (
        <div id={`${id}-details`} className="mb-2 ml-6 flex flex-col gap-2 rounded-md bg-zinc-950/60 p-2">
          {children}
        </div>
      ) : null}
    </li>
  );
}

function ListHeader({ id, extra }: { id: string; extra: string }) {
  return (
    <div
      id={id}
      className="grid grid-cols-[minmax(0,1fr)_6rem_5rem_6rem_6rem] gap-3 px-1 pb-1 text-[11px] text-zinc-500"
    >
      <span id={`${id}-name`} className="pl-5">
        Name
      </span>
      <span id={`${id}-tokens`} className="text-right">
        Tokens
      </span>
      <span id={`${id}-cost`} className="text-right">
        Cost
      </span>
      <span id={`${id}-extra`} className="text-right">
        {extra}
      </span>
      <span id={`${id}-last`} className="text-right">
        Last active
      </span>
    </div>
  );
}

function TokenDetails({ id, tokens }: { id: string; tokens: TokenCounts }) {
  const hit = cacheHitRate(tokens.input, tokens.cacheRead);
  const cells = [
    { key: "input", label: "Input", value: formatTokens(tokens.input) },
    { key: "output", label: "Output", value: formatTokens(tokens.output) },
    { key: "cache-read", label: "Cache read", value: formatTokens(tokens.cacheRead) },
    { key: "cache-write", label: "Cache write", value: formatTokens(tokens.cacheWrite) },
    { key: "reasoning", label: "Reasoning", value: formatTokens(tokens.reasoning) },
    { key: "hit-rate", label: "Cache hit rate", value: hit == null ? "—" : formatPercent(hit) },
  ];
  return (
    <dl id={id} className="grid grid-cols-3 gap-x-4 gap-y-1 text-xs md:grid-cols-6">
      {cells.map((cell) => (
        <div id={`${id}-${cell.key}`} key={cell.key} className="flex flex-col">
          <dt id={`${id}-${cell.key}-label`} className="text-zinc-500">
            {cell.label}
          </dt>
          <dd id={`${id}-${cell.key}-value`} className="text-zinc-200 tabular-nums">
            {cell.value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function ToolDot({ id, tool }: { id: string; tool: AiToolId }) {
  return (
    <span
      id={id}
      className="size-2 shrink-0 rounded-full"
      style={{ backgroundColor: toolColor(tool) }}
      title={toolLabel(tool)}
      aria-hidden="true"
    />
  );
}

function costLabel(cost: number, unpriced: boolean) {
  return cost > 0 || !unpriced ? formatCost(cost) : "—";
}

function ToolList({
  tools,
  now,
  onOpenFolder,
}: {
  tools: ToolUsage[];
  now: number;
  onOpenFolder: (tool: AiToolId) => void;
}) {
  const [expanded, toggle] = useExpanded();
  const max = Math.max(...tools.map((tool) => tool.tokens.total), 1);
  const ordered = [...tools].sort((a, b) => b.tokens.total - a.tokens.total);
  if (ordered.length === 0) {
    return <Empty id="ai-usage-tools-empty" text="Every tool is hidden. Show tools in this module's settings." />;
  }
  return (
    <div id="ai-usage-tools">
      <ListHeader id="ai-usage-tools-head" extra="Sessions" />
      <ul id="ai-usage-tools-list" className="flex flex-col">
        {ordered.map((tool) => {
          const id = `ai-usage-tool-${tool.tool}`;
          const source = SOURCE_LABELS[tool.status.state];
          return (
            <Row
              key={tool.tool}
              id={id}
              open={expanded.has(tool.tool)}
              onToggle={() => toggle(tool.tool)}
              name={
                <>
                  <ToolDot id={`${id}-dot`} tool={tool.tool} />
                  <span id={`${id}-label`} className="truncate text-zinc-100">
                    {tool.label}
                  </span>
                  <span id={`${id}-source`} className={cn("shrink-0 text-[11px]", source.className)}>
                    {source.label}
                  </span>
                </>
              }
              share={(tool.tokens.total / max) * 100}
              color={toolColor(tool.tool)}
              tokens={tool.tokens.total}
              cost={costLabel(tool.cost, tool.unpricedTokens > 0)}
              extra={tool.sessions > 0 ? tool.sessions.toLocaleString() : tool.requests > 0 ? `${tool.requests} req` : "—"}
              last={formatAgo(tool.lastActive, now)}
            >
              <TokenDetails id={`${id}-tokens-detail`} tokens={tool.tokens} />
              {tool.unpricedTokens > 0 ? (
                <p id={`${id}-unpriced`} className="text-xs text-zinc-500">
                  {formatTokens(tool.unpricedTokens)} tokens are from models without a known price and aren&apos;t in the
                  cost.
                </p>
              ) : null}
              <div id={`${id}-source-row`} className="flex flex-wrap items-center gap-2 text-xs text-zinc-400">
                {tool.status.message ? <span id={`${id}-message`}>{tool.status.message}</span> : null}
                {tool.status.dataPath ? (
                  <span id={`${id}-path`} className="truncate font-mono text-[11px] text-zinc-500" title={tool.status.dataPath}>
                    {tool.status.dataPath}
                  </span>
                ) : null}
                {tool.status.files > 0 ? (
                  <span id={`${id}-files`} className="text-zinc-500">
                    {tool.status.files.toLocaleString()} file{tool.status.files === 1 ? "" : "s"}
                  </span>
                ) : null}
                {tool.status.state !== "notInstalled" ? (
                  <Button id={`${id}-open`} variant="ghost" size="xs" className="ml-auto" onClick={() => onOpenFolder(tool.tool)}>
                    <FolderOpen id={`${id}-open-icon`} className="size-3.5" aria-hidden="true" />
                    Open folder
                  </Button>
                ) : null}
              </div>
            </Row>
          );
        })}
      </ul>
    </div>
  );
}

function ModelList({ models, now }: { models: ModelUsage[]; now: number }) {
  const [expanded, toggle] = useExpanded();
  if (models.length === 0) {
    return <Empty id="ai-usage-models-empty" text="No model usage in this range." />;
  }
  const max = Math.max(...models.map((model) => model.tokens.total), 1);
  return (
    <div id="ai-usage-models">
      <ListHeader id="ai-usage-models-head" extra="Requests" />
      <ul id="ai-usage-models-list" className="flex flex-col">
        {models.map((model) => {
          const id = `ai-usage-model-${slug(model.model)}`;
          return (
            <Row
              key={model.model}
              id={id}
              open={expanded.has(model.model)}
              onToggle={() => toggle(model.model)}
              name={
                <>
                  <span id={`${id}-tools`} className="flex shrink-0 gap-0.5">
                    {model.tools.map((tool) => (
                      <ToolDot key={tool} id={`${id}-tool-${tool}`} tool={tool} />
                    ))}
                  </span>
                  <span id={`${id}-label`} className="truncate text-zinc-100" title={model.model}>
                    {model.model}
                  </span>
                </>
              }
              share={(model.tokens.total / max) * 100}
              color={toolColor(model.tools[0] ?? "claude")}
              tokens={model.tokens.total}
              cost={costLabel(model.cost, !model.priced)}
              extra={model.requests.toLocaleString()}
              last={formatAgo(model.lastActive, now)}
            >
              <TokenDetails id={`${id}-tokens-detail`} tokens={model.tokens} />
              <p id={`${id}-used-by`} className="text-xs text-zinc-400">
                Used by {model.tools.map(toolLabel).join(", ")}.
                {model.priced ? "" : " This model has no known price, so its cost is left out."}
              </p>
            </Row>
          );
        })}
      </ul>
    </div>
  );
}

function ProjectList({ projects, now }: { projects: ProjectUsage[]; now: number }) {
  const [expanded, toggle] = useExpanded();
  if (projects.length === 0) {
    return <Empty id="ai-usage-projects-empty" text="No project folders recorded in this range." />;
  }
  const max = Math.max(...projects.map((project) => project.tokens.total), 1);
  return (
    <div id="ai-usage-projects">
      <ListHeader id="ai-usage-projects-head" extra="Sessions" />
      <ul id="ai-usage-projects-list" className="flex flex-col">
        {projects.map((project) => {
          const id = `ai-usage-project-${slug(project.path)}`;
          return (
            <Row
              key={project.path}
              id={id}
              open={expanded.has(project.path)}
              onToggle={() => toggle(project.path)}
              name={
                <>
                  <span id={`${id}-tools`} className="flex shrink-0 gap-0.5">
                    {project.tools.map((tool) => (
                      <ToolDot key={tool} id={`${id}-tool-${tool}`} tool={tool} />
                    ))}
                  </span>
                  <span id={`${id}-label`} className="truncate text-zinc-100" title={project.path}>
                    {project.project || project.path}
                  </span>
                </>
              }
              share={(project.tokens.total / max) * 100}
              color="#38bdf8"
              tokens={project.tokens.total}
              cost={formatCost(project.cost)}
              extra={project.sessions.toLocaleString()}
              last={formatAgo(project.lastActive, now)}
            >
              <TokenDetails id={`${id}-tokens-detail`} tokens={project.tokens} />
              <p id={`${id}-path`} className="truncate font-mono text-[11px] text-zinc-500" title={project.path}>
                {project.path}
              </p>
            </Row>
          );
        })}
      </ul>
    </div>
  );
}

function Empty({ id, text }: { id: string; text: string }) {
  return (
    <p id={id} className="py-6 text-center text-sm text-zinc-500">
      {text}
    </p>
  );
}
