import { shallowRef } from 'vue';
import { Channel, invoke } from '@tauri-apps/api/core';
import { isIOS, usePlatform } from '@/composables/usePlatform';
import type { Connection } from '@/store';
import { vaultErrorKey } from './vault';

export type SshChallenge = { id: string; target: string } & (
  | { kind: 'passphrase'; retry: boolean }
  | { kind: 'password' }
  | { kind: 'hostKey'; fingerprint: string }
  | {
      kind: 'keyboardInteractive';
      name: string;
      instructions: string;
      prompts: { label: string; echo: boolean }[];
      otpAvailable: boolean;
    }
);

type SshAnswer = { values: string[]; otpIndex?: number };

type VisibleChallenge = SshChallenge & { returnFocus?: HTMLElement };
export const sshChallenges = shallowRef<VisibleChallenge[]>([]);

const removeChallenge = (id: string) => {
  sshChallenges.value = sshChallenges.value.filter(challenge => challenge.id !== id);
};

export const answerSshChallenge = async (id: string, answer: SshAnswer | null) => {
  await invoke('ssh_auth_answer', { id, answer });
  removeChallenge(id);
};

export const createSshAuthentication = (returnFocus?: HTMLElement) => {
  const onAuth = new Channel<SshChallenge>();
  const ids = new Set<string>();
  let closed = false;
  const dismiss = (id: string) => {
    removeChallenge(id);
    void invoke('ssh_auth_answer', { id, answer: null }).catch(() => {});
  };
  onAuth.onmessage = challenge => {
    if (closed) {
      dismiss(challenge.id);
      return;
    }
    ids.add(challenge.id);
    sshChallenges.value = [...sshChallenges.value, { ...challenge, returnFocus }];
  };
  const finish = () => {
    closed = true;
    ids.forEach(removeChallenge);
    (onAuth as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();
  };
  const cancel = () => {
    closed = true;
    sshChallenges.value
      .filter(challenge => ids.has(challenge.id))
      .forEach(challenge => dismiss(challenge.id));
  };
  return { onAuth, finish, cancel };
};

export const testSshConnection = async (connection: Connection, onAuth: Channel<SshChallenge>) => {
  return invoke<string | null>('ssh_test_connection', {
    args: connection,
    connectionId: connection.id ?? null,
    onAuth,
  });
};

export const pickSshKeyFile = () => invoke<string | null>('ssh_pick_key_file');

export type AgentIdentity = { fingerprint: string; comment: string };
export const listSshAgentIdentities = (socket: string) =>
  invoke<AgentIdentity[]>('ssh_agent_identities', { socket: socket.trim() || null });

const authErrors: Record<string, string> = {
  SSH_USERNAME_REQUIRED: 'usernameRequired',
  SSH_DESKTOP_AUTH: 'desktopOnly',
  SSH_KEY_FILE_INVALID: 'keyFileInvalid',
  SSH_KEY_INVALID: 'keyInvalid',
  SSH_AGENT_UNAVAILABLE: 'agentUnavailable',
  SSH_AGENT_EMPTY: 'agentEmpty',
  SSH_AGENT_IDENTITY_MISSING: 'agentIdentityMissing',
  SSH_AGENT_SIGN_FAILED: 'agentSignFailed',
  SSH_TARGET_CHANGED: 'targetChanged',
  SSH_AUTH_CANCELLED: 'cancelled',
  SSH_AUTH_EXPIRED: 'expired',
  SSH_OTP_INVALID: 'otpInvalid',
};

export const sshErrorText = (
  error: unknown,
  t: (key: string, values?: Record<string, string>) => string,
): string => {
  const message = error instanceof Error ? error.message : String(error);
  const hop = /^SSH hop (\d+) \((.+)\): (.+)$/s.exec(message);
  if (hop) {
    return t('forwarding.jumpAuthFailed', { jump: hop[2], detail: sshErrorText(hop[3], t) });
  }
  const [code, ...parts] = message.split(': ');
  const detail = parts.join(': ');
  if (Object.prototype.hasOwnProperty.call(authErrors, code))
    return t(`sshAuth.${authErrors[code]}`);
  // Darwin reports EHOSTUNREACH for routing failures and local network privacy blocks.
  if (code === 'SSH_CONNECT_FAILED' && detail.endsWith('(os error 65)')) {
    if (isIOS) return t('ssh.iosUnreachable');
    if (usePlatform().isMac.value) return t('ssh.macUnreachable');
  }
  switch (code) {
    case 'SSH_JUMP_CYCLE':
      return t('forwarding.jumpCycle');
    case 'SSH_JUMP_AUTH_FAILED': {
      const [jump, ...reason] = detail.split(' | ');
      return t('forwarding.jumpAuthFailed', { jump, detail: sshErrorText(reason.join(' | '), t) });
    }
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
    default: {
      const key = vaultErrorKey(code, 'sessions.connectionError');
      return t(key, { detail: detail || message });
    }
  }
};
