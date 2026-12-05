export type WifiInterface = {
  id: string;
  name: string;
  state: string;
};

export type WifiStation = {
  bssid: string;
  rssi: number;
  signal: number;
  channel: number;
  frequencyMhz: number;
  band: string;
  phy: string;
};

export type WifiNetwork = {
  id: string;
  interfaceId: string;
  interfaceName: string;
  ssid: string;
  hidden: boolean;
  profile: string;
  connected: boolean;
  secured: boolean;
  security: string;
  cipher: string;
  signal: number;
  connectable: boolean;
  canConnect: boolean;
  band: string;
  channel: number;
  phy: string;
  rssi: number | null;
  stations: WifiStation[];
};

export type WifiSnapshot = {
  interfaces: WifiInterface[];
  networks: WifiNetwork[];
  scanned: boolean;
};

export type WifiConnectRequest = {
  interfaceId: string;
  profile: string;
  ssid: string;
  open: boolean;
};

export type BluetoothRadio = {
  name: string;
  address: string;
  connectable: boolean;
  discoverable: boolean;
  manufacturer: string;
};

export type BluetoothDevice = {
  name: string;
  address: string;
  kind: string;
  kindLabel: string;
  connected: boolean;
  remembered: boolean;
  authenticated: boolean;
  lastSeen: string;
  lastUsed: string;
};

export type BluetoothSnapshot = {
  radios: BluetoothRadio[];
  devices: BluetoothDevice[];
  note: string;
  inquired: boolean;
};

export type NetworkAdapter = {
  name: string;
  description: string;
  kind: string;
  status: string;
  mac: string;
  addresses: string[];
  gateway: string;
  speed: string;
  mtu: number;
  ifIndex: number;
  dnsSuffix: string;
  dnsServers: string[];
};

export type LanNeighbor = {
  address: string;
  family: string;
  mac: string;
  state: string;
  router: boolean;
  multicast: boolean;
  interfaceIndex: number;
};

export type NetworkPrinter = {
  name: string;
  driver: string;
  port: string;
  location: string;
  comment: string;
  address: string;
  kind: string;
  health: string;
  status: string;
  jobs: number;
  shared: boolean;
  isDefault: boolean;
  neighborState: string;
  diagnosis: string;
};

export type LanSnapshot = {
  adapters: NetworkAdapter[];
  neighbors: LanNeighbor[];
  printers: NetworkPrinter[];
  printerNote: string;
};

export type DiagnoseRequest = {
  address: string;
  role: string;
};

export type PingReport = {
  sent: number;
  received: number;
  loss: number;
  minMs: number;
  avgMs: number;
  maxMs: number;
  note: string;
};

export type PortProbe = {
  port: number;
  label: string;
  open: boolean;
};

export type DeviceProbe = {
  address: string;
  name: string;
  ping: PingReport;
  route: string;
  ports: PortProbe[];
  summary: string;
};

export type WakeRequest = {
  mac: string;
};

export type WakeResult = {
  mac: string;
  detail: string;
};

export type GatewayCheck = {
  adapter: string;
  address: string;
  ping: PingReport;
};

export type DnsCheck = {
  adapter: string;
  address: string;
  answered: boolean;
  detail: string;
};

export type NetworkCheck = {
  summary: string;
  gateways: GatewayCheck[];
  dns: DnsCheck[];
};
