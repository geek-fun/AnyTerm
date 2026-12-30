import { invoke } from '@tauri-apps/api/core';

export type VaultMode = 'standard' | 'hardened';

export type VaultStatus = {
  mode: VaultMode;
  locked: boolean;
  needsSetup: boolean;
  hasPassphrase: boolean;
  recoveryAvailable: boolean;
  recoverySavedAt: number | null;
  autoLock: boolean;
  autoUnlockError: string | null;
  keychainCleanupPending: boolean;
};

export const setupVault = (mode: VaultMode, passphrase: string) =>
  invoke<VaultStatus>('vault_setup', { mode, passphrase });
export const saveRecoveryKey = () => invoke<VaultStatus | null>('vault_save_recovery');
export const verifyRecoveryKey = () => invoke<VaultStatus | null>('vault_verify_recovery');
export const recoverVault = (passphrase: string) =>
  invoke<VaultStatus | null>('vault_recover', { passphrase });
export const retryVaultDevice = () => invoke<VaultStatus>('vault_retry_device');
export const setVaultAutoLock = (enabled: boolean) =>
  invoke<VaultStatus>('vault_set_auto_lock', { enabled });
export const getVaultStatus = () => invoke<VaultStatus>('vault_status');
export const unlockVault = (passphrase: string) =>
  invoke<VaultStatus>('vault_unlock', { passphrase });
export const lockVault = () => invoke<VaultStatus>('vault_lock');
export const changeVaultMode = (mode: VaultMode, passphrase?: string, currentPassphrase?: string) =>
  invoke<VaultStatus>('vault_change_mode', { mode, passphrase, currentPassphrase });
export const retryVaultKeychainCleanup = () => invoke<VaultStatus>('vault_retry_keychain_cleanup');

const errorKeys: Record<string, string> = {
  VAULT_ALREADY_CONFIGURED: 'vault.exists',
  VAULT_INVALID_RECOVERY: 'vault.invalidRecovery',
  VAULT_PASSWORD_LENGTH: 'vault.passphraseHelp',
  VAULT_FILE_ERROR: 'vault.fileError',
  VAULT_FILE_EXISTS: 'vault.fileExists',
  VAULT_LOCKED: 'vault.lockedHelp',
  VAULT_KEYCHAIN_UNAVAILABLE: 'vault.keychainUnavailable',
  VAULT_INVALID_PASSPHRASE: 'vault.invalidPassphrase',
  VAULT_UNAVAILABLE: 'vault.unavailable',
  STORAGE_SCHEMA_UNSUPPORTED: 'vault.unsupportedSchema',
};

export const vaultErrorKey = (error: unknown, fallback: string) =>
  errorKeys[error instanceof Error ? error.message : String(error)] ?? fallback;
