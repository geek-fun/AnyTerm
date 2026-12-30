import { isOhos } from '@/composables/usePlatform';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useDebounceFn, useDocumentVisibility, useEventListener, useStorage } from '@vueuse/core';
import { defineStore } from 'pinia';
import { ulid } from 'ulidx';
import { createSshAuthentication } from '@/common/ssh';

export const monitorIntervals = [5, 10, 30];
export const MAX_CHART_AGE = 3_600_000;
const MAX_SAMPLES = 720;
const MAX_IN_FLIGHT = 4;

export type ResourceSample = {
  cpu: number;
  memory: number;
  disk: number;
  uptimeSeconds: number;
  latencyMs: number;
  rxBytesPerSecond: number | null;
  txBytesPerSecond: number | null;
  at: number;
};

export type MonitorStatus =
  'paused' | 'warmingUp' | 'live' | 'stale' | 'unavailable' | 'unsupported' | 'authRequired';

type Reading = { status: MonitorStatus; samples: ResourceSample[]; error?: string };

export type MonitorTarget = { connectionId: string; sessionId?: string; interval: number };
type Surface = 'terminal' | 'dashboard';

type Run = {
  target: { connectionId: string; sessionId?: string; runId: string };
  opened: Promise<void>;
  auth?: ReturnType<typeof createSshAuthentication>;
};

type Job = {
  id: string;
  desired?: MonitorTarget;
  run?: Run;
  due: number;
  failures: number;
  busy: boolean;
  closing: boolean;
  returnFocus?: HTMLElement;
};

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));
const requiresAuthentication = (message: string) =>
  /\b(?:AUTH_FAILED|HOST_KEY_CHANGED|VAULT_IS_LOCKED|VAULT_LOCKED|SSH_(?:AUTH_\w+|USERNAME_REQUIRED|CREDENTIAL_MISSING|KEY_FILE_INVALID|KEY_INVALID|AGENT_\w+|OTP_INVALID))\b/.test(
    message,
  );

export const useMonitoringStore = defineStore('monitoring', () => {
  const watched = useStorage<string[]>('monitoring-watched-hosts', []);
  const terminalInterval = useStorage('monitoring-terminal-interval', 5);
  const dashboardInterval = useStorage('monitoring-dashboard-interval', 10);
  const readings = shallowReactive<Record<string, Reading>>({});
  const documentVisibility = useDocumentVisibility();
  const nativeVisible = ref(true);
  const windowVisible = computed(
    () => documentVisibility.value === 'visible' && nativeVisible.value,
  );
  let nativeCheck = 0;
  const refreshNativeVisibility = useDebounceFn(async () => {
    // A native minimize or hide can precede the webview's visibility change.
    if (!isTauri() || isOhos) return;
    const check = ++nativeCheck;
    try {
      const window = getCurrentWindow();
      const [visible, minimized] = await Promise.all([window.isVisible(), window.isMinimized()]);
      if (check === nativeCheck) nativeVisible.value = visible && !minimized;
    } catch {
      if (check === nativeCheck) nativeVisible.value = true;
    }
  }, 100);
  useEventListener(window, ['focus', 'blur'], refreshNativeVisibility);
  watch(documentVisibility, refreshNativeVisibility);

  const targets: Record<Surface, MonitorTarget[]> = { terminal: [], dashboard: [] };
  const jobs = new Map<string, Job>();
  let pending = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const cleanup = (job: Job) => {
    if (job.desired || job.busy || job.closing) return;
    jobs.delete(job.id);
    if (!watched.value.includes(job.id)) delete readings[job.id];
  };

  const stop = (job: Job) => {
    const run = job.run;
    job.run = undefined;
    if (!run) return;
    run.auth?.cancel();
    job.closing = true;
    void run.opened
      .then(() => invoke('ssh_monitor_stop', { target: run.target }))
      .catch(() => {})
      .finally(() => {
        job.closing = false;
        cleanup(job);
        pump();
      });
  };

  const start = (job: Job, desired: MonitorTarget) => {
    const target = {
      connectionId: desired.connectionId,
      sessionId: desired.sessionId,
      runId: ulid(),
    };
    const run: Run = { target, opened: invoke<void>('ssh_monitor_start', { target }) };
    job.run = run;
    return run;
  };

  const poll = async (job: Job, desired: MonitorTarget) => {
    job.busy = true;
    pending++;
    const started = Date.now();
    const run = job.run ?? start(job, desired);
    try {
      await run.opened;
      if (job.run !== run) return;
      run.auth = createSshAuthentication(
        job.returnFocus ?? document.getElementById('monitoring-run') ?? undefined,
      );
      job.returnFocus = undefined;
      const sample = await invoke<Omit<ResourceSample, 'at'>>('ssh_sample_resources', {
        target: run.target,
        onAuth: run.auth.onAuth,
      });
      if (job.run !== run || !job.desired) return;
      const at = Date.now();
      const previous = readings[job.id]?.samples ?? [];
      readings[job.id] = {
        status: 'live',
        samples: [
          ...previous.filter(reading => reading.at >= at - MAX_CHART_AGE),
          { ...sample, at },
        ].slice(-MAX_SAMPLES),
      };
      job.failures = 0;
      job.due = Math.max(at, started + job.desired.interval * 1000);
    } catch (failure) {
      if (job.run !== run || !job.desired) return;
      const error = errorText(failure);
      const samples = readings[job.id]?.samples ?? [];
      const status =
        error === 'MONITOR_UNSUPPORTED'
          ? 'unsupported'
          : requiresAuthentication(error)
            ? 'authRequired'
            : samples.length
              ? 'stale'
              : 'unavailable';
      readings[job.id] = { status, samples, error };
      job.failures++;
      const wait = Math.min(60, job.desired.interval * 2 ** Math.min(job.failures, 4));
      job.due =
        status === 'unsupported' || status === 'authRequired' ? Infinity : Date.now() + wait * 1000;
      if (!run.auth) job.run = undefined;
    } finally {
      run.auth?.finish();
      run.auth = undefined;
      job.busy = false;
      pending--;
      cleanup(job);
      pump();
    }
  };

  function pump() {
    clearTimeout(timer);
    if (pending >= MAX_IN_FLIGHT) return;
    const ready = [...jobs.values()]
      .filter(job => job.desired && !job.busy && !job.closing && Number.isFinite(job.due))
      .sort((left, right) => left.due - right.due);
    const now = Date.now();
    for (const job of ready) {
      if (pending >= MAX_IN_FLIGHT) break;
      if (job.due > now) {
        timer = setTimeout(pump, job.due - now);
        break;
      }
      if (job.desired) void poll(job, job.desired);
    }
  }

  const setTargets = (surface: Surface, next: MonitorTarget[]) => {
    targets[surface] = next;
    const desired = new Map(
      [...targets.dashboard, ...targets.terminal].map(target => [target.connectionId, target]),
    );
    for (const job of jobs.values()) {
      const target = desired.get(job.id);
      if (!target || job.desired?.sessionId !== target.sessionId) stop(job);
      if (!target) {
        const reading = readings[job.id];
        if (reading) readings[job.id] = { status: 'paused', samples: reading.samples };
      } else if (!job.desired || job.desired.sessionId !== target.sessionId) {
        job.failures = 0;
        job.due = Date.now();
        readings[job.id] = { status: 'warmingUp', samples: readings[job.id]?.samples ?? [] };
      } else if (job.desired.interval !== target.interval && Number.isFinite(job.due)) {
        job.due = Math.min(job.due, Date.now() + target.interval * 1000);
      }
      job.desired = target;
      desired.delete(job.id);
      cleanup(job);
    }

    for (const target of desired.values()) {
      const id = target.connectionId;
      readings[id] = { status: 'warmingUp', samples: readings[id]?.samples ?? [] };
      jobs.set(id, {
        id,
        desired: target,
        due: Date.now(),
        failures: 0,
        busy: false,
        closing: false,
      });
    }
    pump();
  };

  const unwatch = (id: string) => {
    watched.value = watched.value.filter(host => host !== id);
    if (!jobs.has(id)) delete readings[id];
  };

  const toggleWatch = (id: string) => {
    if (watched.value.includes(id)) unwatch(id);
    else watched.value = [...watched.value, id];
  };

  const retry = (id: string, returnFocus?: HTMLElement) => {
    const job = jobs.get(id);
    if (!job?.desired || job.busy) return;
    job.returnFocus = returnFocus;
    job.failures = 0;
    job.due = Date.now();
    readings[id] = { status: 'warmingUp', samples: readings[id]?.samples ?? [] };
    pump();
  };

  return {
    watched,
    terminalInterval,
    dashboardInterval,
    readings,
    windowVisible,
    toggleWatch,
    unwatch,
    setTargets,
    retry,
  };
});

export const latestSample = (reading?: Reading) => reading?.samples[reading.samples.length - 1];
