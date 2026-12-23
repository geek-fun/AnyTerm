import { touchTerminal } from '@/composables/usePlatform';
import { Channel, invoke, isTauri, Resource } from '@tauri-apps/api/core';
import { relaunch } from '@tauri-apps/plugin-process';
import { defineStore } from 'pinia';
import { computed, ref, watch } from 'vue';
import { useAppStore } from './appStore';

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
  const app = useAppStore();
  const supported = isTauri() && !touchTerminal;
  const update = ref<Update | null>(null);
  const status = ref<Status>('idle');
  const progress = ref<UpdateProgress | null>(null);
  const installed = ref(false);
  const restarting = ref(false);
  const installing = computed(() => progress.value !== null);
  let checking = false;

  const releaseUpdate = (previous: Update | null) => {
    if (previous) void new Resource(previous.rid).close().catch(() => {});
  };

  const check = async () => {
    if (!supported || !app.updateChecksEnabled || checking || installing.value || installed.value)
      return;

    checking = true;
    status.value = 'checking';
    try {
      const available = await invoke<Update | null>('check_app_update', {
        diagnostics: app.updateDiagnosticsEnabled,
      });
      if (!app.updateChecksEnabled) {
        releaseUpdate(available);
        return;
      }

      releaseUpdate(update.value);
      update.value = available;
      status.value = available ? 'idle' : 'upToDate';
    } catch (error) {
      const message = error instanceof Error ? error.message : error;
      if (app.updateChecksEnabled) {
        status.value = message === 'UPDATER_KEY_REQUIRED' ? 'unavailable' : 'checkFailed';
      }
    } finally {
      checking = false;
    }
  };

  const install = async () => {
    if (
      !app.updateChecksEnabled ||
      !update.value ||
      checking ||
      installing.value ||
      installed.value
    )
      return;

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

  watch(
    () => app.updateChecksEnabled,
    enabled => {
      if (enabled) {
        if (checking) status.value = 'checking';
        else void check();
      } else {
        releaseUpdate(update.value);
        update.value = null;
        status.value = 'idle';
      }
    },
    { immediate: true, flush: 'sync' },
  );

  return {
    supported,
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
