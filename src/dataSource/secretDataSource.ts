import { invoke, isTauri } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import type { KeychainInput, Secret } from '@/store';

const getSecrets = () => (isTauri() ? invoke<Secret[]>('list_keychains') : Promise.resolve([]));

export const saveKeychain = (keychain: KeychainInput) =>
  invoke<Secret>('save_keychain', { keychain: { ...keychain, id: keychain.id ?? ulid() } });

export const revealKeychainPassword = (saved: Secret, passphrase: string) =>
  invoke<string>('reveal_keychain_password', {
    id: saved.id,
    expectedSecretId: saved.secretRef.id,
    passphrase,
  });

const removeSecret = (id: string) => invoke<void>('remove_keychain', { id });

export const loadSecretsDataSource = () => ({
  removeSecret,
  getSecrets,
});
