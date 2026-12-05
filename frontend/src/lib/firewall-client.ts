import { invoke } from "@tauri-apps/api/core";
import type { FirewallRule } from "../../../types/firewall";

export function firewallRules() {
  return invoke<FirewallRule[]>("firewall_rules");
}

export function firewallSave(rule: FirewallRule) {
  return invoke<FirewallRule>("firewall_save", { rule });
}

export function firewallDelete(name: string) {
  return invoke<void>("firewall_delete", { name });
}
