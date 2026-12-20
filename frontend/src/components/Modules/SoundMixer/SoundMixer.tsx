import { Mic, RefreshCw, Speaker, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { SoundDevice, SoundFlow, SoundMixerState, SoundSession, SoundTargetKind } from "../../../../../types/sound-mixer";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import { processIcons } from "../../../lib/processes-client";
import {
  soundMixerSetDefault,
  soundMixerSetMute,
  soundMixerSetVolume,
  soundMixerState,
} from "../../../lib/sound-mixer-client";
import { Button } from "../../Button";
import { SETTING_RANGE } from "../../SettingRow";

const POLL_MS = 500;

type Patch = {
  volume?: number;
  muted?: boolean;
};

type SessionGroup = {
  id: string;
  name: string;
  sessions: SoundSession[];
};

function domId(value: string) {
  let hash = 2166136261;
  for (let index = 0; index < value.length; index += 1) {
    hash ^= value.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

function deviceKey(id: string) {
  return `device\n${id}`;
}

function sessionKey(deviceId: string, sessionId: string) {
  return `session\n${deviceId}\n${sessionId}`;
}

function groupsOf(sessions: SoundSession[]) {
  const groups: SessionGroup[] = [];
  for (const session of sessions) {
    const last = groups[groups.length - 1];
    if (last && last.id === session.deviceId) {
      last.sessions.push(session);
    } else {
      groups.push({ id: session.deviceId, name: session.deviceName, sessions: [session] });
    }
  }
  return groups;
}

function shown(patch: Patch | undefined, volume: number, muted: boolean) {
  return {
    volume: patch?.volume ?? volume,
    muted: patch?.muted ?? muted,
  };
}

export function SoundMixer() {
  const [state, setState] = useState<SoundMixerState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [patches, setPatches] = useState<Record<string, Patch>>({});
  const [icons, setIcons] = useState<Map<string, string>>(() => new Map());
  const [busyDefault, setBusyDefault] = useState<string | null>(null);
  const askedIcons = useRef(new Set<string>());
  const timers = useRef(new Map<string, number>());
  const holdErrorUntil = useRef(0);

  const report = useCallback((text: string) => {
    holdErrorUntil.current = Date.now() + 5000;
    setError(text);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const next = await soundMixerState();
      setState(next);
      setError((current) => (current && Date.now() < holdErrorUntil.current ? current : null));
      setPatches((current) => {
        const levels = new Map<string, { volume: number; muted: boolean }>();
        for (const device of next.devices) {
          levels.set(deviceKey(device.id), { volume: device.volume, muted: device.muted });
        }
        for (const session of next.sessions) {
          levels.set(sessionKey(session.deviceId, session.id), { volume: session.volume, muted: session.muted });
        }
        const kept: Record<string, Patch> = {};
        for (const [key, patch] of Object.entries(current)) {
          const live = levels.get(key);
          if (!live) {
            continue;
          }
          const nextPatch: Patch = {};
          if (patch.volume != null && Math.abs(patch.volume - live.volume) > 1) {
            nextPatch.volume = patch.volume;
          }
          if (patch.muted != null && patch.muted !== live.muted) {
            nextPatch.muted = patch.muted;
          }
          if (nextPatch.volume != null || nextPatch.muted != null) {
            kept[key] = nextPatch;
          }
        }
        return kept;
      });
    } catch (caught) {
      holdErrorUntil.current = 0;
      setError(messageOf(caught));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void refresh();
      }
    }, POLL_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  useEffect(() => {
    return () => {
      for (const timer of timers.current.values()) {
        window.clearTimeout(timer);
      }
    };
  }, []);

  useEffect(() => {
    const missing = [
      ...new Set(
        (state?.sessions ?? [])
          .map((session) => session.path)
          .filter((path) => path && !askedIcons.current.has(path.toLowerCase())),
      ),
    ];
    if (missing.length === 0) {
      return;
    }
    for (const path of missing) {
      askedIcons.current.add(path.toLowerCase());
    }
    void processIcons(missing).then((found) => {
      if (found.length === 0) {
        return;
      }
      setIcons((current) => {
        const next = new Map(current);
        for (const entry of found) {
          if (entry.icon) {
            next.set(entry.path.toLowerCase(), entry.icon);
          }
        }
        return next;
      });
    });
  }, [state]);

  const dropVolume = useCallback((key: string) => {
    setPatches((current) => {
      const patch = current[key];
      if (!patch || patch.volume == null) {
        return current;
      }
      const next = { ...current };
      if (patch.muted == null) {
        delete next[key];
      } else {
        next[key] = { muted: patch.muted };
      }
      return next;
    });
  }, []);

  const sendVolume = useCallback(
    (kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) => {
      const key = kind === "device" ? deviceKey(deviceId) : sessionKey(deviceId, sessionId);
      void soundMixerSetVolume(kind, deviceId, sessionId, volume).catch((caught) => {
        report(messageOf(caught));
        dropVolume(key);
      });
    },
    [dropVolume, report],
  );

  const changeVolume = useCallback(
    (kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) => {
      const key = kind === "device" ? deviceKey(deviceId) : sessionKey(deviceId, sessionId);
      setPatches((current) => ({ ...current, [key]: { ...current[key], volume } }));
      const pending = timers.current.get(key);
      if (pending) {
        window.clearTimeout(pending);
      }
      timers.current.set(
        key,
        window.setTimeout(() => {
          timers.current.delete(key);
          sendVolume(kind, deviceId, sessionId, volume);
        }, 40),
      );
    },
    [sendVolume],
  );

  const flushVolume = useCallback(
    (kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) => {
      const key = kind === "device" ? deviceKey(deviceId) : sessionKey(deviceId, sessionId);
      const pending = timers.current.get(key);
      if (pending) {
        window.clearTimeout(pending);
        timers.current.delete(key);
      }
      sendVolume(kind, deviceId, sessionId, volume);
    },
    [sendVolume],
  );

  const changeMute = useCallback((kind: SoundTargetKind, deviceId: string, sessionId: string, muted: boolean) => {
    const key = kind === "device" ? deviceKey(deviceId) : sessionKey(deviceId, sessionId);
    setPatches((current) => ({ ...current, [key]: { ...current[key], muted } }));
    void soundMixerSetMute(kind, deviceId, sessionId, muted).catch((caught) => {
      report(messageOf(caught));
      setPatches((current) => {
        const patch = current[key];
        if (!patch) {
          return current;
        }
        const next = { ...current };
        if (patch.volume == null) {
          delete next[key];
        } else {
          next[key] = { volume: patch.volume };
        }
        return next;
      });
    });
  }, [report]);

  const makeDefault = useCallback(
    async (deviceId: string) => {
      setBusyDefault(deviceId);
      try {
        await soundMixerSetDefault(deviceId);
        await refresh();
      } catch (caught) {
        report(messageOf(caught));
      } finally {
        setBusyDefault((current) => (current === deviceId ? null : current));
      }
    },
    [refresh, report],
  );

  const playback = state?.devices.filter((device) => device.flow === "render") ?? [];
  const recording = state?.devices.filter((device) => device.flow === "capture") ?? [];
  const groups = useMemo(() => groupsOf(state?.sessions ?? []), [state]);

  return (
    <section id="sound-mixer-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="sound-mixer-header" className="flex items-start gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="sound-mixer-heading" className="min-w-0 flex-1">
          <h1 id="sound-mixer-title" className="text-base font-semibold text-zinc-100">
            Sound Mixer
          </h1>
          <p id="sound-mixer-summary" className="mt-1 text-sm text-zinc-400">
            {state
              ? `${state.devices.length} devices · ${state.sessions.length} apps. Levels follow Windows, including changes made outside this window.`
              : "Playback and recording devices, and each app that has a sound session."}
          </p>
        </div>
        <Button id="sound-mixer-refresh" variant="outline" size="sm" onClick={() => void refresh()}>
          <RefreshCw id="sound-mixer-refresh-icon" className="size-3.5" aria-hidden="true" />
          Refresh
        </Button>
      </header>
      {error ? (
        <p id="sound-mixer-message" className="border-b border-red-900 bg-red-950/40 px-4 py-2 text-sm text-red-300">
          {error}
        </p>
      ) : null}
      <div id="sound-mixer-body" className="flex min-h-0 flex-1 flex-col gap-6 overflow-auto px-4 py-3">
        {state ? (
          <>
            <DeviceSection
              flow="render"
              title="Playback"
              empty="No active playback devices."
              devices={playback}
              patches={patches}
              busyDefault={busyDefault}
              onVolume={changeVolume}
              onVolumeCommit={flushVolume}
              onMute={changeMute}
              onDefault={(id) => void makeDefault(id)}
            />
            <DeviceSection
              flow="capture"
              title="Recording"
              empty="No active recording devices."
              devices={recording}
              patches={patches}
              busyDefault={busyDefault}
              onVolume={changeVolume}
              onVolumeCommit={flushVolume}
              onMute={changeMute}
              onDefault={(id) => void makeDefault(id)}
            />
            <section id="sound-mixer-apps" className="flex flex-col gap-3">
              <div id="sound-mixer-apps-heading">
                <h2 id="sound-mixer-apps-title" className="text-sm font-medium text-zinc-100">
                  Applications
                </h2>
                <p id="sound-mixer-apps-note" className="mt-1 text-xs text-zinc-500">
                  Sessions Windows is still holding, including apps that are quiet right now.
                </p>
              </div>
              {groups.length === 0 ? (
                <p id="sound-mixer-apps-empty" className="text-sm text-zinc-400">
                  No apps have a sound session right now.
                </p>
              ) : (
                groups.map((group) => (
                  <div id={`sound-mixer-app-group-${domId(group.id)}`} key={group.id} className="flex flex-col gap-2">
                    <h3
                      id={`sound-mixer-app-group-${domId(group.id)}-title`}
                      className="text-xs font-medium tracking-wide text-zinc-500 uppercase"
                    >
                      {group.name}
                    </h3>
                    <ul
                      id={`sound-mixer-app-group-${domId(group.id)}-list`}
                      className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800 bg-zinc-900/40"
                    >
                      {group.sessions.map((session) => (
                        <SessionRow
                          key={`${session.deviceId}:${session.id}`}
                          session={session}
                          icon={session.path ? icons.get(session.path.toLowerCase()) : undefined}
                          patch={patches[sessionKey(session.deviceId, session.id)]}
                          onVolume={changeVolume}
                          onVolumeCommit={flushVolume}
                          onMute={changeMute}
                        />
                      ))}
                    </ul>
                  </div>
                ))
              )}
            </section>
          </>
        ) : (
          <p id="sound-mixer-loading" className="text-sm text-zinc-400">
            {error ? "Sound Mixer could not read Windows audio." : "Reading sound devices…"}
          </p>
        )}
      </div>
    </section>
  );
}

type LevelHandlers = {
  onVolume: (kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) => void;
  onVolumeCommit: (kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) => void;
  onMute: (kind: SoundTargetKind, deviceId: string, sessionId: string, muted: boolean) => void;
};

type DeviceSectionProps = LevelHandlers & {
  flow: SoundFlow;
  title: string;
  empty: string;
  devices: SoundDevice[];
  patches: Record<string, Patch>;
  busyDefault: string | null;
  onDefault: (deviceId: string) => void;
};

function DeviceSection({
  flow,
  title,
  empty,
  devices,
  patches,
  busyDefault,
  onVolume,
  onVolumeCommit,
  onMute,
  onDefault,
}: DeviceSectionProps) {
  const sectionId = `sound-mixer-${flow}`;
  return (
    <section id={sectionId} className="flex flex-col gap-2">
      <h2 id={`${sectionId}-title`} className="text-sm font-medium text-zinc-100">
        {title}
      </h2>
      {devices.length === 0 ? (
        <p id={`${sectionId}-empty`} className="text-sm text-zinc-400">
          {empty}
        </p>
      ) : (
        <ul id={`${sectionId}-list`} className="flex flex-col divide-y divide-zinc-800 rounded-md border border-zinc-800 bg-zinc-900/40">
          {devices.map((device) => (
            <DeviceRow
              key={device.id}
              device={device}
              patch={patches[deviceKey(device.id)]}
              busyDefault={busyDefault === device.id}
              onVolume={onVolume}
              onVolumeCommit={onVolumeCommit}
              onMute={onMute}
              onDefault={onDefault}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

type DeviceRowProps = LevelHandlers & {
  device: SoundDevice;
  patch: Patch | undefined;
  busyDefault: boolean;
  onDefault: (deviceId: string) => void;
};

function DeviceRow({ device, patch, busyDefault, onVolume, onVolumeCommit, onMute, onDefault }: DeviceRowProps) {
  const base = `sound-mixer-device-${domId(device.id)}`;
  const level = shown(patch, device.volume, device.muted);
  const Icon = device.flow === "capture" ? Mic : Speaker;
  return (
    <li id={base} className="flex flex-col gap-2 px-3 py-2.5">
      <div id={`${base}-row`} className="flex items-center gap-3">
        <Icon id={`${base}-icon`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
        <div id={`${base}-name-wrap`} className="min-w-0 flex-1">
          <p id={`${base}-name`} className="truncate text-sm text-zinc-100">
            {device.name}
          </p>
        </div>
        {device.default ? (
          <span id={`${base}-default`} className="rounded bg-sky-500/15 px-1.5 py-0.5 text-xs font-medium text-sky-300">
            Default
          </span>
        ) : (
          <Button
            id={`${base}-set-default`}
            variant="outline"
            size="xs"
            disabled={busyDefault}
            onClick={() => onDefault(device.id)}
          >
            Set default
          </Button>
        )}
        <MuteButton id={`${base}-mute`} muted={level.muted} label={device.name} onClick={() => onMute("device", device.id, "", !level.muted)} />
        <VolumeSlider
          id={`${base}-volume`}
          label={`${device.name} volume`}
          volume={level.volume}
          onChange={(volume) => onVolume("device", device.id, "", volume)}
          onCommit={(volume) => onVolumeCommit("device", device.id, "", volume)}
        />
      </div>
      {device.flow === "capture" && (
        <InputMeter base={base} device={device} muted={level.muted} />
      )}
    </li>
  );
}

function InputMeter({ base, device, muted }: { base: string; device: SoundDevice; muted: boolean }) {
  const peak = muted ? 0 : device.peak;
  const db = peak && peak > 0 ? 20 * Math.log10(peak) : -Infinity;
  const width = Math.min(100, Math.max(0, ((db + 60) / 60) * 100));
  const label = muted ? "Muted" : peak == null ? "Unavailable" : peak === 0 ? "No signal" : `${Math.round(db)} dBFS`;

  return (
    <div id={`${base}-input`} className="ml-7 flex items-center gap-2 text-xs text-zinc-400">
      <span id={`${base}-input-label`}>Input peak</span>
      <div
        id={`${base}-peak`}
        className="h-1.5 flex-1 overflow-hidden rounded-full bg-zinc-800"
        role="meter"
        aria-label={`${device.name} input peak`}
        aria-valuemin={-60}
        aria-valuemax={0}
        aria-valuenow={Math.max(-60, Math.min(0, Math.round(db)))}
        aria-valuetext={label}
      >
        <div
          id={`${base}-peak-fill`}
          className={cn("h-full rounded-full transition-[width] duration-150", db >= -1 ? "bg-red-400" : db >= -6 ? "bg-amber-400" : "bg-emerald-400")}
          style={{ width: `${width}%` }}
        />
      </div>
      <span id={`${base}-peak-value`} className="w-20 text-right tabular-nums">{label}</span>
    </div>
  );
}

type SessionRowProps = LevelHandlers & {
  session: SoundSession;
  icon: string | undefined;
  patch: Patch | undefined;
};

function SessionRow({ session, icon, patch, onVolume, onVolumeCommit, onMute }: SessionRowProps) {
  const base = `sound-mixer-session-${domId(`${session.deviceId}:${session.id}`)}`;
  const level = shown(patch, session.volume, session.muted);
  const peak = Math.max(0, Math.min(100, session.peak));
  return (
    <li id={base} className="flex flex-col gap-1.5 px-3 py-2.5">
      <div id={`${base}-row`} className="flex items-center gap-3">
        {icon ? (
          <img id={`${base}-icon`} src={icon} alt="" className="size-4 shrink-0" />
        ) : (
          <Volume2 id={`${base}-icon`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
        )}
        <div id={`${base}-name-wrap`} className="min-w-0 flex-1">
          <p id={`${base}-name`} className="truncate text-sm text-zinc-100">
            {session.name}
            {session.active ? null : (
              <span id={`${base}-idle`} className="ml-2 text-xs font-normal text-zinc-500">
                Idle
              </span>
            )}
          </p>
        </div>
        <MuteButton
          id={`${base}-mute`}
          muted={level.muted}
          label={session.name}
          onClick={() => onMute("session", session.deviceId, session.id, !level.muted)}
        />
        <VolumeSlider
          id={`${base}-volume`}
          label={`${session.name} volume`}
          volume={level.volume}
          onChange={(volume) => onVolume("session", session.deviceId, session.id, volume)}
          onCommit={(volume) => onVolumeCommit("session", session.deviceId, session.id, volume)}
        />
      </div>
      <div id={`${base}-peak`} className="ml-7 h-1 overflow-hidden rounded-full bg-zinc-800" aria-hidden="true">
        <div id={`${base}-peak-fill`} className="h-full bg-sky-500/80" style={{ width: `${level.muted ? 0 : peak}%` }} />
      </div>
    </li>
  );
}

function MuteButton({ id, muted, label, onClick }: { id: string; muted: boolean; label: string; onClick: () => void }) {
  const Icon = muted ? VolumeX : Volume2;
  return (
    <button
      id={id}
      type="button"
      aria-pressed={muted}
      aria-label={muted ? `Unmute ${label}` : `Mute ${label}`}
      onClick={onClick}
      className={cn(
        "inline-flex size-7 shrink-0 items-center justify-center rounded-md",
        muted ? "bg-zinc-800 text-zinc-500" : "text-zinc-300 hover:bg-zinc-800",
      )}
    >
      <Icon id={`${id}-icon`} className="size-3.5" aria-hidden="true" />
    </button>
  );
}

function VolumeSlider({
  id,
  label,
  volume,
  onChange,
  onCommit,
}: {
  id: string;
  label: string;
  volume: number;
  onChange: (volume: number) => void;
  onCommit: (volume: number) => void;
}) {
  return (
    <div id={`${id}-wrap`} className="flex w-56 shrink-0 items-center gap-2">
      <label id={`${id}-label`} htmlFor={id} className="sr-only">
        {label}
      </label>
      <input
        id={id}
        type="range"
        min={0}
        max={100}
        step={1}
        value={volume}
        aria-valuetext={`${volume}%`}
        onChange={(event) => onChange(Number(event.target.value))}
        onPointerUp={(event) => onCommit(Number(event.currentTarget.value))}
        onKeyUp={(event) => onCommit(Number(event.currentTarget.value))}
        className={cn(SETTING_RANGE, "w-full min-w-0 flex-1")}
      />
      <span id={`${id}-value`} className="w-9 text-right text-xs font-medium tabular-nums text-zinc-200">
        {volume}%
      </span>
    </div>
  );
}
