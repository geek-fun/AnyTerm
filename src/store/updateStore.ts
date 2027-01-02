import { sandboxed } from '@/composables/usePlatform';
import { Channel, invoke, isTauri, Resource } from '@tauri-apps/api/core';
import { relaunch } from '@tauri-apps/plugin-process';
import { defineStore } from 'pinia';
import { computed, ref } from 'vue';

type Update = { rid: number; version: string; notes: string | null };
type UpdateProgress = { phase: 'downloading'; percent: number | null } | { phase: 'installing' };
type Status =
  | 'idle'
  | 'checking'
  | 'upToDate'
  | 'checkFailed'
  | 'unavailable'
  | 'installFailed'
  | 'restartFailed';

export const useUpdateStore = defineStore('updates', () => {
  const supported = isTauri() && !sandboxed;
  const update = ref<Update | null>(null);
  const status = ref<Status>('idle');
  const progress = ref<UpdateProgress | null>(null);
  const installed = ref(false);
  const restarting = ref(false);
  const installing = computed(() => progress.value !== null);
  const checking = computed(() => status.value === 'checking');

  const releaseUpdate = (previous: Update | null) => {
    if (previous) void new Resource(previous.rid).close().catch(() => {});
  };

  const check = async () => {
    if (!supported || checking.value || installing.value || installed.value) return;
    status.value = 'checking';
    try {
      const available = await invoke<Update | null>('check_app_update');
      releaseUpdate(update.value);
      update.value = available;
      status.value = available ? 'idle' : 'upToDate';
    } catch (error) {
      const message = error instanceof Error ? error.message : error;
      status.value = message === 'UPDATER_KEY_REQUIRED' ? 'unavailable' : 'checkFailed';
    }
  };

  const install = async () => {
    if (!update.value || checking.value || installing.value || installed.value) return;

    status.value = 'idle';
    progress.value = { phase: 'downloading', percent: null };
    const onEvent = new Channel<UpdateProgress>(state => {
      progress.value = state;
    });

    try {
      await invoke('install_app_update', { rid: update.value.rid, onEvent });
      releaseUpdate(update.value);
      update.value = null;
      installed.value = true;
    } catch {
      status.value = 'installFailed';
    } finally {
      progress.value = null;
    }
  };

  const restart = async () => {
    if (!installed.value || restarting.value) return;

    restarting.value = true;
    status.value = 'idle';
    try {
      await relaunch();
    } catch {
      status.value = 'restartFailed';
    } finally {
      restarting.value = false;
    }
  };

  return {
    supported,
    checking,
    update,
    status,
    progress,
    installing,
    installed,
    restarting,
    check,
    install,
    restart,
  };
});
