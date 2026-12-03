import { defineStore } from 'pinia';
import { loadSecretsDataSource } from '../dataSource';

const secretDataSource = loadSecretsDataSource();

export enum SecretType {
  SSH_KEY = 'SSH_KEY',
  PASSWORD = 'PASSWORD',
}

type SecretRef = {
  id: string;
  kind: SecretType;
  createdAt: number;
};

export type Secret = {
  id: string;
  name: string;
  type: SecretType;
  username: string;
  secretRef: SecretRef;
};

export type KeychainInput = {
  id?: string;
  name: string;
  type: SecretType;
  username: string;
  material?:
    | { kind: SecretType.PASSWORD; password: string }
    | { kind: SecretType.SSH_KEY; privateKey: string; publicKey?: string };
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
