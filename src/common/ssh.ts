import { invoke } from '@tauri-apps/api/core';
import type { Connection } from '@/store';
import { vaultErrorKey } from './vault';

export const testSshConnection = async ({ host, port, username, secretId }: Connection) => {
  await invoke('ssh_test_connection', { args: { host, port, username, secretId } });
};

export const sshErrorText = (
  error: unknown,
  t: (key: string, values?: Record<string, string>) => string,
) => {
  const message = error instanceof Error ? error.message : String(error);
  const [code, ...parts] = message.split(': ');
  const detail = parts.join(': ');
  switch (code) {
    case 'AUTH_FAILED':
      return t('ssh.unAuthorized');
    case 'HOST_KEY_CHANGED':
      return t('ssh.hostKeyChanged', { path: detail });
    case 'REQUEST_DENIED':
      return t('ssh.requestDenied', { request: detail });
    case 'SSH_CONNECT_TIMEOUT':
      return t('ssh.connectTimeout', { target: detail });
    case 'SSH_CREDENTIAL_MISSING':
      return t('sessions.credentialMissing');
    case 'SSH_KEY_UNSUPPORTED':
      return t('sessions.keyUnsupported');
    default: {
      const key = vaultErrorKey(code, 'sessions.connectionError');
      return t(key, { detail: detail || message });
    }
  }
};
