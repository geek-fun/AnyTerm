export type RsaMode = 'off' | 'encrypted' | 'loginOnly';

export type DesktopTerminationReason =
  | 'userDisconnect'
  | 'localTakeover'
  | 'serverEnded'
  | 'tunnelLost'
  | 'entitlementExpired'
  | 'permissionRevoked'
  | 'networkLoss'
  | 'authFailed'
  | 'unknown';

export type DesktopTerminationInfo = {
  reason: DesktopTerminationReason;
  retryable: boolean;
  detail: string;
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
