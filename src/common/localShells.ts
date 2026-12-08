import { invoke } from '@tauri-apps/api/core';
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

export const refreshLocalShells = async () => {
  if (pending.value) return;
  pending.value = true;
  failed.value = false;
  try {
    shells.value = (await invoke<LocalShell[]>('list_local_shells')).filter(
      shell => shell.id !== defaultLocalShell.id,
    );
  } catch {
    failed.value = true;
  } finally {
    pending.value = false;
  }
};
