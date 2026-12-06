export interface MonitorDimSetting {
  deviceName: string;
  brightness: number;
  temperature: number;
  enabled: boolean;
}

export interface ScreenDimmerFile {
  enabled: boolean;
  hotkeyEnabled: boolean;
  hotkey: string;
  linkMonitors: boolean;
  masterBrightness: number;
  masterTemperature: number;
  dimTaskbar: boolean;
  excludeFromCapture: boolean;
  monitors: MonitorDimSetting[];
}

export interface DimmerMonitor {
  deviceName: string;
  friendlyName: string;
  primary: boolean;
  left: number;
  top: number;
  width: number;
  height: number;
  brightness: number;
  temperature: number;
  enabled: boolean;
}

export interface ScreenDimmerState {
  settings: ScreenDimmerFile;
  monitors: DimmerMonitor[];
}
