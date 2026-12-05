import {
  Activity,
  Bluetooth,
  Cable,
  Headphones,
  Keyboard,
  Lock,
  LockOpen,
  Monitor,
  Mouse,
  Printer,
  Radio,
  RefreshCw,
  Router,
  Search,
  Smartphone,
  Speaker,
  Unplug,
  Watch,
  Wifi,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  BluetoothDevice,
  BluetoothSnapshot,
  DeviceProbe,
  LanNeighbor,
  LanSnapshot,
  NetworkAdapter,
  NetworkCheck,
  NetworkPrinter,
  WifiNetwork,
  WifiSnapshot,
} from "../../../../../types/network-devices";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";
import {
  networkDevicesBluetooth,
  networkDevicesCheck,
  networkDevicesDiagnose,
  networkDevicesFlushDns,
  networkDevicesLan,
  networkDevicesWake,
  networkDevicesWifi,
  networkDevicesWifiConnect,
  networkDevicesWifiDisconnect,
} from "../../../lib/network-devices-client";
import { Button } from "../../Button";

const INPUT =
  "h-8 rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none focus:border-sky-400 focus:ring-1 focus:ring-sky-400";

type Tab = "wifi" | "bluetooth" | "lan";

const TABS: { id: Tab; label: string; icon: LucideIcon }[] = [
  { id: "wifi", label: "Wi-Fi", icon: Wifi },
  { id: "bluetooth", label: "Bluetooth", icon: Bluetooth },
  { id: "lan", label: "LAN", icon: Router },
];

function signalWord(value: number) {
  if (value >= 80) return "Excellent";
  if (value >= 60) return "Good";
  if (value >= 40) return "Fair";
  if (value >= 20) return "Weak";
  return "Very weak";
}

function networkTitle(network: WifiNetwork) {
  if (network.ssid.trim()) return network.ssid;
  return "Hidden network";
}

function deviceTitle(device: BluetoothDevice) {
  if (device.name.trim()) return device.name;
  return "Unknown device";
}

function securityClass(security: string) {
  if (security === "WPA3" || security === "OWE") return "bg-emerald-950 text-emerald-300";
  if (security === "WPA2") return "bg-sky-950 text-sky-300";
  if (security === "Open") return "bg-zinc-800 text-zinc-300";
  return "bg-amber-950 text-amber-300";
}

function connectHint(network: WifiNetwork) {
  if (network.connected) return "This PC is joined to this network.";
  if (network.canConnect && network.profile) return "Joins the saved Windows profile.";
  if (network.canConnect) return "Open network. Windows saves a profile, then joins it.";
  if (!network.connectable) return "Windows says this network cannot be joined right now.";
  if (network.hidden) return "Hidden network. Join it once from Windows so a profile exists.";
  return "No saved password. Join it once from Windows, then it can be connected from here.";
}

function deviceIcon(device: BluetoothDevice): LucideIcon {
  if (device.kindLabel === "Speaker") return Speaker;
  if (device.kindLabel === "Mouse") return Mouse;
  if (device.kindLabel === "Keyboard" || device.kindLabel === "Keyboard and mouse") return Keyboard;
  if (device.kindLabel === "Watch") return Watch;
  if (device.kind === "phone") return Smartphone;
  if (device.kind === "computer") return Monitor;
  if (device.kind === "audio") return Headphones;
  if (device.kind === "wearable") return Watch;
  if (device.kind === "imaging") return Printer;
  return Bluetooth;
}

function adapterIcon(kind: string): LucideIcon {
  if (kind === "wifi") return Wifi;
  if (kind === "ethernet") return Cable;
  if (kind === "cellular") return Smartphone;
  return Unplug;
}

function adapterKindLabel(kind: string) {
  switch (kind) {
    case "ethernet":
      return "Ethernet";
    case "wifi":
      return "Wi-Fi";
    case "loopback":
      return "Loopback";
    case "tunnel":
      return "Tunnel";
    case "virtual":
      return "Virtual";
    case "cellular":
      return "Cellular";
    default:
      return "Adapter";
  }
}

function stateRank(state: string) {
  switch (state) {
    case "Reachable":
      return 0;
    case "Permanent":
      return 1;
    case "Stale":
      return 2;
    case "Delay":
      return 3;
    case "Probe":
      return 4;
    case "Unreachable":
      return 5;
    case "Incomplete":
      return 6;
    default:
      return 7;
  }
}

function stateClass(state: string) {
  if (state === "Reachable" || state === "Permanent") return "bg-emerald-400";
  if (state === "Stale" || state === "Delay" || state === "Probe") return "bg-amber-400";
  return "bg-zinc-600";
}

export function NetworkDevices() {
  const [tab, setTab] = useState<Tab>("wifi");
  const [wifi, setWifi] = useState<WifiSnapshot | null>(null);
  const [bluetooth, setBluetooth] = useState<BluetoothSnapshot | null>(null);
  const [lan, setLan] = useState<LanSnapshot | null>(null);
  const [wifiError, setWifiError] = useState<string | null>(null);
  const [bluetoothError, setBluetoothError] = useState<string | null>(null);
  const [lanError, setLanError] = useState<string | null>(null);
  const [wifiLoading, setWifiLoading] = useState(true);
  const [bluetoothLoading, setBluetoothLoading] = useState(true);
  const [lanLoading, setLanLoading] = useState(true);

  const loadWifi = useCallback(async (scan: boolean) => {
    setWifiLoading(true);
    try {
      setWifi(await networkDevicesWifi(scan));
      setWifiError(null);
      return true;
    } catch (caught) {
      setWifiError(messageOf(caught));
      return false;
    } finally {
      setWifiLoading(false);
    }
  }, []);

  const loadBluetooth = useCallback(async (inquiry: boolean) => {
    setBluetoothLoading(true);
    try {
      setBluetooth(await networkDevicesBluetooth(inquiry));
      setBluetoothError(null);
      return true;
    } catch (caught) {
      setBluetoothError(messageOf(caught));
      return false;
    } finally {
      setBluetoothLoading(false);
    }
  }, []);

  const loadLan = useCallback(async () => {
    setLanLoading(true);
    try {
      setLan(await networkDevicesLan());
      setLanError(null);
    } catch (caught) {
      setLanError(messageOf(caught));
    } finally {
      setLanLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadWifi(false);
    void loadBluetooth(false);
    void loadLan();
  }, [loadBluetooth, loadLan, loadWifi]);

  const connected = wifi?.networks.find((network) => network.connected);
  const reachable = lan?.neighbors.filter(
    (neighbor) => neighbor.state === "Reachable" || neighbor.state === "Permanent",
  ).length;
  const printerAttention =
    lan?.printers.filter(
      (printer) => printer.kind !== "virtual" && (printer.health === "offline" || printer.health === "warning"),
    ).length ?? 0;
  const summary = [
    connected ? `Joined to ${networkTitle(connected)}` : wifi ? `${wifi.networks.length} Wi-Fi networks` : null,
    bluetooth ? `${bluetooth.devices.filter((device) => device.connected).length} Bluetooth connected` : null,
    lan
      ? printerAttention > 0
        ? `${printerAttention} ${printerAttention === 1 ? "printer needs" : "printers need"} attention`
        : `${reachable ?? 0} reachable on the LAN`
      : null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <section id="network-devices-tool" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header id="network-devices-header" className="flex flex-col gap-3 border-b border-zinc-800 px-4 py-3">
        <div id="network-devices-heading" className="flex items-center gap-2">
          <Radio id="network-devices-title-icon" className="size-4 text-zinc-400" aria-hidden="true" />
          <h1 id="network-devices-title" className="text-base font-semibold text-zinc-100">
            Network - Devices
          </h1>
        </div>
        <p id="network-devices-summary" className="text-sm text-zinc-400">
          {summary || "Wi-Fi networks, Bluetooth devices, and computers on this LAN."}
        </p>
        <nav id="network-devices-tabs" role="tablist" aria-label="Device kinds" className="flex gap-1">
          {TABS.map((entry) => {
            const Icon = entry.icon;
            const count =
              entry.id === "wifi"
                ? wifi?.networks.length
                : entry.id === "bluetooth"
                  ? bluetooth?.devices.length
                  : lan?.neighbors.length;
            return (
              <button
                id={`network-devices-tab-${entry.id}`}
                key={entry.id}
                type="button"
                role="tab"
                aria-selected={tab === entry.id}
                onClick={() => setTab(entry.id)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm",
                  tab === entry.id ? "bg-zinc-800 font-medium text-zinc-100" : "text-zinc-400 hover:bg-zinc-800",
                )}
              >
                <Icon id={`network-devices-tab-icon-${entry.id}`} className="size-3.5" aria-hidden="true" />
                <span id={`network-devices-tab-label-${entry.id}`}>{entry.label}</span>
                {count != null ? (
                  <span id={`network-devices-tab-count-${entry.id}`} className="text-xs text-zinc-500">
                    {count}
                  </span>
                ) : null}
              </button>
            );
          })}
        </nav>
      </header>
      <div id="network-devices-body" className="flex min-h-0 flex-1 flex-col overflow-hidden">
        <div id="network-devices-wifi-pane" className={tab === "wifi" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
          <WifiPane snapshot={wifi} error={wifiError} loading={wifiLoading} onReload={loadWifi} />
        </div>
        <div
          id="network-devices-bluetooth-pane"
          className={tab === "bluetooth" ? "flex min-h-0 flex-1 flex-col" : "hidden"}
        >
          <BluetoothPane snapshot={bluetooth} error={bluetoothError} loading={bluetoothLoading} onReload={loadBluetooth} />
        </div>
        <div id="network-devices-lan-pane" className={tab === "lan" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
          <LanPane snapshot={lan} error={lanError} loading={lanLoading} onReload={loadLan} />
        </div>
      </div>
    </section>
  );
}

function SignalBars({ id, value }: { id: string; value: number }) {
  const level = value >= 80 ? 4 : value >= 55 ? 3 : value >= 30 ? 2 : value > 0 ? 1 : 0;
  return (
    <span id={id} className="flex h-4 items-end gap-0.5" aria-label={`${value}% signal`}>
      {[1, 2, 3, 4].map((bar) => (
        <span
          id={`${id}-bar-${bar}`}
          key={bar}
          className={cn("w-1 rounded-sm", bar <= level ? "bg-sky-400" : "bg-zinc-700")}
          style={{ height: `${bar * 4}px` }}
        />
      ))}
    </span>
  );
}

function PaneMessage({ id, error, notice }: { id: string; error: string | null; notice: string | null }) {
  if (!error && !notice) return null;
  const text = error ?? notice ?? "";
  return (
    <p
      id={id}
      className={cn(
        "border-b px-4 py-2 text-sm",
        error ? "border-red-900 bg-red-950/40 text-red-300" : "border-zinc-800 text-emerald-400",
      )}
    >
      {text}
    </p>
  );
}

function WifiPane({
  snapshot,
  error,
  loading,
  onReload,
}: {
  snapshot: WifiSnapshot | null;
  error: string | null;
  loading: boolean;
  onReload: (scan: boolean) => Promise<boolean>;
}) {
  const [filter, setFilter] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busy, setBusy] = useState<"scan" | "connect" | "disconnect" | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    setSelectedId((current) => {
      if (current && snapshot?.networks.some((network) => network.id === current)) return current;
      return snapshot?.networks[0]?.id ?? null;
    });
  }, [snapshot]);

  const needle = filter.trim().toLowerCase();
  const networks = useMemo(() => {
    if (!snapshot) return [];
    if (!needle) return snapshot.networks;
    return snapshot.networks.filter((network) => {
      const haystack = [networkTitle(network), network.security, network.band, network.phy, network.interfaceName, network.profile]
        .join(" ")
        .toLowerCase();
      return haystack.includes(needle);
    });
  }, [needle, snapshot]);
  const selected = snapshot?.networks.find((network) => network.id === selectedId) ?? null;

  const scan = async () => {
    setBusy("scan");
    setActionError(null);
    setNotice(null);
    try {
      if (await onReload(true)) setNotice("Scan finished.");
    } finally {
      setBusy(null);
    }
  };

  const connect = async (network: WifiNetwork) => {
    setBusy("connect");
    setActionError(null);
    setNotice(null);
    try {
      await networkDevicesWifiConnect({
        interfaceId: network.interfaceId,
        profile: network.profile,
        ssid: network.ssid,
        open: !network.secured,
      });
      setNotice("Windows is joining that network.");
      await onReload(false);
      window.setTimeout(() => void onReload(false), 2000);
    } catch (caught) {
      setActionError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const disconnect = async (network: WifiNetwork) => {
    setBusy("disconnect");
    setActionError(null);
    setNotice(null);
    try {
      await networkDevicesWifiDisconnect(network.interfaceId);
      setNotice("Wi-Fi is disconnecting.");
      await onReload(false);
    } catch (caught) {
      setActionError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div id="network-devices-wifi" className="flex min-h-0 flex-1 flex-col">
      <PaneMessage id="network-devices-wifi-message" error={actionError ?? error} notice={notice} />
      <div id="network-devices-wifi-toolbar" className="flex flex-wrap items-center gap-2 px-4 py-3">
        <div id="network-devices-wifi-search-wrap" className="relative min-w-48 flex-1">
          <Search
            id="network-devices-wifi-search-icon"
            className="pointer-events-none absolute top-2 left-2 size-4 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="network-devices-wifi-search"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter networks"
            className={cn(INPUT, "w-full pl-8")}
          />
        </div>
        <Button id="network-devices-wifi-scan" size="sm" variant="primary" disabled={busy != null || loading} onClick={() => void scan()}>
          <RefreshCw id="network-devices-wifi-scan-icon" className={cn("size-3.5", busy === "scan" && "animate-spin")} aria-hidden="true" />
          {busy === "scan" ? "Scanning…" : "Scan"}
        </Button>
        <Button id="network-devices-wifi-refresh" size="sm" variant="outline" disabled={busy != null || loading} onClick={() => void onReload(false)}>
          Refresh
        </Button>
      </div>
      <p id="network-devices-wifi-hint" className="px-4 pb-2 text-xs text-zinc-500">
        {snapshot?.scanned
          ? "Showing a fresh scan from the radio."
          : "Showing the networks Windows already knows about. Scan asks the radio to look again."}
      </p>
      {snapshot && snapshot.interfaces.length > 0 ? (
        <div id="network-devices-wifi-adapters" className="flex gap-2 overflow-x-auto px-4 pb-3">
          {snapshot.interfaces.map((iface, index) => (
            <div
              id={`network-devices-wifi-adapter-${index}`}
              key={iface.id}
              className="flex shrink-0 items-center gap-2 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 py-1.5"
            >
              <span
                id={`network-devices-wifi-adapter-dot-${index}`}
                className={cn("size-2 rounded-full", iface.state === "Connected" ? "bg-emerald-400" : "bg-zinc-600")}
              />
              <span id={`network-devices-wifi-adapter-name-${index}`} className="text-xs text-zinc-200">
                {iface.name || "Wi-Fi adapter"}
              </span>
              <span id={`network-devices-wifi-adapter-state-${index}`} className="text-xs text-zinc-500">
                {iface.state}
              </span>
            </div>
          ))}
        </div>
      ) : null}
      <div id="network-devices-wifi-split" className="grid min-h-0 flex-1 grid-cols-1 min-[680px]:grid-cols-[minmax(0,1fr)_320px]">
        <div id="network-devices-wifi-list" className="min-h-0 overflow-y-auto border-t border-zinc-800">
          {loading && !snapshot ? (
            <p id="network-devices-wifi-loading" className="px-4 py-6 text-sm text-zinc-500">
              Reading Wi-Fi…
            </p>
          ) : null}
          {snapshot && snapshot.interfaces.length === 0 && !error ? (
            <p id="network-devices-wifi-empty-adapter" className="px-4 py-6 text-sm text-zinc-500">
              This PC has no Wi-Fi adapter.
            </p>
          ) : null}
          {snapshot && snapshot.interfaces.length > 0 && networks.length === 0 ? (
            <p id="network-devices-wifi-empty" className="px-4 py-6 text-sm text-zinc-500">
              {needle ? "No networks match that filter." : "No networks yet. Scan to look again."}
            </p>
          ) : null}
          <ul id="network-devices-wifi-rows" className="flex flex-col">
            {networks.map((network, index) => {
              const active = network.id === selectedId;
              return (
                <li id={`network-devices-wifi-item-${index}`} key={network.id} className="border-b border-zinc-800/80">
                  <button
                    id={`network-devices-wifi-row-${index}`}
                    type="button"
                    onClick={() => setSelectedId(network.id)}
                    className={cn(
                      "flex w-full items-center gap-3 px-4 py-2.5 text-left",
                      active ? "bg-zinc-800/80" : "hover:bg-zinc-900",
                      network.connected && "border-l-2 border-l-sky-400",
                    )}
                  >
                    <SignalBars id={`network-devices-wifi-bars-${index}`} value={network.signal} />
                    <span id={`network-devices-wifi-row-copy-${index}`} className="min-w-0 flex-1">
                      <span id={`network-devices-wifi-row-title-${index}`} className="flex items-center gap-2">
                        <span id={`network-devices-wifi-row-name-${index}`} className="truncate text-sm text-zinc-100">
                          {networkTitle(network)}
                        </span>
                        {network.connected ? (
                          <span id={`network-devices-wifi-row-joined-${index}`} className="text-xs text-sky-300">
                            Joined
                          </span>
                        ) : null}
                      </span>
                      <span id={`network-devices-wifi-row-meta-${index}`} className="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-zinc-500">
                        <span id={`network-devices-wifi-row-security-${index}`} className={cn("rounded px-1.5 py-0.5", securityClass(network.security))}>
                          {network.security}
                        </span>
                        {network.band ? <span id={`network-devices-wifi-row-band-${index}`}>{network.band}</span> : null}
                        {network.channel > 0 ? <span id={`network-devices-wifi-row-channel-${index}`}>ch {network.channel}</span> : null}
                        {network.phy ? <span id={`network-devices-wifi-row-phy-${index}`}>{network.phy}</span> : null}
                        {network.profile ? <span id={`network-devices-wifi-row-saved-${index}`}>Saved</span> : null}
                      </span>
                    </span>
                    <span id={`network-devices-wifi-row-signal-${index}`} className="text-xs text-zinc-400">
                      {network.signal}%
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
        <aside id="network-devices-wifi-detail" className="min-h-0 overflow-y-auto border-t border-zinc-800 bg-zinc-950/40 min-[680px]:border-l min-[680px]:border-t-0">
          {selected ? (
            <WifiDetail
              network={selected}
              busy={busy}
              showAdapter={(snapshot?.interfaces.length ?? 0) > 1}
              onConnect={() => void connect(selected)}
              onDisconnect={() => void disconnect(selected)}
            />
          ) : (
            <p id="network-devices-wifi-detail-empty" className="px-4 py-6 text-sm text-zinc-500">
              Select a network to see its access points.
            </p>
          )}
        </aside>
      </div>
    </div>
  );
}

function WifiDetail({
  network,
  busy,
  showAdapter,
  onConnect,
  onDisconnect,
}: {
  network: WifiNetwork;
  busy: "scan" | "connect" | "disconnect" | null;
  showAdapter: boolean;
  onConnect: () => void;
  onDisconnect: () => void;
}) {
  const SecurityIcon = network.secured ? Lock : LockOpen;
  return (
    <div id="network-devices-wifi-detail-body" className="flex flex-col gap-4 px-4 py-4">
      <div id="network-devices-wifi-detail-heading" className="flex items-start gap-2">
        <SecurityIcon id="network-devices-wifi-detail-lock" className="mt-0.5 size-4 text-zinc-400" aria-hidden="true" />
        <div id="network-devices-wifi-detail-titles" className="min-w-0">
          <h2 id="network-devices-wifi-detail-name" className="truncate text-sm font-medium text-zinc-100">
            {networkTitle(network)}
          </h2>
          <p id="network-devices-wifi-detail-signal" className="text-xs text-zinc-400">
            {signalWord(network.signal)} · {network.signal}%
            {network.rssi != null ? ` · ${network.rssi} dBm` : ""}
          </p>
        </div>
      </div>
      <dl id="network-devices-wifi-facts" className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1.5 text-xs">
        <dt id="network-devices-wifi-fact-security-label" className="text-zinc-500">
          Security
        </dt>
        <dd id="network-devices-wifi-fact-security" className="text-zinc-200">
          {network.cipher ? `${network.security} · ${network.cipher}` : network.security}
        </dd>
        <dt id="network-devices-wifi-fact-radio-label" className="text-zinc-500">
          Radio
        </dt>
        <dd id="network-devices-wifi-fact-radio" className="text-zinc-200">
          {[network.band, network.channel > 0 ? `channel ${network.channel}` : "", network.phy].filter(Boolean).join(" · ") || "—"}
        </dd>
        <dt id="network-devices-wifi-fact-profile-label" className="text-zinc-500">
          Profile
        </dt>
        <dd id="network-devices-wifi-fact-profile" className="truncate text-zinc-200">
          {network.profile || "None saved"}
        </dd>
        {showAdapter ? (
          <>
            <dt id="network-devices-wifi-fact-adapter-label" className="text-zinc-500">
              Adapter
            </dt>
            <dd id="network-devices-wifi-fact-adapter" className="truncate text-zinc-200">
              {network.interfaceName}
            </dd>
          </>
        ) : null}
        <dt id="network-devices-wifi-fact-points-label" className="text-zinc-500">
          Access points
        </dt>
        <dd id="network-devices-wifi-fact-points" className="text-zinc-200">
          {network.stations.length}
        </dd>
      </dl>
      <p id="network-devices-wifi-connect-hint" className="text-xs text-zinc-500">
        {connectHint(network)}
      </p>
      <div id="network-devices-wifi-actions" className="flex gap-2">
        {network.connected ? (
          <Button id="network-devices-wifi-disconnect" size="sm" variant="outline" disabled={busy != null} onClick={onDisconnect}>
            {busy === "disconnect" ? "Disconnecting…" : "Disconnect"}
          </Button>
        ) : (
          <Button
            id="network-devices-wifi-connect"
            size="sm"
            variant="primary"
            disabled={busy != null || !network.canConnect}
            onClick={onConnect}
          >
            {busy === "connect" ? "Connecting…" : "Connect"}
          </Button>
        )}
      </div>
      {network.stations.length > 0 ? (
        <div id="network-devices-wifi-stations" className="flex flex-col gap-1">
          <h3 id="network-devices-wifi-stations-title" className="text-xs font-medium tracking-wide text-zinc-400 uppercase">
            Access points
          </h3>
          <ul id="network-devices-wifi-station-list" className="flex flex-col">
            {network.stations.map((station, index) => (
              <li
                id={`network-devices-wifi-station-${index}`}
                key={station.bssid}
                className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 border-t border-zinc-800 py-1.5 text-xs"
              >
                <span id={`network-devices-wifi-station-bssid-${index}`} className="font-mono text-zinc-200">
                  {station.bssid}
                </span>
                <span id={`network-devices-wifi-station-rssi-${index}`} className="text-zinc-400">
                  {station.rssi} dBm
                </span>
                <span id={`network-devices-wifi-station-meta-${index}`} className="col-span-2 text-zinc-500">
                  {[station.band, station.channel > 0 ? `ch ${station.channel}` : "", station.phy, station.frequencyMhz ? `${station.frequencyMhz} MHz` : ""]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

function BluetoothPane({
  snapshot,
  error,
  loading,
  onReload,
}: {
  snapshot: BluetoothSnapshot | null;
  error: string | null;
  loading: boolean;
  onReload: (inquiry: boolean) => Promise<boolean>;
}) {
  const [filter, setFilter] = useState("");
  const [selectedAddress, setSelectedAddress] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    setSelectedAddress((current) => {
      if (current && snapshot?.devices.some((device) => device.address === current)) return current;
      return snapshot?.devices[0]?.address ?? null;
    });
  }, [snapshot]);

  const needle = filter.trim().toLowerCase();
  const devices = useMemo(() => {
    if (!snapshot) return [];
    if (!needle) return snapshot.devices;
    return snapshot.devices.filter((device) => {
      const haystack = [deviceTitle(device), device.kindLabel, device.address, device.kind].join(" ").toLowerCase();
      return haystack.includes(needle);
    });
  }, [needle, snapshot]);
  const selected = snapshot?.devices.find((device) => device.address === selectedAddress) ?? null;

  const scan = async () => {
    setBusy(true);
    setActionError(null);
    try {
      await onReload(true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div id="network-devices-bluetooth" className="flex min-h-0 flex-1 flex-col">
      <PaneMessage id="network-devices-bluetooth-message" error={actionError ?? error} notice={null} />
      {snapshot?.note ? (
        <p id="network-devices-bluetooth-note" className="border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-sm text-amber-200">
          {snapshot.note}
        </p>
      ) : null}
      <div id="network-devices-bluetooth-toolbar" className="flex flex-wrap items-center gap-2 px-4 py-3">
        <div id="network-devices-bluetooth-search-wrap" className="relative min-w-48 flex-1">
          <Search
            id="network-devices-bluetooth-search-icon"
            className="pointer-events-none absolute top-2 left-2 size-4 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="network-devices-bluetooth-search"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter devices"
            className={cn(INPUT, "w-full pl-8")}
          />
        </div>
        <Button id="network-devices-bluetooth-scan" size="sm" variant="primary" disabled={busy || loading} onClick={() => void scan()}>
          <RefreshCw id="network-devices-bluetooth-scan-icon" className={cn("size-3.5", busy && "animate-spin")} aria-hidden="true" />
          {busy ? "Scanning…" : "Scan nearby"}
        </Button>
        <Button id="network-devices-bluetooth-refresh" size="sm" variant="outline" disabled={busy || loading} onClick={() => void onReload(false)}>
          Refresh
        </Button>
      </div>
      <p id="network-devices-bluetooth-hint" className="px-4 pb-2 text-xs text-zinc-500">
        {snapshot?.inquired
          ? "Showing devices from a live inquiry, plus remembered ones."
          : "Showing paired and remembered devices. Scan looks for nearby ones and takes about 10 seconds."}
      </p>
      {snapshot && snapshot.radios.length > 0 ? (
        <div id="network-devices-bluetooth-radios" className="flex gap-2 overflow-x-auto px-4 pb-3">
          {snapshot.radios.map((radio, index) => (
            <div
              id={`network-devices-bluetooth-radio-${index}`}
              key={`${radio.address}-${index}`}
              className="flex shrink-0 flex-col gap-0.5 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 py-1.5"
            >
              <span id={`network-devices-bluetooth-radio-name-${index}`} className="text-xs text-zinc-200">
                {radio.name}
              </span>
              <span id={`network-devices-bluetooth-radio-meta-${index}`} className="font-mono text-[11px] text-zinc-500">
                {[radio.address, radio.manufacturer, radio.connectable ? "Connectable" : "", radio.discoverable ? "Discoverable" : ""]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            </div>
          ))}
        </div>
      ) : null}
      <div id="network-devices-bluetooth-split" className="grid min-h-0 flex-1 grid-cols-1 min-[680px]:grid-cols-[minmax(0,1fr)_320px]">
        <div id="network-devices-bluetooth-list" className="min-h-0 overflow-y-auto border-t border-zinc-800">
          {loading && !snapshot ? (
            <p id="network-devices-bluetooth-loading" className="px-4 py-6 text-sm text-zinc-500">
              Reading Bluetooth…
            </p>
          ) : null}
          {snapshot && devices.length === 0 ? (
            <p id="network-devices-bluetooth-empty" className="px-4 py-6 text-sm text-zinc-500">
              {needle ? "No devices match that filter." : "No remembered devices. Scan to look for nearby ones."}
            </p>
          ) : null}
          <ul id="network-devices-bluetooth-rows" className="flex flex-col">
            {devices.map((device, index) => {
              const Icon = deviceIcon(device);
              const active = device.address === selectedAddress;
              return (
                <li id={`network-devices-bluetooth-item-${index}`} key={device.address || index} className="border-b border-zinc-800/80">
                  <button
                    id={`network-devices-bluetooth-row-${index}`}
                    type="button"
                    onClick={() => setSelectedAddress(device.address)}
                    className={cn(
                      "flex w-full items-center gap-3 px-4 py-2.5 text-left",
                      active ? "bg-zinc-800/80" : "hover:bg-zinc-900",
                      device.connected && "border-l-2 border-l-sky-400",
                    )}
                  >
                    <Icon id={`network-devices-bluetooth-row-icon-${index}`} className="size-4 shrink-0 text-zinc-400" aria-hidden="true" />
                    <span id={`network-devices-bluetooth-row-copy-${index}`} className="min-w-0 flex-1">
                      <span id={`network-devices-bluetooth-row-name-${index}`} className="block truncate text-sm text-zinc-100">
                        {deviceTitle(device)}
                      </span>
                      <span id={`network-devices-bluetooth-row-meta-${index}`} className="mt-0.5 flex flex-wrap gap-1.5 text-xs text-zinc-500">
                        <span id={`network-devices-bluetooth-row-kind-${index}`}>{device.kindLabel}</span>
                        {device.connected ? (
                          <span id={`network-devices-bluetooth-row-connected-${index}`} className="text-sky-300">
                            Connected
                          </span>
                        ) : null}
                        {device.remembered || device.authenticated ? (
                          <span id={`network-devices-bluetooth-row-paired-${index}`}>Paired</span>
                        ) : null}
                      </span>
                    </span>
                    <span id={`network-devices-bluetooth-row-address-${index}`} className="font-mono text-[11px] text-zinc-500">
                      {device.address}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
        <aside id="network-devices-bluetooth-detail" className="min-h-0 overflow-y-auto border-t border-zinc-800 bg-zinc-950/40 min-[680px]:border-l min-[680px]:border-t-0">
          {selected ? (
            <div id="network-devices-bluetooth-detail-body" className="flex flex-col gap-4 px-4 py-4">
              <h2 id="network-devices-bluetooth-detail-name" className="text-sm font-medium text-zinc-100">
                {deviceTitle(selected)}
              </h2>
              <dl id="network-devices-bluetooth-facts" className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1.5 text-xs">
                <dt id="network-devices-bluetooth-fact-kind-label" className="text-zinc-500">
                  Kind
                </dt>
                <dd id="network-devices-bluetooth-fact-kind" className="text-zinc-200">
                  {selected.kindLabel}
                </dd>
                <dt id="network-devices-bluetooth-fact-address-label" className="text-zinc-500">
                  Address
                </dt>
                <dd id="network-devices-bluetooth-fact-address" className="font-mono text-zinc-200">
                  {selected.address || "—"}
                </dd>
                <dt id="network-devices-bluetooth-fact-state-label" className="text-zinc-500">
                  State
                </dt>
                <dd id="network-devices-bluetooth-fact-state" className="text-zinc-200">
                  {[selected.connected ? "Connected" : "Disconnected", selected.authenticated ? "Authenticated" : "", selected.remembered ? "Remembered" : ""]
                    .filter(Boolean)
                    .join(" · ")}
                </dd>
                <dt id="network-devices-bluetooth-fact-seen-label" className="text-zinc-500">
                  Last seen
                </dt>
                <dd id="network-devices-bluetooth-fact-seen" className="text-zinc-200">
                  {selected.lastSeen || "—"}
                </dd>
                <dt id="network-devices-bluetooth-fact-used-label" className="text-zinc-500">
                  Last used
                </dt>
                <dd id="network-devices-bluetooth-fact-used" className="text-zinc-200">
                  {selected.lastUsed || "—"}
                </dd>
              </dl>
            </div>
          ) : (
            <p id="network-devices-bluetooth-detail-empty" className="px-4 py-6 text-sm text-zinc-500">
              Select a device to see its address and last time it was seen.
            </p>
          )}
        </aside>
      </div>
    </div>
  );
}

type LanSort = "state" | "address" | "mac" | "adapter";

function LanPane({
  snapshot,
  error,
  loading,
  onReload,
}: {
  snapshot: LanSnapshot | null;
  error: string | null;
  loading: boolean;
  onReload: () => Promise<void>;
}) {
  const [filter, setFilter] = useState("");
  const [showStale, setShowStale] = useState(true);
  const [showMulticast, setShowMulticast] = useState(false);
  const [showQuiet, setShowQuiet] = useState(false);
  const [showVirtual, setShowVirtual] = useState(false);
  const [selectedPrinter, setSelectedPrinter] = useState<string | null>(null);
  const [selectedNeighbor, setSelectedNeighbor] = useState<string | null>(null);
  const [probe, setProbe] = useState<DeviceProbe | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [probeBusy, setProbeBusy] = useState(false);
  const [wakeBusy, setWakeBusy] = useState(false);
  const [check, setCheck] = useState<NetworkCheck | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [checkBusy, setCheckBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [sort, setSort] = useState<LanSort>("state");
  const [sortDesc, setSortDesc] = useState(false);

  const adapterName = useCallback(
    (index: number) => snapshot?.adapters.find((adapter) => adapter.ifIndex === index)?.name ?? `Interface ${index}`,
    [snapshot],
  );

  const needle = filter.trim().toLowerCase();
  const neighbors = useMemo(() => {
    if (!snapshot) return [];
    const visible = snapshot.neighbors.filter((neighbor) => {
      if (neighbor.multicast && !showMulticast) return false;
      if (neighbor.state === "Stale" && !showStale) return false;
      const loud = neighbor.state === "Reachable" || neighbor.state === "Permanent" || neighbor.state === "Stale";
      if (!loud && !showQuiet) return false;
      if (!needle) return true;
      const printerText = (snapshot?.printers ?? [])
        .filter((printer) => printer.address.toLowerCase() === neighbor.address.toLowerCase())
        .map((printer) => `${printer.name} ${printer.driver}`)
        .join(" ");
      const role = neighborRole(neighbor, snapshot?.printers ?? []);
      const haystack = [neighbor.address, neighbor.mac, neighbor.state, neighbor.family, adapterName(neighbor.interfaceIndex), printerText, role]
        .join(" ")
        .toLowerCase();
      return haystack.includes(needle);
    });
    const direction = sortDesc ? -1 : 1;
    visible.sort((left, right) => {
      const value = (neighbor: LanNeighbor) => {
        if (sort === "address") return neighbor.address;
        if (sort === "mac") return neighbor.mac;
        if (sort === "adapter") return adapterName(neighbor.interfaceIndex);
        return String(stateRank(neighbor.state)).padStart(2, "0") + neighbor.address;
      };
      return value(left).localeCompare(value(right)) * direction;
    });
    return visible;
  }, [adapterName, needle, showMulticast, showQuiet, showStale, snapshot, sort, sortDesc]);

  const toggleSort = (next: LanSort) => {
    if (sort === next) {
      setSortDesc((current) => !current);
      return;
    }
    setSort(next);
    setSortDesc(false);
  };

  const reachable = snapshot?.neighbors.filter((neighbor) => neighbor.state === "Reachable" || neighbor.state === "Permanent").length ?? 0;
  const currentNeighbor =
    snapshot?.neighbors.find((neighbor) => neighborKey(neighbor) === selectedNeighbor) ?? null;

  const diagnose = async (address: string, role: string) => {
    const match = snapshot?.neighbors.find((neighbor) => neighbor.address.toLowerCase() === address.toLowerCase());
    setSelectedNeighbor(match ? neighborKey(match) : null);
    setProbeBusy(true);
    setProbe(null);
    setProbeError(null);
    setNotice(null);
    try {
      setProbe(await networkDevicesDiagnose({ address, role }));
    } catch (caught) {
      setProbeError(messageOf(caught));
    } finally {
      setProbeBusy(false);
    }
  };

  const wake = async (mac: string) => {
    setWakeBusy(true);
    setNotice(null);
    setProbeError(null);
    try {
      setNotice((await networkDevicesWake({ mac })).detail);
    } catch (caught) {
      setProbeError(messageOf(caught));
    } finally {
      setWakeBusy(false);
    }
  };

  const runCheck = async () => {
    setCheckBusy(true);
    setCheck(null);
    setCheckError(null);
    try {
      setCheck(await networkDevicesCheck());
    } catch (caught) {
      setCheckError(messageOf(caught));
    } finally {
      setCheckBusy(false);
    }
  };

  const flushDns = async () => {
    setNotice(null);
    setProbeError(null);
    try {
      setNotice(await networkDevicesFlushDns());
    } catch (caught) {
      setProbeError(messageOf(caught));
    }
  };

  return (
    <div id="network-devices-lan" className="flex min-h-0 flex-1 flex-col">
      <PaneMessage id="network-devices-lan-message" error={error} notice={notice} />
      <div id="network-devices-lan-toolbar" className="flex flex-wrap items-center gap-2 px-4 py-3">
        <div id="network-devices-lan-search-wrap" className="relative min-w-48 flex-1">
          <Search
            id="network-devices-lan-search-icon"
            className="pointer-events-none absolute top-2 left-2 size-4 text-zinc-500"
            aria-hidden="true"
          />
          <input
            id="network-devices-lan-search"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter printers, addresses, or adapters"
            className={cn(INPUT, "w-full pl-8")}
          />
        </div>
        <Button id="network-devices-lan-check" size="sm" variant="outline" disabled={checkBusy} onClick={() => void runCheck()}>
          <Activity id="network-devices-lan-check-icon" className={cn("size-3.5", checkBusy && "animate-pulse")} aria-hidden="true" />
          {checkBusy ? "Checking" : "Check network"}
        </Button>
        <Button id="network-devices-lan-flush" size="sm" variant="outline" onClick={() => void flushDns()}>
          Flush DNS
        </Button>
        <Button id="network-devices-lan-refresh" size="sm" variant="outline" disabled={loading} onClick={() => void onReload()}>
          <RefreshCw id="network-devices-lan-refresh-icon" className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
          Refresh
        </Button>
      </div>
      <div id="network-devices-lan-filters" className="flex flex-wrap items-center gap-4 px-4 pb-2 text-xs text-zinc-400">
        <label id="network-devices-lan-stale-label" className="inline-flex items-center gap-1.5">
          <input
            id="network-devices-lan-stale"
            type="checkbox"
            checked={showStale}
            onChange={(event) => setShowStale(event.target.checked)}
            className="accent-sky-500"
          />
          Show stale
        </label>
        <label id="network-devices-lan-multicast-label" className="inline-flex items-center gap-1.5">
          <input
            id="network-devices-lan-multicast"
            type="checkbox"
            checked={showMulticast}
            onChange={(event) => setShowMulticast(event.target.checked)}
            className="accent-sky-500"
          />
          Show multicast
        </label>
        <label id="network-devices-lan-virtual-label" className="inline-flex items-center gap-1.5">
          <input
            id="network-devices-lan-virtual"
            type="checkbox"
            checked={showVirtual}
            onChange={(event) => setShowVirtual(event.target.checked)}
            className="accent-sky-500"
          />
          Show virtual printers
        </label>
        <label id="network-devices-lan-quiet-label" className="inline-flex items-center gap-1.5">
          <input
            id="network-devices-lan-quiet"
            type="checkbox"
            checked={showQuiet}
            onChange={(event) => setShowQuiet(event.target.checked)}
            className="accent-sky-500"
          />
          Show quiet entries
        </label>
        <span id="network-devices-lan-count" className="text-zinc-500">
          {reachable} reachable · {neighbors.length} shown
        </span>
      </div>
      <CommandPanel
        neighbor={currentNeighbor}
        printers={snapshot?.printers ?? []}
        probe={probe}
        probeError={probeError}
        probeBusy={probeBusy}
        wakeBusy={wakeBusy}
        check={check}
        checkError={checkError}
        onDiagnose={(address, role) => void diagnose(address, role)}
        onWake={(mac) => void wake(mac)}
      />
      <p id="network-devices-lan-hint" className="px-4 pb-3 text-xs text-zinc-500">
        Select a neighbor to ping it, check the ports that device should answer, or send a wake packet. Check network tests the gateway and DNS.
      </p>
      <PrinterSection
        printers={snapshot?.printers ?? []}
        note={snapshot?.printerNote ?? ""}
        needle={needle}
        showVirtual={showVirtual}
        selected={selectedPrinter}
        onSelect={setSelectedPrinter}
        onFind={(address) => setFilter(address)}
        onDiagnose={(address) => void diagnose(address, "printer")}
        diagnosing={probeBusy}
      />
      {snapshot && snapshot.adapters.length > 0 ? (
        <div id="network-devices-lan-adapters" className="grid gap-2 px-4 pb-3 sm:grid-cols-2 xl:grid-cols-3">
          {snapshot.adapters.map((adapter, index) => (
            <AdapterCard
              key={`${adapter.ifIndex}-${adapter.name}`}
              adapter={adapter}
              index={index}
              onCheckGateway={(address) => void diagnose(address, "gateway")}
              diagnosing={probeBusy}
            />
          ))}
        </div>
      ) : null}
      <div id="network-devices-lan-table-wrap" className="min-h-0 flex-1 overflow-auto border-t border-zinc-800">
        {loading && !snapshot ? (
          <p id="network-devices-lan-loading" className="px-4 py-6 text-sm text-zinc-500">
            Reading adapters and neighbors…
          </p>
        ) : null}
        <table id="network-devices-lan-table" className="w-full border-collapse text-left text-sm">
          <thead id="network-devices-lan-head" className="sticky top-0 bg-zinc-950 text-xs text-zinc-400">
            <tr id="network-devices-lan-head-row">
              <th id="network-devices-lan-head-state" className="px-4 py-2 font-medium">
                <button id="network-devices-lan-sort-state" type="button" onClick={() => toggleSort("state")} className="hover:text-zinc-100">
                  State
                </button>
              </th>
              <th id="network-devices-lan-head-address" className="px-2 py-2 font-medium">
                <button id="network-devices-lan-sort-address" type="button" onClick={() => toggleSort("address")} className="hover:text-zinc-100">
                  Address
                </button>
              </th>
              <th id="network-devices-lan-head-mac" className="px-2 py-2 font-medium">
                <button id="network-devices-lan-sort-mac" type="button" onClick={() => toggleSort("mac")} className="hover:text-zinc-100">
                  MAC
                </button>
              </th>
              <th id="network-devices-lan-head-adapter" className="px-2 py-2 font-medium">
                <button id="network-devices-lan-sort-adapter" type="button" onClick={() => toggleSort("adapter")} className="hover:text-zinc-100">
                  Adapter
                </button>
              </th>
            </tr>
          </thead>
          <tbody id="network-devices-lan-body">
            {neighbors.map((neighbor, index) => {
              const role = neighborRole(neighbor, snapshot?.printers ?? []);
              const key = neighborKey(neighbor);
              const selected = key === selectedNeighbor;
              return (
              <tr
                id={`network-devices-lan-row-${index}`}
                key={`${neighbor.family}-${neighbor.address}-${neighbor.mac}-${index}`}
                onClick={() => {
                  setSelectedNeighbor(selected ? null : key);
                  setProbe(null);
                  setProbeError(null);
                }}
                className={cn("cursor-pointer border-t border-zinc-800/80", selected ? "bg-zinc-900" : "hover:bg-zinc-900/60")}
              >
                <td id={`network-devices-lan-state-${index}`} className="px-4 py-2">
                  <span id={`network-devices-lan-state-wrap-${index}`} className="inline-flex items-center gap-2">
                    <span id={`network-devices-lan-state-dot-${index}`} className={cn("size-2 rounded-full", stateClass(neighbor.state))} />
                    <span id={`network-devices-lan-state-text-${index}`} className="text-zinc-200">
                      {neighbor.state}
                    </span>
                    {role ? (
                      <span id={`network-devices-lan-role-${index}`} className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] font-medium text-zinc-300">
                        {role}
                      </span>
                    ) : null}
                  </span>
                </td>
                <td id={`network-devices-lan-address-${index}`} className="px-2 py-2 font-mono text-xs text-zinc-100">
                  <span id={`network-devices-lan-address-text-${index}`}>{neighbor.address}</span>
                  <span id={`network-devices-lan-family-${index}`} className="ml-2 text-[11px] text-zinc-500">
                    {neighbor.family === "ipv6" ? "IPv6" : "IPv4"}
                  </span>
                </td>
                <td id={`network-devices-lan-mac-${index}`} className="px-2 py-2 font-mono text-xs text-zinc-400">
                  {neighbor.mac || "—"}
                </td>
                <td id={`network-devices-lan-adapter-${index}`} className="px-2 py-2 text-xs text-zinc-400">
                  {adapterName(neighbor.interfaceIndex)}
                </td>
              </tr>
              );
            })}
          </tbody>
        </table>
        {snapshot && neighbors.length === 0 ? (
          <p id="network-devices-lan-empty" className="px-4 py-6 text-sm text-zinc-500">
            {needle ? "No neighbors match that filter." : "No neighbors to show. Turn on stale or quiet entries, or refresh after traffic."}
          </p>
        ) : null}
      </div>
    </div>
  );
}

function neighborRole(neighbor: LanNeighbor, printers: NetworkPrinter[]) {
  const printer = printers.some(
    (item) => item.kind !== "virtual" && item.address.toLowerCase() === neighbor.address.toLowerCase(),
  );
  if (printer) return "Printer";
  if (neighbor.router) return "Router";
  return "";
}

function healthLabel(health: string) {
  if (health === "ready") return "Ready";
  if (health === "busy") return "Busy";
  if (health === "warning") return "Needs attention";
  return "Offline";
}

function healthClass(health: string) {
  if (health === "ready") return "bg-emerald-950 text-emerald-300";
  if (health === "busy") return "bg-sky-950 text-sky-300";
  if (health === "warning") return "bg-amber-950 text-amber-300";
  return "bg-red-950 text-red-300";
}

function kindLabel(kind: string) {
  switch (kind) {
    case "network":
      return "Network";
    case "wsd":
      return "WSD";
    case "usb":
      return "USB";
    case "shared":
      return "Shared";
    case "virtual":
      return "Virtual";
    case "file":
      return "File";
    default:
      return "Local";
  }
}

function PrinterSection({
  printers,
  note,
  needle,
  showVirtual,
  selected,
  onSelect,
  onFind,
  onDiagnose,
  diagnosing,
}: {
  printers: NetworkPrinter[];
  note: string;
  needle: string;
  showVirtual: boolean;
  selected: string | null;
  onSelect: (name: string | null) => void;
  onFind: (address: string) => void;
  onDiagnose: (address: string) => void;
  diagnosing: boolean;
}) {
  const visible = printers.filter((printer) => {
    if (printer.kind === "virtual" && !showVirtual) {
      if (!needle) return false;
    }
    if (!needle) return true;
    const haystack = [printer.name, printer.driver, printer.port, printer.address, printer.location, printer.status, printer.diagnosis, printer.kind]
      .join(" ")
      .toLowerCase();
    return haystack.includes(needle);
  });
  const attention = visible.filter((printer) => printer.health === "offline" || printer.health === "warning").length;
  const current = visible.find((printer) => printer.name === selected) ?? null;

  return (
    <section id="network-devices-printers" className="flex flex-col gap-2 px-4 pb-3">
      <div id="network-devices-printers-heading" className="flex items-center gap-2">
        <Printer id="network-devices-printers-icon" className="size-3.5 text-zinc-400" aria-hidden="true" />
        <h2 id="network-devices-printers-title" className="text-sm font-medium text-zinc-200">
          Printers
        </h2>
        <span id="network-devices-printers-count" className="text-xs text-zinc-500">
          {attention > 0 ? `${attention} need attention · ${visible.length} shown` : `${visible.length} shown`}
        </span>
      </div>
      {note ? (
        <p id="network-devices-printers-note" className="rounded-md border border-amber-900/60 bg-amber-950/30 px-3 py-2 text-sm text-amber-200">
          {note}
        </p>
      ) : null}
      {visible.length === 0 && !note ? (
        <p id="network-devices-printers-empty" className="text-sm text-zinc-500">
          {needle
            ? "No printers match that filter."
            : printers.length > 0
              ? "Only virtual printers are installed. Turn on Show virtual printers to see them."
              : "No printers are installed on this PC."}
        </p>
      ) : null}
      <ul id="network-devices-printers-list" className="flex max-h-72 flex-col overflow-y-auto rounded-md border border-zinc-800">
        {visible.map((printer, index) => {
          const active = printer.name === selected;
          return (
            <li id={`network-devices-printer-item-${index}`} key={`${printer.name}-${printer.port}`} className="border-b border-zinc-800/80 last:border-b-0">
              <button
                id={`network-devices-printer-row-${index}`}
                type="button"
                onClick={() => onSelect(active ? null : printer.name)}
                className={cn("flex w-full items-start gap-3 px-3 py-2 text-left", active ? "bg-zinc-800/80" : "hover:bg-zinc-900")}
              >
                <Printer id={`network-devices-printer-icon-${index}`} className="mt-0.5 size-4 shrink-0 text-zinc-400" aria-hidden="true" />
                <span id={`network-devices-printer-copy-${index}`} className="min-w-0 flex-1">
                  <span id={`network-devices-printer-title-${index}`} className="flex flex-wrap items-center gap-2">
                    <span id={`network-devices-printer-name-${index}`} className="truncate text-sm text-zinc-100">
                      {printer.name}
                    </span>
                    {printer.isDefault ? (
                      <span id={`network-devices-printer-default-${index}`} className="text-[10px] text-zinc-500">
                        Default
                      </span>
                    ) : null}
                    <span id={`network-devices-printer-health-${index}`} className={cn("rounded px-1.5 py-0.5 text-[10px] font-medium", healthClass(printer.health))}>
                      {healthLabel(printer.health)}
                    </span>
                    <span id={`network-devices-printer-kind-${index}`} className="text-[10px] text-zinc-500">
                      {kindLabel(printer.kind)}
                    </span>
                  </span>
                  <span id={`network-devices-printer-diagnosis-${index}`} className="mt-0.5 block text-xs text-zinc-400">
                    {printer.diagnosis}
                  </span>
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      {current ? (
        <div id="network-devices-printer-detail" className="grid gap-2 rounded-md border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs sm:grid-cols-2">
          <p id="network-devices-printer-detail-status" className="text-zinc-300 sm:col-span-2">
            {current.status}
            {current.jobs > 0 ? ` · ${current.jobs} ${current.jobs === 1 ? "job" : "jobs"} waiting` : ""}
          </p>
          <p id="network-devices-printer-detail-port" className="text-zinc-400">
            <span id="network-devices-printer-detail-port-label" className="text-zinc-500">
              Port{" "}
            </span>
            <span id="network-devices-printer-detail-port-value" className="font-mono text-zinc-200">
              {current.port || "—"}
            </span>
          </p>
          <p id="network-devices-printer-detail-address" className="text-zinc-400">
            <span id="network-devices-printer-detail-address-label" className="text-zinc-500">
              Address{" "}
            </span>
            <span id="network-devices-printer-detail-address-value" className="font-mono text-zinc-200">
              {current.address || "—"}
            </span>
          </p>
          <p id="network-devices-printer-detail-driver" className="truncate text-zinc-400">
            <span id="network-devices-printer-detail-driver-label" className="text-zinc-500">
              Driver{" "}
            </span>
            {current.driver || "—"}
          </p>
          <p id="network-devices-printer-detail-seen" className="text-zinc-400">
            <span id="network-devices-printer-detail-seen-label" className="text-zinc-500">
              On the LAN{" "}
            </span>
            {current.neighborState || "No recent contact"}
          </p>
          {current.location ? (
            <p id="network-devices-printer-detail-location" className="text-zinc-400 sm:col-span-2">
              <span id="network-devices-printer-detail-location-label" className="text-zinc-500">
                Location{" "}
              </span>
              {current.location}
            </p>
          ) : null}
          {current.address ? (
            <div id="network-devices-printer-detail-actions" className="flex flex-wrap gap-2 sm:col-span-2">
              <Button
                id="network-devices-printer-diagnose"
                size="xs"
                variant="outline"
                disabled={diagnosing}
                onClick={() => onDiagnose(current.address)}
              >
                {diagnosing ? "Diagnosing" : "Diagnose"}
              </Button>
              <Button id="network-devices-printer-find" size="xs" variant="outline" onClick={() => onFind(current.address)}>
                Show {current.address} in the neighbor list
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}

function AdapterCard({
  adapter,
  index,
  onCheckGateway,
  diagnosing,
}: {
  adapter: NetworkAdapter;
  index: number;
  onCheckGateway: (address: string) => void;
  diagnosing: boolean;
}) {
  const Icon = adapterIcon(adapter.kind);
  return (
    <article id={`network-devices-adapter-${index}`} className="flex flex-col gap-1 rounded-md border border-zinc-800 bg-zinc-950 px-3 py-2">
      <div id={`network-devices-adapter-heading-${index}`} className="flex items-center gap-2">
        <Icon id={`network-devices-adapter-icon-${index}`} className="size-3.5 text-zinc-400" aria-hidden="true" />
        <h3 id={`network-devices-adapter-name-${index}`} className="min-w-0 flex-1 truncate text-sm text-zinc-100">
          {adapter.name || "Adapter"}
        </h3>
        <span
          id={`network-devices-adapter-status-${index}`}
          className={cn("text-xs", adapter.status === "Up" ? "text-emerald-400" : "text-zinc-500")}
        >
          {adapter.status}
        </span>
      </div>
      <p id={`network-devices-adapter-kind-${index}`} className="text-xs text-zinc-500">
        {[adapterKindLabel(adapter.kind), adapter.speed, adapter.mtu ? `MTU ${adapter.mtu}` : ""].filter(Boolean).join(" · ")}
      </p>
      {adapter.addresses.length > 0 ? (
        <p id={`network-devices-adapter-addresses-${index}`} className="truncate font-mono text-[11px] text-zinc-300">
          {adapter.addresses.join("  ")}
        </p>
      ) : null}
      <p id={`network-devices-adapter-meta-${index}`} className="truncate text-[11px] text-zinc-500">
        {[adapter.mac ? `MAC ${adapter.mac}` : "", adapter.gateway ? `Gateway ${adapter.gateway}` : "", adapter.dnsSuffix]
          .filter(Boolean)
          .join(" · ") || adapter.description}
      </p>
      {(adapter.dnsServers ?? []).length > 0 ? (
        <p id={`network-devices-adapter-dns-${index}`} className="truncate font-mono text-[11px] text-zinc-400">
          DNS {(adapter.dnsServers ?? []).join("  ")}
        </p>
      ) : null}
      {adapter.gateway ? (
        <div id={`network-devices-adapter-actions-${index}`}>
          <Button
            id={`network-devices-adapter-diagnose-${index}`}
            size="xs"
            variant="outline"
            disabled={diagnosing}
            onClick={() => onCheckGateway(adapter.gateway)}
          >
            Diagnose gateway
          </Button>
        </div>
      ) : null}
    </article>
  );
}

function neighborKey(neighbor: LanNeighbor) {
  return `${neighbor.address}|${neighbor.mac}`;
}

function diagnoseRole(neighbor: LanNeighbor, printers: NetworkPrinter[]) {
  if (neighborRole(neighbor, printers) === "Printer") return "printer";
  if (neighbor.router) return "gateway";
  return "neighbor";
}

function canWake(mac: string) {
  const hex = mac.replace(/[^0-9a-fA-F]/g, "");
  if (hex.length !== 12 || /^0+$/.test(hex)) return false;
  return (Number.parseInt(hex.slice(0, 2), 16) & 1) === 0;
}

function CommandPanel({
  neighbor,
  printers,
  probe,
  probeError,
  probeBusy,
  wakeBusy,
  check,
  checkError,
  onDiagnose,
  onWake,
}: {
  neighbor: LanNeighbor | null;
  printers: NetworkPrinter[];
  probe: DeviceProbe | null;
  probeError: string | null;
  probeBusy: boolean;
  wakeBusy: boolean;
  check: NetworkCheck | null;
  checkError: string | null;
  onDiagnose: (address: string, role: string) => void;
  onWake: (mac: string) => void;
}) {
  const role = neighbor ? diagnoseRole(neighbor, printers) : "";
  const showNeighbor = neighbor && !neighbor.multicast;
  if (!showNeighbor && !probe && !probeBusy && !probeError && !check && !checkError) return null;
  return (
    <div id="network-devices-commands" className="mx-4 mb-3 flex flex-col gap-2 rounded-md border border-zinc-800 bg-zinc-950 px-3 py-2">
      {showNeighbor ? (
        <div id="network-devices-command-target" className="flex flex-wrap items-center gap-2">
          <span id="network-devices-command-address" className="font-mono text-xs text-zinc-100">
            {neighbor.address}
          </span>
          {neighbor.mac ? (
            <span id="network-devices-command-mac" className="font-mono text-[11px] text-zinc-500">
              {neighbor.mac}
            </span>
          ) : null}
          <Button
            id="network-devices-command-diagnose"
            size="xs"
            variant="outline"
            disabled={probeBusy}
            onClick={() => onDiagnose(neighbor.address, role)}
          >
            <Activity id="network-devices-command-diagnose-icon" className="size-3" aria-hidden="true" />
            {probeBusy ? "Diagnosing" : "Diagnose"}
          </Button>
          {canWake(neighbor.mac) ? (
            <Button
              id="network-devices-command-wake"
              size="xs"
              variant="outline"
              disabled={wakeBusy}
              onClick={() => onWake(neighbor.mac)}
            >
              <Zap id="network-devices-command-wake-icon" className="size-3" aria-hidden="true" />
              {wakeBusy ? "Sending" : "Wake"}
            </Button>
          ) : null}
        </div>
      ) : null}
      {probeError ? (
        <p id="network-devices-command-error" className="text-sm text-red-300">
          {probeError}
        </p>
      ) : null}
      {probeBusy && !probe ? (
        <p id="network-devices-probe-busy" className="text-sm text-zinc-400">
          Pinging and checking ports…
        </p>
      ) : null}
      {probe ? (
        <div id="network-devices-probe" className="flex flex-col gap-1">
          <p id="network-devices-probe-summary" className="text-sm text-zinc-200">
            {probe.summary}
          </p>
          <p id="network-devices-probe-ping" className="text-xs text-zinc-400">
            {probe.name ? `${probe.name} · ` : ""}
            {probe.ping.note}
            {probe.ping.sent > 0 && probe.ping.received > 0
              ? ` Min ${probe.ping.minMs} ms, max ${probe.ping.maxMs} ms.`
              : ""}
          </p>
          {probe.route ? (
            <p id="network-devices-probe-route" className="text-xs text-zinc-400">
              {probe.route}
            </p>
          ) : null}
          {probe.ports.length > 0 ? (
            <ul id="network-devices-probe-ports" className="flex flex-wrap gap-1.5">
              {probe.ports.map((port) => (
                <li
                  id={`network-devices-probe-port-${port.port}`}
                  key={port.port}
                  className={cn(
                    "rounded px-1.5 py-0.5 text-[10px] font-medium",
                    port.open ? "bg-emerald-950 text-emerald-300" : "bg-zinc-800 text-zinc-500",
                  )}
                >
                  {port.label} {port.port}
                  {port.open ? "" : " closed"}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}
      {checkError ? (
        <p id="network-devices-check-error" className="text-sm text-red-300">
          {checkError}
        </p>
      ) : null}
      {check ? (
        <div id="network-devices-check" className="flex flex-col gap-1">
          <p id="network-devices-check-summary" className="text-sm text-zinc-200">
            {check.summary}
          </p>
          <ul id="network-devices-check-list" className="flex flex-col gap-0.5">
            {check.gateways.map((gateway, index) => (
              <li id={`network-devices-check-gateway-${index}`} key={`gateway-${gateway.adapter}-${gateway.address}`} className="text-xs text-zinc-400">
                <span id={`network-devices-check-gateway-name-${index}`} className="text-zinc-300">
                  {gateway.adapter}
                </span>
                {` gateway ${gateway.address}: ${gateway.ping.note}`}
              </li>
            ))}
            {check.dns.map((server, index) => (
              <li id={`network-devices-check-dns-${index}`} key={`dns-${server.adapter}-${server.address}`} className="text-xs text-zinc-400">
                <span id={`network-devices-check-dns-name-${index}`} className="text-zinc-300">
                  {server.adapter}
                </span>
                {` DNS ${server.address}: ${server.detail}`}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
