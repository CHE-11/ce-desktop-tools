import { Plus, X } from "lucide-react";
import { useEffect, useState, type KeyboardEvent } from "react";
import type { RuleProblem } from "../../../../../types/storage";
import { cn } from "../../../lib/cn";
import { storageCheckRules } from "../../../lib/storage-client";
import { Button } from "../../Button";
import { countRules } from "./storage-format";

const EXAMPLES: { rule: string; what: string }[] = [
  { rule: "node_modules/", what: "Every folder with this name" },
  { rule: "*.iso", what: "Every file of this type" },
  { rule: "C:\\Games\\", what: "One folder. Rules that name a drive only apply to that drive" },
  { rule: "%USERPROFILE%\\OneDrive\\", what: "A folder found through a Windows variable" },
  { rule: "Users/*/AppData/Local/Temp/", what: "* stands for one folder name" },
  { rule: "**/cache/", what: "** stands for any number of folders" },
  { rule: "!keep.iso", what: "! brings back something an earlier rule left out" },
];

/** Remount with `key={saved}` so the draft starts from rules saved elsewhere. */
type ExcludeRulesProps = {
  saved: string;
  saving: boolean;
  scanning: boolean;
  onSave: (rules: string, rescan: boolean) => Promise<boolean>;
  onClose: () => void;
};

export function ExcludeRules({ saved, saving, scanning, onSave, onClose }: ExcludeRulesProps) {
  const [draft, setDraft] = useState(saved);
  const [problems, setProblems] = useState<RuleProblem[]>([]);
  const dirty = draft !== saved;

  useEffect(() => {
    let live = true;
    const timer = window.setTimeout(() => {
      storageCheckRules(draft)
        .then((found) => {
          if (live) {
            setProblems(found);
          }
        })
        .catch(() => {});
    }, 250);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [draft]);

  function add(rule: string) {
    const lines = draft.split("\n").map((line) => line.trim());
    if (lines.includes(rule)) {
      return;
    }
    setDraft(draft.trim() ? `${draft.replace(/\n+$/, "")}\n${rule}` : rule);
  }

  async function save(rescan: boolean) {
    await onSave(draft, rescan);
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (dirty && !saving) {
        void save(false);
      }
    }
  }

  const count = countRules(draft);

  return (
    <section id="storage-exclude" aria-label="Exclude rules" className="flex flex-col gap-3 rounded-md border border-zinc-800 bg-zinc-900/60 p-3">
      <div id="storage-exclude-heading" className="flex items-start gap-3">
        <div id="storage-exclude-heading-text" className="min-w-0 flex-1">
          <h2 id="storage-exclude-title" className="text-sm font-medium text-zinc-100">
            Exclude rules
          </h2>
          <p id="storage-exclude-summary" className="mt-0.5 text-xs text-zinc-400">
            Written like a .gitignore, one rule per line. Scans skip what the rules match, so it stays out of every
            view, including duplicates and developer junk. Paths without a drive start at the drive being scanned. A
            trailing \ or / matches folders only. Letter case does not matter, and lines starting with # are notes.
          </p>
        </div>
        <button
          id="storage-exclude-close"
          type="button"
          aria-label="Close exclude rules"
          onClick={onClose}
          className="rounded p-0.5 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
        >
          <X id="storage-exclude-close-icon" className="size-4" aria-hidden="true" />
        </button>
      </div>
      <div id="storage-exclude-body" className="flex flex-wrap gap-3">
        <div id="storage-exclude-editor" className="flex min-w-72 flex-1 flex-col gap-1.5">
          <label id="storage-exclude-text-label" htmlFor="storage-exclude-text" className="sr-only">
            Rules
          </label>
          <textarea
            id="storage-exclude-text"
            value={draft}
            spellCheck={false}
            rows={8}
            placeholder={"# Leave these out of scans\nnode_modules/\n*.iso\nD:\\Backups\\"}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={onKeyDown}
            className={cn(
              "min-h-32 resize-y rounded-md border bg-zinc-950 px-2.5 py-2 font-mono text-xs leading-5 text-zinc-100",
              problems.length > 0 ? "border-amber-700" : "border-zinc-700",
            )}
          />
          {problems.length > 0 ? (
            <ul id="storage-exclude-problems" className="flex flex-col gap-0.5 text-xs text-amber-400">
              {problems.map((problem, index) => (
                <li id={`storage-exclude-problem-${index}`} key={`${problem.line}-${index}`}>
                  {problem.line > 0 ? `Line ${problem.line}` : "Rules"}
                  {problem.text ? (
                    <code id={`storage-exclude-problem-${index}-text`} className="mx-1 rounded bg-zinc-800 px-1 text-zinc-200">
                      {problem.text}
                    </code>
                  ) : null}
                  {problem.message} It is ignored.
                </li>
              ))}
            </ul>
          ) : null}
          <div id="storage-exclude-actions" className="flex flex-wrap items-center gap-2">
            <Button id="storage-exclude-save" variant="primary" size="sm" disabled={!dirty || saving} onClick={() => void save(false)}>
              {saving ? "Saving" : "Save"}
            </Button>
            <Button
              id="storage-exclude-save-scan"
              variant="outline"
              size="sm"
              disabled={saving || scanning}
              onClick={() => void save(true)}
            >
              {dirty ? "Save and scan again" : "Scan again with these rules"}
            </Button>
            {dirty ? (
              <Button id="storage-exclude-revert" variant="ghost" size="sm" onClick={() => setDraft(saved)}>
                Undo changes
              </Button>
            ) : null}
            <span id="storage-exclude-count" className="ml-auto text-xs text-zinc-500">
              {count === 1 ? "1 rule" : `${count} rules`}
              {dirty ? " · not saved" : ""}
            </span>
          </div>
        </div>
        <div id="storage-exclude-examples" className="flex w-80 shrink-0 flex-col gap-1">
          <h3 id="storage-exclude-examples-title" className="text-xs font-medium text-zinc-300">
            Examples
          </h3>
          <ul id="storage-exclude-examples-list" className="flex flex-col gap-1">
            {EXAMPLES.map((example, index) => (
              <li id={`storage-exclude-example-${index}`} key={example.rule} className="flex items-start gap-1.5 text-xs">
                <button
                  id={`storage-exclude-example-${index}-add`}
                  type="button"
                  title={`Add ${example.rule}`}
                  onClick={() => add(example.rule)}
                  className="mt-0.5 rounded p-0.5 text-zinc-400 hover:bg-zinc-800 hover:text-sky-300"
                >
                  <Plus id={`storage-exclude-example-${index}-icon`} className="size-3" aria-hidden="true" />
                </button>
                <span id={`storage-exclude-example-${index}-text`} className="min-w-0">
                  <code id={`storage-exclude-example-${index}-rule`} className="rounded bg-zinc-800 px-1 text-zinc-100">
                    {example.rule}
                  </code>{" "}
                  <span id={`storage-exclude-example-${index}-what`} className="text-zinc-500">
                    {example.what}
                  </span>
                </span>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}
