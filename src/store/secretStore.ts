import { defineStore } from 'pinia';
import { loadSecretsDataSource } from '../dataSource';

const secretDataSource = loadSecretsDataSource();

export enum SecretType {
  SSH_KEY = 'SSH_KEY',
  PASSWORD = 'PASSWORD',
  KEY_PASSPHRASE = 'KEY_PASSPHRASE',
  OTP_SEED = 'OTP_SEED',
}

type SecretRef = {
  id: string;
  kind: SecretType;
  createdAt: number;
};

export const keychainTypeLabels: Record<SecretType, string> = {
  [SecretType.PASSWORD]: 'home.password',
  [SecretType.SSH_KEY]: 'home.sshKey',
  [SecretType.KEY_PASSPHRASE]: 'sshAuth.passphrase',
  [SecretType.OTP_SEED]: 'sshAuth.oneTimeCode',
};

export type OtpKind = 'totp' | 'hotp';

export type Secret = {
  id: string;
  name: string;
  type: SecretType;
  username: string;
  secretRef: SecretRef;
  hasPassphrase?: boolean;
  otpKind?: OtpKind | null;
};

export type KeychainInput = {
  importFile?: boolean;
  id?: string;
  name: string;
  type: SecretType;
  username: string;
  passphrase?: string;
  clearPassphrase?: boolean;
  otp?: { kind: OtpKind; seed: string; counter?: number };
  clearOtp?: boolean;
  material?:
    | { kind: SecretType.PASSWORD; password: string }
    | { kind: SecretType.SSH_KEY; privateKey: string; publicKey?: string }
    | { kind: SecretType.KEY_PASSPHRASE; passphrase: string };
};

export const useSecretStore = defineStore('secretStore', {
  state: () => ({ secrets: [] as Secret[] }),
  actions: {
    async loadSecrets() {
      this.secrets = await secretDataSource.getSecrets();
    },
    upsertSecret(saved: Secret) {
      const index = this.secrets.findIndex(entry => entry.id === saved.id);
      if (index < 0) this.secrets.push(saved);
      else this.secrets[index] = saved;
    },
    async removeSecret(secret: Secret) {
      await secretDataSource.removeSecret(secret.id);
      this.secrets = this.secrets.filter(entry => entry.id !== secret.id);
    },
  },
});
