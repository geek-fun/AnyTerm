export type RsaMode = 'off' | 'encrypted' | 'loginOnly';

export type DesktopTerminationReason =
  | 'userDisconnect'
  | 'localTakeover'
  | 'serverEnded'
  | 'tunnelLost'
  | 'permissionRevoked'
  | 'networkLoss'
  | 'authFailed'
  | 'unknown';

export type DesktopTerminationInfo = {
  reason: DesktopTerminationReason;
  retryable: boolean;
  detail: string;
};

// Tauri can resolve the open command before the final channel event is delivered.
export const terminationFromError = (code: string): DesktopTerminationInfo | undefined => {
  const prefix = 'DESKTOP_TERMINATED:';
  if (!code.startsWith(prefix)) return;
  const reason = code.slice(prefix.length);
  switch (reason) {
    case 'localTakeover':
    case 'serverEnded':
    case 'permissionRevoked':
    case 'userDisconnect':
    case 'networkLoss':
    case 'tunnelLost':
    case 'authFailed':
    case 'unknown':
      return {
        reason,
        detail: reason,
        retryable: reason === 'networkLoss' || reason === 'tunnelLost',
      };
  }
};

export type DesktopDiagnostics = {
  latencyMs: number | null;
  bytesPerSec: number | null;
  fps: number | null;
};

export type Profile = {
  id: string;
  name: string;
  protocol: 'vnc' | 'rdp';
  host: string;
  port: number;
  username: string;
  resolution: string;
  sshHostId: string | null;
  keychainId: string | null;
  tls: boolean;
  preferences: { rsa: RsaMode; sound: boolean; span: boolean; viewOnly?: boolean };
};

export type Target = Profile & {
  sshSession: string | null;
  password: string;
  microphone: boolean;
  folder: string | null;
  trust: string | null;
  viewOnly?: boolean;
};

export const blank = (): Profile => ({
  id: '',
  name: '',
  protocol: 'vnc',
  host: '',
  port: 5900,
  username: '',
  resolution: '1600x900',
  sshHostId: null,
  keychainId: null,
  tls: true,
  preferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
});
