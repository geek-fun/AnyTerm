import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { onMounted, onUnmounted, ref } from 'vue';
import { toast } from 'vue-sonner';
import { useAppStore } from '@/store';
import { lang, useLang } from '@/lang';
import { quietUntil } from './agentTasks';

export type Job = {
  job_id: string;
  session_id: string;
  status:
    | 'running'
    | 'stopping'
    | 'completed'
    | 'failed'
    | 'revoked'
    | 'timeout'
    | 'unknown'
    | 'disconnected'
    | 'cancelled';
  target: string;
  command: string;
  source: 'assistant' | 'mcp';
  output: string;
  error?: string | null;
  bytes: number;
  exit_status: number | null;
  duration_ms: number;
};
export const jobs = ref<Job[]>([]);
export const jobsFailed = ref(false);
export const runningJob = (job: Job) => job.status === 'running' || job.status === 'stopping';
let refresh: Promise<void> | undefined;
let dirty = false;
export const refreshJobs = (): Promise<void> => {
  if (refresh) {
    dirty = true;
    return refresh;
  }
  refresh = invoke<Job[]>('terminal_jobs')
    .then(value => {
      jobs.value = value ?? [];
      jobsFailed.value = false;
    })
    .catch(() => {
      jobsFailed.value = true;
    })
    .finally(() => {
      refresh = undefined;
      if (dirty) {
        dirty = false;
        void refreshJobs();
      }
    });
  return refresh;
};

export const notifyCompletion = (title: string, detail: string) => {
  toast(title, { description: detail });
  if (useAppStore().desktopNotifications) {
    void invoke('notify_terminal_completion', { title }).catch(() => {
      toast.error(lang.global.t('continuity.notifyError'));
    });
  }
};
export const useJobEvents = () => {
  const { t } = useLang();
  let disposed = false;
  const stops: UnlistenFn[] = [];
  onMounted(async () => {
    if (!isTauri()) return;
    const events = await Promise.all([
      listen('terminal-jobs-changed', refreshJobs),
      listen<string>('terminal-job-finished', ({ payload }) => {
        if (Date.now() < quietUntil.value) return;
        notifyCompletion(t('continuity.jobFinished'), t('continuity.status.' + payload));
      }),
    ]);
    if (disposed) events.forEach(stop => stop());
    else {
      stops.push(...events);
      void refreshJobs();
    }
  });
  onUnmounted(() => {
    disposed = true;
    stops.forEach(stop => stop());
    jobs.value = [];
  });
};
