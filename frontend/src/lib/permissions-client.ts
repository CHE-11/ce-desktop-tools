import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  PermissionBlockEvent,
  PermissionCapability,
  PermissionCapabilityTarget,
  PermissionRule,
  PermissionRulesState,
} from "../../../types/permissions";

export function permissionsList() {
  return invoke<PermissionCapability[]>("permissions_list");
}

export function permissionsSetCapability(capability: string, target: PermissionCapabilityTarget, allowed: boolean) {
  return invoke<void>("permissions_set_capability", { capability, target, allowed });
}

export function permissionsSetApp(capability: string, key: string, allowed: boolean) {
  return invoke<void>("permissions_set_app", { capability, key, allowed });
}

export function permissionsRules() {
  return invoke<PermissionRulesState>("permissions_rules");
}

export function permissionsSaveRule(rule: PermissionRule) {
  return invoke<PermissionRulesState>("permissions_save_rule", { rule });
}

export function permissionsDeleteRule(id: string) {
  return invoke<PermissionRulesState>("permissions_delete_rule", { id });
}

export function permissionsActivity() {
  return invoke<PermissionBlockEvent[]>("permissions_activity");
}

export function onPermissionsBlocked(handler: (event: PermissionBlockEvent) => void) {
  return listen<PermissionBlockEvent>("permissions-blocked", (event) => handler(event.payload));
}
