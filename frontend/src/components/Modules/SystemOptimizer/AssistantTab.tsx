import { useEffect, useRef, useState } from "react";
import type { ChatTurn, OpenAiModel, PendingScript, SystemSnapshot } from "../../../../../types/system-optimizer";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import {
  systemOptimizerChat,
  systemOptimizerChatRunScript,
  systemOptimizerChatStopScript,
  systemOptimizerOpenAiKeyClear,
  systemOptimizerOpenAiKeySave,
  systemOptimizerOpenAiKeyStatus,
  systemOptimizerOpenAiModels,
} from "../../../lib/system-optimizer-client";
import { Button } from "../../Button";
import { formatBytes, formatCount, formatPercent, formatUptime } from "./system-optimizer-format";

type AssistantTabProps = {
  snapshot: SystemSnapshot | null;
};

type VisibleMessage = {
  id: string;
  role: "user" | "assistant" | "tool";
  content: string;
};

function snapshotSummary(snapshot: SystemSnapshot | null) {
  if (!snapshot) {
    return undefined;
  }
  const findings = snapshot.findings
    .slice(0, 12)
    .map((finding) => `${finding.severity}: ${finding.title} — ${finding.detail}`)
    .join("\n");
  return [
    `${snapshot.windows.productName} ${snapshot.windows.displayVersion} build ${snapshot.windows.currentBuild}.${snapshot.windows.ubr}`,
    `Uptime ${formatUptime(snapshot.windows.uptimeSeconds)}, admin ${snapshot.isAdmin ? "yes" : "no"}`,
    `Memory available ${formatBytes(snapshot.memory.availableBytes)} of ${formatBytes(snapshot.memory.installedBytes)}, commit ${formatPercent(snapshot.memory.commitPercent)}`,
    `Processes ${formatCount(snapshot.processes.liveProcesses)}, handles ${formatCount(snapshot.memory.handleCount)}`,
    snapshot.leaks.poolOk
      ? `Zombies ${formatCount(snapshot.leaks.zombies)}, process objects ${formatCount(snapshot.leaks.procObjects)}`
      : snapshot.leaks.poolError,
    findings,
  ]
    .filter(Boolean)
    .join("\n")
    .slice(0, 4000);
}

function clipOutput(text: string) {
  return text.length > 32 * 1024 ? `${text.slice(0, 32 * 1024)}…` : text;
}

function modelOptionId(id: string) {
  return `system-optimizer-assistant-model-${id.replace(/[^a-zA-Z0-9]+/g, "-")}`;
}

export function AssistantTab({ snapshot }: AssistantTabProps) {
  const [saved, setSaved] = useState(false);
  const [keyInput, setKeyInput] = useState("");
  const [keyNote, setKeyNote] = useState("");
  const [draft, setDraft] = useState("");
  const [visible, setVisible] = useState<VisibleMessage[]>([]);
  const [history, setHistory] = useState<ChatTurn[]>([]);
  const [pending, setPending] = useState<PendingScript | null>(null);
  const [scriptText, setScriptText] = useState("");
  const [commandOutput, setCommandOutput] = useState("");
  const [busy, setBusy] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const [models, setModels] = useState<OpenAiModel[]>([]);
  const [model, setModel] = useState("");
  const [modelsBusy, setModelsBusy] = useState(false);
  const nextId = useRef(1);

  const loadModels = async () => {
    setModelsBusy(true);
    try {
      const next = await systemOptimizerOpenAiModels();
      setModels(next);
      setModel((current) => (next.some((entry) => entry.id === current) ? current : (next[0]?.id ?? "")));
    } catch (reason) {
      setModels([]);
      setModel("");
      setError(messageOf(reason));
    } finally {
      setModelsBusy(false);
    }
  };

  useEffect(() => {
    void systemOptimizerOpenAiKeyStatus()
      .then((status) => {
        setSaved(status.saved);
        if (status.saved) {
          void loadModels();
        }
      })
      .catch((reason) => setError(messageOf(reason)));
  }, []);

  const pushVisible = (role: VisibleMessage["role"], content: string) => {
    const id = `system-optimizer-assistant-msg-${nextId.current}`;
    nextId.current += 1;
    setVisible((current) => [...current, { id, role, content }]);
  };

  const ask = async (messages: ChatTurn[], shown?: VisibleMessage["role"], shownText?: string) => {
    setBusy(true);
    setError("");
    if (shown && shownText) {
      pushVisible(shown, shownText);
    }
    try {
      const reply = await systemOptimizerChat({
        messages,
        snapshotSummary: snapshotSummary(snapshot),
        model,
      });
      const nextHistory = [...messages, reply.assistant].slice(-40);
      setHistory(nextHistory);
      if (reply.text.trim()) {
        pushVisible("assistant", reply.text);
      }
      if (reply.pending) {
        setPending(reply.pending);
        setScriptText(reply.pending.script);
        setCommandOutput("");
        if (!reply.text.trim()) {
          pushVisible("assistant", reply.pending.reason);
        }
      } else {
        setPending(null);
      }
    } catch (reason) {
      setError(messageOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const send = () => {
    const text = draft.trim();
    if (!text || busy || running || pending || !saved || !model) {
      return;
    }
    setDraft("");
    const messages = [...history, { role: "user" as const, content: text }];
    setHistory(messages);
    void ask(messages, "user", text);
  };

  const continueWith = (content: string, label: string) => {
    if (!pending) {
      return;
    }
    const lastAssistant = [...history].reverse().find((turn) => turn.role === "assistant");
    const calls = lastAssistant?.toolCalls?.length
      ? lastAssistant.toolCalls
      : [{ id: pending.id, name: "propose_powershell", arguments: "" }];
    const toolTurns: ChatTurn[] = calls.map((call) => ({
      role: "tool",
      content: call.id === pending.id ? clipOutput(content) : "skipped",
      toolCallId: call.id,
    }));
    const messages = [...history, ...toolTurns];
    setHistory(messages);
    setPending(null);
    pushVisible("tool", label);
    void ask(messages);
  };

  const saveKey = async () => {
    setError("");
    try {
      const status = await systemOptimizerOpenAiKeySave(keyInput);
      setSaved(status.saved);
      setKeyInput("");
      setKeyNote(status.saved ? "OpenAI key saved" : "");
      if (status.saved) {
        await loadModels();
      }
    } catch (reason) {
      setError(messageOf(reason));
    }
  };

  const removeKey = async () => {
    setError("");
    try {
      const status = await systemOptimizerOpenAiKeyClear();
      setSaved(status.saved);
      setKeyInput("");
      setKeyNote("");
      setModels([]);
      setModel("");
    } catch (reason) {
      setError(messageOf(reason));
    }
  };

  const runScript = async () => {
    if (!pending || running) {
      return;
    }
    setRunning(true);
    setError("");
    setCommandOutput("");
    try {
      const result = await systemOptimizerChatRunScript(scriptText);
      setCommandOutput(result.output);
      setRunning(false);
      continueWith(`ran\n${result.output}`, result.output || "The script finished.");
    } catch (reason) {
      setRunning(false);
      setError(messageOf(reason));
    }
  };

  const skipScript = () => {
    if (!pending || running) {
      return;
    }
    continueWith("skipped", "Skipped the proposed script.");
  };

  return (
    <div id="system-optimizer-assistant" className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden">
      <section id="system-optimizer-assistant-key" className="rounded-md border border-zinc-800 bg-zinc-900/50 p-3">
        <h2 id="system-optimizer-assistant-key-title" className="text-sm font-medium text-zinc-100">
          OpenAI key
        </h2>
        <p id="system-optimizer-assistant-key-help" className="mt-1 text-xs text-zinc-400">
          The key is stored in Windows Credential Manager and is not shown again after it is saved.
        </p>
        {saved ? (
          <p id="system-optimizer-assistant-key-saved" className="mt-2 text-sm text-emerald-400">
            {keyNote || "OpenAI key saved"}
          </p>
        ) : null}
        <div id="system-optimizer-assistant-key-row" className="mt-2 flex flex-wrap items-center gap-2">
          <input
            id="system-optimizer-assistant-key-input"
            type="password"
            autoComplete="off"
            value={keyInput}
            onChange={(event) => setKeyInput(event.target.value)}
            placeholder={saved ? "Replace the saved key" : "OpenAI API key"}
            className="h-8 min-w-56 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100"
          />
          {saved ? (
            <Button id="system-optimizer-assistant-key-replace" size="sm" disabled={!keyInput.trim()} onClick={() => void saveKey()}>
              Replace
            </Button>
          ) : (
            <Button id="system-optimizer-assistant-key-save" size="sm" variant="primary" disabled={!keyInput.trim()} onClick={() => void saveKey()}>
              Save
            </Button>
          )}
          {saved ? (
            <Button id="system-optimizer-assistant-key-remove" size="sm" variant="outline" onClick={() => void removeKey()}>
              Remove
            </Button>
          ) : null}
        </div>
        {saved ? (
          <div id="system-optimizer-assistant-model-row" className="mt-2 flex flex-wrap items-center gap-2">
            <label id="system-optimizer-assistant-model-label" htmlFor="system-optimizer-assistant-model" className="text-xs text-zinc-400">
              Model
            </label>
            <select
              id="system-optimizer-assistant-model"
              value={model}
              disabled={modelsBusy || models.length === 0 || busy || running}
              onChange={(event) => setModel(event.target.value)}
              className="h-8 min-w-56 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100"
            >
              {models.length === 0 ? (
                <option id="system-optimizer-assistant-model-empty" value="">
                  {modelsBusy ? "Loading models..." : "No models loaded"}
                </option>
              ) : null}
              {models.map((entry) => (
                <option id={modelOptionId(entry.id)} key={entry.id} value={entry.id}>
                  {entry.id}
                </option>
              ))}
            </select>
            <Button
              id="system-optimizer-assistant-model-refresh"
              size="sm"
              variant="outline"
              disabled={modelsBusy || busy || running}
              onClick={() => void loadModels()}
            >
              {modelsBusy ? "Loading..." : "Refresh models"}
            </Button>
          </div>
        ) : null}
      </section>

      {error ? (
        <p id="system-optimizer-assistant-error" className="text-sm text-red-300">
          {error}
        </p>
      ) : null}

      <div id="system-optimizer-assistant-messages" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto rounded-md border border-zinc-800 p-3">
        {visible.length === 0 ? (
          <p id="system-optimizer-assistant-empty" className="text-sm text-zinc-400">
            Ask about speed, leaks, startup load, or software on this computer. Proposed scripts appear for review before they run.
          </p>
        ) : null}
        {visible.map((message) => (
          <article
            id={message.id}
            key={message.id}
            className={cn(
              "rounded-md px-3 py-2 text-sm whitespace-pre-wrap",
              message.role === "user" && "ml-8 bg-sky-950/50 text-zinc-100",
              message.role === "assistant" && "mr-8 bg-zinc-800 text-zinc-100",
              message.role === "tool" && "bg-zinc-900 text-zinc-300",
            )}
          >
            <p id={`${message.id}-role`} className="mb-1 text-xs uppercase tracking-wide text-zinc-500">
              {message.role === "tool" ? "Script" : message.role}
            </p>
            <p id={`${message.id}-text`}>{message.content}</p>
          </article>
        ))}
        {busy ? (
          <p id="system-optimizer-assistant-thinking" className="text-sm text-zinc-400">
            Waiting for the assistant...
          </p>
        ) : null}
      </div>

      {pending ? (
        <section id="system-optimizer-assistant-review" className="rounded-md border border-amber-900/70 bg-amber-950/20 p-3">
          <h2 id="system-optimizer-assistant-review-title" className="text-sm font-medium text-zinc-100">
            Review script
          </h2>
          <p id="system-optimizer-assistant-review-reason" className="mt-1 text-sm text-zinc-300">
            {pending.reason}
          </p>
          <textarea
            id="system-optimizer-assistant-script"
            value={scriptText}
            onChange={(event) => setScriptText(event.target.value)}
            spellCheck={false}
            disabled={running}
            className="mt-2 h-40 w-full resize-y rounded-md border border-zinc-700 bg-zinc-950 p-2 font-mono text-xs text-zinc-100"
          />
          <div id="system-optimizer-assistant-review-actions" className="mt-2 flex flex-wrap gap-2">
            <Button
              id="system-optimizer-assistant-run"
              size="sm"
              variant="primary"
              disabled={running || busy || !scriptText.trim()}
              onClick={() => void runScript()}
            >
              Run
            </Button>
            <Button id="system-optimizer-assistant-skip" size="sm" variant="outline" disabled={running || busy} onClick={skipScript}>
              Skip
            </Button>
            <Button
              id="system-optimizer-assistant-stop"
              size="sm"
              variant="destructive"
              disabled={!running}
              onClick={() => void systemOptimizerChatStopScript().catch((reason) => setError(messageOf(reason)))}
            >
              Stop
            </Button>
          </div>
          {commandOutput ? (
            <pre id="system-optimizer-assistant-output" className="mt-2 max-h-40 overflow-auto rounded-md bg-zinc-950 p-2 font-mono text-xs text-zinc-300">
              {commandOutput}
            </pre>
          ) : null}
        </section>
      ) : null}

      <form
        id="system-optimizer-assistant-composer"
        className="flex items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea
          id="system-optimizer-assistant-input"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              send();
            }
          }}
          disabled={!saved || !model || busy || running || Boolean(pending)}
          placeholder={saved ? "Ask about this computer" : "Save an OpenAI key to start"}
          className="h-16 flex-1 resize-none rounded-md border border-zinc-700 bg-zinc-950 p-2 text-sm text-zinc-100"
        />
        <Button
          id="system-optimizer-assistant-send"
          type="submit"
          variant="primary"
          disabled={!saved || !model || busy || running || Boolean(pending) || !draft.trim()}
        >
          Send
        </Button>
      </form>
    </div>
  );
}
