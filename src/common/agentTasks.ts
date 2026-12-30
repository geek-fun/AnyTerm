import { invoke, isTauri } from '@tauri-apps/api/core';
import { ref, onMounted, onUnmounted, shallowRef } from 'vue';

export type TaskTarget = {
  hostId: string;
  connectionId: string;
  sessionId?: string | null;
  label: string;
  environment?: string | null;
  route: string[];
  revisions: number[];
};
type TaskPhase =
  | 'waitingInput'
  | 'requested'
  | 'waitingApproval'
  | 'approved'
  | 'dispatched'
  | 'running'
  | 'outputAvailable'
  | 'cancelRequested'
  | 'cancelled'
  | 'rejected'
  | 'expired'
  | 'revoked'
  | 'succeeded'
  | 'failed'
  | 'unknown';
type TaskEvent = { sequence: number; phase: TaskPhase; at: number; cause: string };
export type AgentTask = {
  id: string;
  taskId: string;
  requestId: string;
  attemptId: string | null;
  callerId: string;
  caller: string;
  source: 'assistant' | 'mcp';
  target: TaskTarget;
  capability: string;
  phase: TaskPhase;
  events: TaskEvent[];
  startedAt: number;
  expiresAt: number | null;
  jobId: string | null;
};
export type ActivitySnapshot = {
  version: number;
  generatedAt: number;
  restricted: string[];
  taken: string[];
  entries: AgentTask[];
  paused: boolean;
  blocked: string[];
  temporary: Record<string, number>;
};
export const isActive = (t: AgentTask) =>
  [
    'waitingInput',
    'requested',
    'waitingApproval',
    'approved',
    'dispatched',
    'running',
    'outputAvailable',
    'cancelRequested',
  ].includes(t.phase);
export const needsAttention = (t: AgentTask) =>
  ['waitingInput', 'waitingApproval', 'expired', 'unknown', 'failed'].includes(t.phase);
export const agentAccessRevision = ref(0);
export const reviewSession = ref('');
export const quietUntil = ref(0);
export const targetRoute = (target: TaskTarget) =>
  [target.environment, ...target.route].filter(Boolean).join(' → ');

export const useAgentActivity = () => {
  const snapshot = shallowRef<ActivitySnapshot>();
  const now = ref(Date.now());
  const failed = ref(false);
  const busy = ref('');
  const actionFailed = ref(false);
  let timer: ReturnType<typeof setInterval> | undefined;
  let disposed = false;
  let version = 0;
  let loading = false;
  const refresh = async (force = false) => {
    if (disposed || !isTauri() || (loading && !force)) return;
    loading = true;
    const request = ++version;
    try {
      const data = await invoke<ActivitySnapshot>('agent_activity');
      if (disposed || request !== version) return;
      if (
        data &&
        (data.version !== 1 ||
          data.entries.some(
            task =>
              !task.events.length ||
              task.events.some((event, index) => event.sequence !== index + 1) ||
              task.events[task.events.length - 1].phase !== task.phase,
          ))
      )
        throw Error('Incomplete activity snapshot');
      snapshot.value = data ?? undefined;
      failed.value = false;
    } catch {
      if (request === version) {
        snapshot.value = undefined;
        failed.value = true;
      }
    } finally {
      if (request === version) loading = false;
    }
  };
  const control = async (
    action:
      | 'revokeAll'
      | 'resumeAll'
      | 'revoke'
      | 'resume'
      | 'endGrant'
      | 'takeOver'
      | 'cancel'
      | 'clear'
      | 'unblock',
    task?: Pick<AgentTask, 'id' | 'jobId'>,
  ) => {
    if (busy.value) return false;
    actionFailed.value = false;
    busy.value = task?.id ?? action;
    try {
      if (action === 'cancel') await invoke('cancel_terminal_job', { jobId: task?.jobId });
      else await invoke('control_agent', { action, id: task?.id });
      if (action === 'revokeAll' || action === 'revoke' || action === 'takeOver') {
        agentAccessRevision.value++;
      }
      await refresh(true);
      return !disposed;
    } catch {
      actionFailed.value = true;
      return false;
    } finally {
      busy.value = '';
    }
  };
  onMounted(() => {
    void refresh();
    timer = setInterval(() => {
      now.value = Date.now();
      if (!document.hidden) void refresh();
    }, 1200);
  });
  onUnmounted(() => {
    disposed = true;
    version++;
    clearInterval(timer);
  });
  return { snapshot, now, busy, failed, actionFailed, control, refresh };
};
