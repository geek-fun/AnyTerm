import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Connection } from '@/store';

const getConnections = () => (isTauri() ? invoke<Connection[]>('list_hosts') : Promise.resolve([]));

const saveConnection = (host: Connection) => invoke<void>('save_host', { host });

const removeConnection = ({ id }: Connection) => invoke<void>('remove_host', { id });

export const loadConnectionDataSource = () => ({
  getConnections,
  saveConnection,
  removeConnection,
});
