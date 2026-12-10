import { invoke } from "@tauri-apps/api/core";
import type { SoundMixerState, SoundTargetKind } from "../../../types/sound-mixer";

export function soundMixerState() {
  return invoke<SoundMixerState>("sound_mixer_state");
}

export function soundMixerSetVolume(kind: SoundTargetKind, deviceId: string, sessionId: string, volume: number) {
  return invoke<void>("sound_mixer_set_volume", { kind, deviceId, sessionId, volume });
}

export function soundMixerSetMute(kind: SoundTargetKind, deviceId: string, sessionId: string, muted: boolean) {
  return invoke<void>("sound_mixer_set_mute", { kind, deviceId, sessionId, muted });
}

export function soundMixerSetDefault(deviceId: string) {
  return invoke<void>("sound_mixer_set_default", { deviceId });
}
