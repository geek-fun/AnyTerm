import { defineStore } from 'pinia';
import { loadConnectionDataSource } from '../dataSource';
import type { HostArchive } from '@/common/hostTransfer';
import { ulid } from 'ulidx';
import { useMonitoringStore } from './monitoringStore';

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
  keepaliveSeconds?: number | null;
  group?: string | null;
  tags?: string[];
  color?: string | null;
  icon?: string | null;
  sshOptions?: string[];
  aiPrompt?: string | null;
  aiPermissions?: string | null;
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
    async importConnections(archive: HostArchive) {
      this.connections = await dataSource.importConnections(archive);
    },
    async removeConnection(connection: Connection) {
      if (!connection.id) return;
      await dataSource.removeConnection(connection);
      useMonitoringStore().unwatch(connection.id);
      this.connections = this.connections.filter(item => item.id !== connection.id);
    },
  },
});
