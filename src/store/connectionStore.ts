import { defineStore } from 'pinia';
import { loadConnectionDataSource } from '../dataSource';
import type { HostArchive } from '@/common/hostTransfer';
import {
  connectionToSshConnection,
  sameSshTarget,
  type ConnectionDependencies,
  type ConnectionRecord,
  type HostImpactPreview,
  type HostRecord,
  type HostSystemUpdate,
  type MoveConnectionPreview,
} from '@/common/hosts';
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
  hostId?: string;
  hostName?: string;
  label?: string;
  environment?: string | null;
  operatingSystem?: string | null;
  repairIssue?: string | null;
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

const projectSshConnections = (hosts: readonly HostRecord[]): Connection[] =>
  hosts.flatMap(host =>
    host.connections
      .filter(conn => conn.protocol === 'ssh')
      .map(conn => connectionToSshConnection(host, conn)),
  );

export const useConnectionStore = defineStore('connectionStore', {
  state: () => ({
    hostRecords: [] as HostRecord[],
    connections: [] as Connection[],
  }),
  getters: {
    allConnections: state =>
      state.hostRecords.flatMap(host => host.connections.map(connection => ({ host, connection }))),
  },
  actions: {
    syncProjected() {
      const projected = projectSshConnections(this.hostRecords);
      const next = new Map(projected.map(host => [host.id, host]));
      const monitoring = useMonitoringStore();
      const changed = new Set<string>();
      for (const current of this.connections) {
        const id = current.id;
        if (!id) continue;
        const updated = next.get(id);
        if (!updated) {
          monitoring.unwatch(id);
          changed.add(id);
        } else if (updated.repairIssue || !sameSshTarget(current, updated)) {
          changed.add(id);
        }
      }
      // A jump host can change address without changing its saved ID.
      for (const host of projected) {
        if (host.id && (changed.has(host.id) || host.routeHops?.some(id => changed.has(id))))
          monitoring.resetTarget(host.id);
      }
      this.connections = projected;
    },
    findHostById(hostId?: string | null): HostRecord | undefined {
      if (!hostId) return undefined;
      return this.hostRecords.find(host => host.id === hostId);
    },
    findConnectionById(
      connectionId?: string | null,
    ): { host: HostRecord; connection: ConnectionRecord } | undefined {
      if (!connectionId) return undefined;
      for (const host of this.hostRecords) {
        const connection = host.connections.find(c => c.id === connectionId);
        if (connection) return { host, connection };
      }
      return undefined;
    },
    applyHostSystem({ hostId, operatingSystem, revision, updatedAt }: HostSystemUpdate) {
      const host = this.findHostById(hostId);
      if (!host || revision <= host.revision) return;
      Object.assign(host, { operatingSystem, revision, updatedAt });
      this.syncProjected();
    },
    async fetchConnections() {
      this.hostRecords = await dataSource.getHostRecords();
      this.syncProjected();
    },
    async saveHostRecord(host: HostRecord, confirmedRepairs: string[] = []) {
      const normalized: HostRecord = {
        ...host,
        id: host.id || ulid(),
        connections: host.connections.map(conn => ({
          ...conn,
          id: conn.id || ulid(),
          hostId: host.id || conn.hostId,
        })),
      };
      const saved = await dataSource.saveHostRecord(normalized, confirmedRepairs);
      const index = this.hostRecords.findIndex(item => item.id === saved.id);
      if (index < 0) this.hostRecords.push(saved);
      else this.hostRecords[index] = saved;
      this.hostRecords.sort((a, b) => a.name.localeCompare(b.name));
      this.syncProjected();
      return saved;
    },
    async removeHostRecord(hostId: string) {
      await dataSource.removeHostRecord(hostId);
      this.hostRecords = this.hostRecords.filter(item => item.id !== hostId);
      this.syncProjected();
    },
    async previewHostImpact(host: HostRecord): Promise<HostImpactPreview> {
      return dataSource.previewHostImpact(host);
    },
    async previewRemoveHost(hostId: string): Promise<ConnectionDependencies[]> {
      return dataSource.previewRemoveHost(hostId);
    },
    async previewMoveConnection(
      connectionId: string,
      targetHostId: string,
    ): Promise<MoveConnectionPreview> {
      return dataSource.previewMoveConnection(connectionId, targetHostId);
    },
    async moveConnectionToHost(
      connectionId: string,
      targetHostId: string,
      keepEffectiveAddress: boolean,
    ) {
      const updatedTarget = await dataSource.moveConnectionToHost(
        connectionId,
        targetHostId,
        keepEffectiveAddress,
      );
      await this.fetchConnections();
      return updatedTarget;
    },
    async setHostFavorite(hostId: string, favorite: boolean) {
      await dataSource.setHostFavorite(hostId, favorite);
      const host = this.findHostById(hostId);
      if (host) host.favorite = favorite;
    },
    async saveConnection(connection: Connection) {
      const saved = { ...connection, id: connection.id ?? ulid() };
      await dataSource.saveConnection(saved);
      await this.fetchConnections();
    },
    async importConnections(archive: HostArchive) {
      this.hostRecords = await dataSource.importHostRecords(archive);
      this.syncProjected();
    },
    async removeConnection(connection: Connection) {
      if (!connection.id) return;
      await dataSource.removeConnection(connection);
      await this.fetchConnections();
    },
  },
});
