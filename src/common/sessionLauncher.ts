import { invoke } from '@tauri-apps/api/core';
import { reactive } from 'vue';
import { ulid } from 'ulidx';
import {
  buildTargetSummary,
  connectionToDesktopProfile,
  connectionToSshConnection,
  type ConnectionRecord,
  type HostRecord,
} from './hosts';
import type { Secret } from '@/store/secretStore';
import { useSessionStore, type SplitDirection } from '@/store/sessionStore';

export type PendingLaunch = {
  requestId: string;
  targetKey: string;
  hostId: string;
  connectionId: string;
  protocol: ConnectionRecord['protocol'];
  label: string;
  startedAt: number;
  cancelled: boolean;
  error?: string;
};

export type LaunchResult =
  | { kind: 'opened'; sessionId: string; requestId: string }
  | { kind: 'focused'; sessionId: string }
  | { kind: 'duplicate'; requestId: string }
  | { kind: 'repair_required'; issue: string; hostId: string; connectionId: string }
  | {
      kind: 'ssh_tunnel_required';
      host: HostRecord;
      connection: ConnectionRecord;
      sshHost?: HostRecord;
      sshConnection?: ConnectionRecord;
    }
  | { kind: 'limit_reached' };

export const pendingLaunches = reactive<Record<string, PendingLaunch>>({});
const cancelledRequests = new Set<string>();

export const launchTargetKey = (connectionId: string, mode: 'focus' | 'new' | 'split' = 'focus') =>
  `${connectionId}:${mode}`;

export const isLaunchPending = (connectionId: string) =>
  Object.values(pendingLaunches).some(
    item => item.connectionId === connectionId && !item.cancelled,
  );

export const cancelLaunchRequest = async (requestId: string) => {
  const entry = pendingLaunches[requestId];
  if (!entry) return;
  entry.cancelled = true;
  cancelledRequests.add(requestId);
  delete pendingLaunches[requestId];
};

export const wasLaunchCancelled = (requestId?: string) =>
  Boolean(requestId && cancelledRequests.has(requestId));

export const completeLaunchRequest = async (
  requestId: string | undefined,
  sessionId: string,
  protocol: 'ssh' | 'rdp' | 'vnc',
  error?: string,
) => {
  if (!requestId) return false;
  const cancelled = cancelledRequests.has(requestId);
  if (cancelled) {
    cancelledRequests.delete(requestId);
    delete pendingLaunches[requestId];
    // Delayed success after cancellation must immediately release native resources.
    if (!error) {
      try {
        if (protocol === 'ssh') await invoke('ssh_disconnect', { sessionId });
        else await invoke('desktop_close', { id: sessionId });
      } catch {
        /* Session already released. */
      }
    }
    return true;
  }
  const entry = pendingLaunches[requestId];
  if (entry) {
    if (error) entry.error = error;
    else delete pendingLaunches[requestId];
  }
  return false;
};

export const clearLaunchError = (connectionId: string) => {
  for (const [key, item] of Object.entries(pendingLaunches)) {
    if (item.connectionId === connectionId && item.error) {
      delete pendingLaunches[key];
    }
  }
};

export type LaunchOptions = {
  newSession?: boolean;
  splitFrom?: { paneId: string; direction: SplitDirection };
  allHosts: readonly HostRecord[];
  secrets: readonly Secret[];
  sshSessionId?: string;
  viewOnly?: boolean;
  autoConnectDesktop?: boolean;
};

export const launchSavedConnection = (
  host: HostRecord,
  conn: ConnectionRecord,
  options: LaunchOptions,
): LaunchResult => {
  if (conn.repairIssue) {
    return {
      kind: 'repair_required',
      issue: conn.repairIssue,
      hostId: host.id,
      connectionId: conn.id,
    };
  }
  const sessions = useSessionStore();
  const mode = options.splitFrom ? 'split' : options.newSession ? 'new' : 'focus';
  const targetKey = launchTargetKey(conn.id, mode);

  // Suppress accidental double launches while a request for the same target is still in flight.
  const inFlight = Object.values(pendingLaunches).find(
    item => item.targetKey === targetKey && !item.cancelled && !item.error,
  );
  if (inFlight) {
    return { kind: 'duplicate', requestId: inFlight.requestId };
  }

  const summary = buildTargetSummary(host, conn, options.allHosts, options.secrets);

  if (conn.protocol === 'ssh') {
    if (!options.newSession && !options.splitFrom) {
      const matches = sessions.sshSessions.filter(s => s.connection.id === conn.id);
      const existing = matches.find(s => s.status === 'connected') ?? matches[0];
      if (existing) {
        sessions.activate(existing.id);
        return { kind: 'focused', sessionId: existing.id };
      }
    }
    const requestId = ulid();
    const sshConn = connectionToSshConnection(host, conn);
    const meta = {
      hostId: host.id,
      hostName: host.name,
      environment: host.environment ?? null,
      connectionLabel: conn.label,
      effectiveEndpoint: summary.effectiveEndpoint,
      routeSummary: summary.routeSummary,
      requestId,
    };
    const openedId = options.splitFrom
      ? sessions.splitWithTarget(options.splitFrom.paneId, options.splitFrom.direction, {
          kind: 'ssh',
          connection: sshConn,
          ...meta,
        })
      : sessions.openTabWithMeta({ kind: 'ssh', connection: sshConn, ...meta });
    if (!openedId) return { kind: 'limit_reached' };
    pendingLaunches[requestId] = {
      requestId,
      targetKey,
      hostId: host.id,
      connectionId: conn.id,
      protocol: 'ssh',
      label: summary.hostName,
      startedAt: Date.now(),
      cancelled: false,
    };
    return { kind: 'opened', sessionId: openedId, requestId };
  }

  // RDP / VNC desktop launch
  if (!options.newSession && !options.splitFrom) {
    const existing = sessions.desktopSessions.find(s => s.connectionId === conn.id);
    if (existing) {
      sessions.activate(existing.id);
      return { kind: 'focused', sessionId: existing.id };
    }
  }

  let parentSshSessionId = options.sshSessionId;
  if (conn.desktopSshConnectionId) {
    const liveSsh = sessions.sshSessions.find(
      s =>
        s.connection.id === conn.desktopSshConnectionId &&
        s.status === 'connected' &&
        (!parentSshSessionId || s.id === parentSshSessionId),
    );
    if (!liveSsh) {
      let sshHost: HostRecord | undefined;
      let sshConnection: ConnectionRecord | undefined;
      for (const candidate of options.allHosts) {
        const found = candidate.connections.find(c => c.id === conn.desktopSshConnectionId);
        if (found) {
          sshHost = candidate;
          sshConnection = found;
          break;
        }
      }
      return {
        kind: 'ssh_tunnel_required',
        host,
        connection: conn,
        sshHost,
        sshConnection,
      };
    }
    parentSshSessionId = liveSsh.id;
  }

  const requestId = ulid();
  const profile = connectionToDesktopProfile(host, conn);
  const desktopTarget = {
    kind: conn.protocol as 'rdp' | 'vnc',
    hostId: host.id,
    hostName: host.name,
    environment: host.environment ?? null,
    connectionId: conn.id,
    connectionLabel: conn.label,
    account: summary.account,
    effectiveEndpoint: summary.effectiveEndpoint,
    routeSummary: summary.routeSummary,
    profile,
    parentSshSessionId,
    viewOnly: options.viewOnly ?? Boolean(conn.desktopPreferences?.viewOnly),
    windowMode: 'embedded' as const,
    detachedWindowLabel: null,
    displayWindows: [],
    requestId,
    autoConnect: options.autoConnectDesktop ?? Boolean(conn.secretId || !conn.desktopTls),
  };

  const openedId = options.splitFrom
    ? sessions.splitWithTarget(options.splitFrom.paneId, options.splitFrom.direction, desktopTarget)
    : sessions.openTabWithMeta(desktopTarget);
  if (!openedId) return { kind: 'limit_reached' };
  pendingLaunches[requestId] = {
    requestId,
    targetKey,
    hostId: host.id,
    connectionId: conn.id,
    protocol: conn.protocol,
    label: summary.hostName,
    startedAt: Date.now(),
    cancelled: false,
  };
  return { kind: 'opened', sessionId: openedId, requestId };
};
