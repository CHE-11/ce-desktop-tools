export type SoundFlow = "render" | "capture";

export type SoundDevice = {
  id: string;
  name: string;
  flow: SoundFlow;
  /** Windows input peak from 0 to 1, or null when unavailable. */
  peak: number | null;
  volume: number;
  muted: boolean;
  default: boolean;
};

export type SoundSession = {
  id: string;
  deviceId: string;
  deviceName: string;
  name: string;
  path: string;
  pid: number;
  volume: number;
  muted: boolean;
  peak: number;
  active: boolean;
};

export type SoundMixerState = {
  devices: SoundDevice[];
  sessions: SoundSession[];
};

export type SoundTargetKind = "device" | "session";
