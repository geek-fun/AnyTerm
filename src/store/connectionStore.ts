import { defineStore } from 'pinia';
import { loadConnectionDataSource } from '../dataSource';
import { ulid } from 'ulidx';

export const sshAuthMethods = [
  'password',
  'savedKey',
  'keyFile',
  'agent',
  'keyboardInteractive',
] as const;
export type SshAuthMethod = (typeof sshAuthMethods)[number];

export type Connection = {
  id?: string;
  name: string;
  host: string;
  port: number;
  username: string;
  secretId: string | null;
  authMethod?: SshAuthMethod;
  identityFile?: string | null;
  agentSocket?: string | null;
  agentIdentity?: string | null;
  routeHops?: string[];
  useSystemProxy?: boolean;
};

const dataSource = loadConnectionDataSource();

export const useConnectionStore = defineStore('connectionStore', {
  state: () => ({ connections: [] as Connection[] }),
  actions: {
    async fetchConnections() {
      this.connections = await dataSource.getConnections();
    },
    async saveConnection(connection: Connection) {
      const saved = { ...connection, id: connection.id ?? ulid() };
      await dataSource.saveConnection(saved);
      const index = this.connections.findIndex(item => item.id === saved.id);
      if (index < 0) this.connections.push(saved);
      else this.connections[index] = saved;
    },
    async removeConnection(connection: Connection) {
      if (!connection.id) return;
      await dataSource.removeConnection(connection);
      this.connections = this.connections.filter(item => item.id !== connection.id);
    },
  },
});
