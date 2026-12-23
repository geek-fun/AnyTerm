import { refreshAccount } from '@/common/account';
import { invoke } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';

export type AccountPage = 'login' | 'register' | 'reset' | 'manage' | 'replace' | 'consent';
export type MobileIdentity = { handle: string; accountId: string; email: string };
export type MobileProviders = { apple: boolean; google: boolean };
export type AuthResult =
  | MobileIdentity
  | { confirmation: string; model: string; deviceClass: 'phone' | 'tablet' }
  | { registration: string };

export const accountPage = shallowRef<AccountPage | null>(null);
export const openAccount = (page: AccountPage = 'manage') => {
  accountPage.value = page;
};

export const accountRequest = <T>(action: string, fields: Record<string, unknown> = {}) =>
  invoke<T>('mobile_account', {
    request: { action, ...fields },
  });

export const signOutMobile = async (handle?: string) => {
  if (!handle) throw new Error('ACCOUNT_SIGN_IN_REQUIRED');
  await invoke('sign_out_anyterm', { handle });
  await refreshAccount();
};
