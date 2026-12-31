import { invoke, isTauri } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';

export type AccountStatus = {
  handle?: string;
  accountId?: string;
  email?: string;
  signedIn: boolean;
  signingIn: boolean;
  ultimate: boolean;
  expiresAt: string | null;
  error: string | null;
};

export const PLATFORM_ACCOUNT_ENABLED = false;

export const accountStatus = shallowRef<AccountStatus>();
let lastRequest = 0;

export const refreshAccount = async (force = false) => {
  if (!PLATFORM_ACCOUNT_ENABLED || !isTauri()) return;
  const request = ++lastRequest;
  const status = await invoke<AccountStatus>('get_anyterm_account', { force });
  if (request === lastRequest) accountStatus.value = status;
};

export const accountErrorKey = (error: unknown) => {
  const message = error instanceof Error ? error.message : String(error);
  const keys: Record<string, string> = {
    ACCOUNT_SIGN_IN_REQUIRED: 'account.signInRequired',
    ACCOUNT_DEVICE_LIMIT: 'account.deviceLimit',
    ACCOUNT_BROWSER_UNAVAILABLE: 'account.browserUnavailable',
  };
  return keys[message] ?? 'account.unavailable';
};
