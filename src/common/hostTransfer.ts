import { invoke } from '@tauri-apps/api/core';
import type { Connection } from '@/store';

export type HostImportSource =
  'openSshDefault' | 'openSshFile' | 'puttyRegistry' | 'puttyFile' | 'anyTermFile';

export type HostArchive = {
  version: number;
  hosts: (Omit<Connection, 'id' | 'secretId'> & { id: string })[];
};

export const getHostImportSources = () => invoke<{ puttyRegistry: boolean }>('host_import_sources');

export const previewHostImport = (source: HostImportSource) =>
  invoke<HostArchive | null>('preview_host_import', { source });

export const exportHosts = () => invoke<number | null>('export_hosts');
