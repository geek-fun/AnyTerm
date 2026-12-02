import { invoke } from '@tauri-apps/api/core';
import type { Connection, Secret } from '@/store';
import { SecretType } from '@/store';

export const sshCredentials = (connection: Connection, secret?: Secret) => {
  if (secret?.type === SecretType.SSH_KEY) throw new Error('SSH_KEY_UNSUPPORTED');
  const username = secret?.username || connection.username;
  if (!username || secret?.password === undefined) throw new Error('SSH_CREDENTIAL_MISSING');
  return { host: connection.host, port: connection.port, username, password: secret.password };
};

export const testSshConnection = async (connection: Connection, secret?: Secret) => {
  await invoke('ssh_test_connection', { args: sshCredentials(connection, secret) });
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
    default:
      return t('sessions.connectionError', { detail: detail || message });
  }
};
