import { invoke } from "@tauri-apps/api/core";
import type {
  BluetoothSnapshot,
  DiagnoseRequest,
  DeviceProbe,
  LanSnapshot,
  NetworkCheck,
  WakeRequest,
  WakeResult,
  WifiConnectRequest,
  WifiSnapshot,
} from "../../../types/network-devices";

export function networkDevicesWifi(scan: boolean) {
  return invoke<WifiSnapshot>("network_devices_wifi", { scan });
}

export function networkDevicesWifiConnect(request: WifiConnectRequest) {
  return invoke<void>("network_devices_wifi_connect", { request });
}

export function networkDevicesWifiDisconnect(interfaceId: string) {
  return invoke<void>("network_devices_wifi_disconnect", { interfaceId });
}

export function networkDevicesBluetooth(inquiry: boolean) {
  return invoke<BluetoothSnapshot>("network_devices_bluetooth", { inquiry });
}

export function networkDevicesLan() {
  return invoke<LanSnapshot>("network_devices_lan");
}

export function networkDevicesDiagnose(request: DiagnoseRequest) {
  return invoke<DeviceProbe>("network_devices_diagnose", { request });
}

export function networkDevicesWake(request: WakeRequest) {
  return invoke<WakeResult>("network_devices_wake", { request });
}

export function networkDevicesCheck() {
  return invoke<NetworkCheck>("network_devices_check");
}

export function networkDevicesFlushDns() {
  return invoke<string>("network_devices_flush_dns");
}
