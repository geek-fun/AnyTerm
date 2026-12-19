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
  preferences: { rsa: 'off' | 'encrypted' | 'loginOnly'; sound: boolean; span: boolean };
};

export type Target = Profile & {
  sshSession: string | null;
  password: string;
  microphone: boolean;
  folder: string | null;
  trust: string | null;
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
  preferences: { rsa: 'off', sound: false, span: false },
});
