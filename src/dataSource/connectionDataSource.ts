import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Connection } from '@/store';
import type { HostArchive } from '@/common/hostTransfer';
import {
  legacyConnectionToHostRecord,
  type ConnectionDependencies,
  type HostImpactPreview,
  type HostRecord,
  type MigrationIdMapping,
  type MoveConnectionPreview,
} from '@/common/hosts';

const getConnections = () => (isTauri() ? invoke<Connection[]>('list_hosts') : Promise.resolve([]));

const getHostRecords = async (): Promise<HostRecord[]> => {
  if (!isTauri()) return [];
  try {
    return await invoke<HostRecord[]>('list_host_records');
  } catch (error) {
    // Graceful fallback if a test fixture only stubs legacy `list_hosts`.
    if (String(error).includes('Unexpected Tauri command')) {
      const legacy = await invoke<Connection[]>('list_hosts');
      return legacy.map(legacyConnectionToHostRecord);
    }
    throw error;
  }
};

const saveHostRecord = (host: HostRecord, confirmedRepairs: string[]) =>
  invoke<HostRecord>('save_host_record', { host, confirmedRepairs });

const removeHostRecord = (id: string) => invoke<void>('remove_host_record', { id });

const previewHostImpact = (host: HostRecord) =>
  invoke<HostImpactPreview>('preview_host_impact', { host });

const previewRemoveHost = (id: string) =>
  invoke<ConnectionDependencies[]>('preview_remove_host', { id });

const previewMoveConnection = (connectionId: string, targetHostId: string) =>
  invoke<MoveConnectionPreview>('preview_move_connection', { connectionId, targetHostId });

const moveConnectionToHost = (
  connectionId: string,
  targetHostId: string,
  keepEffectiveAddress: boolean,
) =>
  invoke<HostRecord>('move_connection_to_host', {
    connectionId,
    targetHostId,
    keepEffectiveAddress,
  });

const setHostFavorite = (id: string, favorite: boolean) =>
  invoke<void>('set_host_favorite', { id, favorite });

const listMigrationMap = () =>
  isTauri() ? invoke<MigrationIdMapping[]>('list_migration_map') : Promise.resolve([]);

const saveConnection = (host: Connection) => invoke<void>('save_host', { host });

const importConnections = (archive: HostArchive) =>
  invoke<Connection[]>('import_hosts', { archive });

const importHostRecords = async (archive: HostArchive): Promise<HostRecord[]> => {
  if (archive.version <= 1) {
    await invoke<Connection[]>('import_hosts', { archive });
    return getHostRecords();
  }
  try {
    return await invoke<HostRecord[]>('import_host_records', { archive });
  } catch (error) {
    if (String(error).includes('Unexpected Tauri command')) {
      const legacy = await invoke<Connection[]>('import_hosts', { archive });
      return legacy.map(legacyConnectionToHostRecord);
    }
    throw error;
  }
};

const removeConnection = ({ id }: Connection) => invoke<void>('remove_host', { id });

export const loadConnectionDataSource = () => ({
  getConnections,
  getHostRecords,
  saveHostRecord,
  removeHostRecord,
  previewHostImpact,
  previewRemoveHost,
  previewMoveConnection,
  moveConnectionToHost,
  setHostFavorite,
  listMigrationMap,
  saveConnection,
  importConnections,
  importHostRecords,
  removeConnection,
});
