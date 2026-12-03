import { invoke } from '@tauri-apps/api/core';

export type VaultMode = 'standard' | 'hardened';

export type VaultStatus = {
  mode: VaultMode;
  locked: boolean;
  keychainCleanupPending: boolean;
};

export const getVaultStatus = () => invoke<VaultStatus>('vault_status');
export const unlockVault = (passphrase: string) =>
  invoke<VaultStatus>('vault_unlock', { passphrase });
export const lockVault = () => invoke<VaultStatus>('vault_lock');
export const changeVaultMode = (mode: VaultMode, passphrase?: string) =>
  invoke<VaultStatus>('vault_change_mode', { mode, passphrase });
export const retryVaultKeychainCleanup = () => invoke<VaultStatus>('vault_retry_keychain_cleanup');

const errorKeys: Record<string, string> = {
  VAULT_LOCKED: 'vault.lockedHelp',
  VAULT_KEYCHAIN_UNAVAILABLE: 'vault.keychainUnavailable',
  VAULT_INVALID_PASSPHRASE: 'vault.invalidPassphrase',
  VAULT_UNAVAILABLE: 'vault.unavailable',
  STORAGE_SCHEMA_UNSUPPORTED: 'vault.unsupportedSchema',
};

export const vaultErrorKey = (error: unknown, fallback: string) =>
  errorKeys[error instanceof Error ? error.message : String(error)] ?? fallback;
