import { supportsLocalShell } from '@/composables/usePlatform';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { readonly, ref, shallowRef } from 'vue';

export type LocalShell = { id: string; name: string; wsl?: boolean };
export const defaultLocalShell: LocalShell = { id: 'default', name: '' };
export const localShellName = (shell: LocalShell, t: (key: string) => string) => {
  if (shell.id === 'default') return t('localTerminal.defaultShell');
  return shell.wsl ? `WSL · ${shell.name}` : shell.name;
};

const shells = shallowRef<LocalShell[]>([]);
const pending = ref(false);
const failed = ref(false);

export const localShells = readonly(shells);
export const localShellsPending = readonly(pending);
export const localShellsFailed = readonly(failed);

const sameShells = (left: readonly LocalShell[], right: readonly LocalShell[]) =>
  left.length === right.length &&
  left.every(
    (shell, index) =>
      shell.id === right[index].id &&
      shell.name === right[index].name &&
      Boolean(shell.wsl) === Boolean(right[index].wsl),
  );

let refresh: Promise<void> | undefined;
export const refreshLocalShells = (): Promise<void> => {
  if (refresh) return refresh;
  if (!isTauri() || !supportsLocalShell) return Promise.resolve();
  pending.value = true;
  failed.value = false;
  refresh = invoke<LocalShell[]>('list_local_shells')
    .then(result => {
      const next = result.filter(shell => shell.id !== defaultLocalShell.id);
      if (!sameShells(shells.value, next)) shells.value = next;
    })
    .catch(() => {
      failed.value = true;
    })
    .finally(() => {
      refresh = undefined;
      pending.value = false;
    });
  return refresh;
};
