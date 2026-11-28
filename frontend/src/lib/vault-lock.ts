export const MIN_VAULT_LOCK_MINUTES = 1;
export const MAX_VAULT_LOCK_MINUTES = 7 * 24 * 60;
export const DEFAULT_VAULT_LOCK_MINUTES = 12 * 60;

export function clampVaultLockMinutes(minutes: number) {
  if (!Number.isFinite(minutes)) {
    return DEFAULT_VAULT_LOCK_MINUTES;
  }
  const rounded = Math.round(minutes);
  if (rounded < MIN_VAULT_LOCK_MINUTES || rounded > MAX_VAULT_LOCK_MINUTES) {
    return DEFAULT_VAULT_LOCK_MINUTES;
  }
  return rounded;
}
