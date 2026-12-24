import { invoke } from '@tauri-apps/api/core';

export type FileTab = { id: string; hostId: string; name: string; sessionId: string };
export type RemoteEntry = {
  name: string;
  kind: 'directory' | 'file' | 'link' | 'other';
  size: number | null;
  mode: number | null;
  modified: number | null;
};
export type RemoteDirectory = { path: string; entries: RemoteEntry[] };
export type RemoteDocument = { text: string; revision: string };
export type Transfer = {
  id: string;
  hostId: string;
  host: string;
  direction: 'upload' | 'download';
  status: 'queued' | 'running' | 'cancelling' | 'paused' | 'failed' | 'complete';
  local: string;
  remote: string;
  bytes: number;
  total: number | null;
  error: string | null;
  uncertain?: boolean;
};

export const transferActive = (job: Transfer) =>
  ['queued', 'running', 'cancelling'].includes(job.status);

const transfers = ref<Transfer[]>([]);
const transferError = ref('');
let refresh: Promise<void> | undefined;

export const useTransfers = () => {
  const load = () => {
    refresh ??= invoke<Transfer[]>('transfer_list')
      .then(jobs => {
        transfers.value = jobs;
        transferError.value = '';
      })
      .catch(error => {
        transferError.value = String(error);
      })
      .finally(() => {
        refresh = undefined;
      });
    return refresh;
  };
  return { transfers, transferError, load };
};

export const sftpError = (error: unknown, translate: (key: string) => string) => {
  const message = error instanceof Error ? error.message : String(error);
  const [code] = message.split(':', 1);
  const key = `files.errors.${code}`;
  const translated = translate(key);
  return translated === key ? message : translated;
};

export const formatBytes = (size: number, locale: string) => {
  const unit = size >= 1024 ** 3 ? 'GiB' : size >= 1024 ** 2 ? 'MiB' : size >= 1024 ? 'KiB' : 'B';
  const divisor = { GiB: 1024 ** 3, MiB: 1024 ** 2, KiB: 1024, B: 1 }[unit];
  return `${new Intl.NumberFormat(locale === 'zhCN' ? 'zh-CN' : 'en-US', {
    maximumFractionDigits: 1,
  }).format(size / divisor)} ${unit}`;
};
