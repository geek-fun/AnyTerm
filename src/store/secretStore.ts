import { defineStore } from 'pinia';
import { ulid } from 'ulidx';
import { loadSecretsDataSource } from '../dataSource';

const secretDataSource = loadSecretsDataSource();
export enum SecretType {
  SSH_KEY = 'SSH_KEY',
  PASSWORD = 'PASSWORD',
}
export type Secret = {
  id?: string;
  name: string;
  type: SecretType;
  priKey?: string;
  pubKey?: string;
  username?: string;
  password?: string;
};

export const useSecretStore = defineStore('secretStore', {
  state: (): {
    secrets: Secret[];
  } => {
    return {
      secrets: [],
    };
  },
  persist: true,
  actions: {
    async loadSecrets() {
      const secrets = (await secretDataSource.getSecrets()) || this.secrets;
      this.secrets = secrets as Secret[];
    },
    async saveSecret(secret: Secret) {
      const saved = { ...secret, id: secret.id ?? ulid() };
      await secretDataSource.saveSecret(saved);
      const index = this.secrets.findIndex(entry => entry.id === saved.id);
      if (index < 0) this.secrets.push(saved);
      else this.secrets[index] = saved;
    },
    async removeSecret(secret: Secret) {
      if (!secret.id) return;
      await secretDataSource.removeSecret(secret);
      this.secrets = this.secrets.filter(entry => entry.id !== secret.id);
    },
    async getSecret(secretId: string) {
      return this.secrets.find(({ id }) => id === secretId);
    },
  },
});
