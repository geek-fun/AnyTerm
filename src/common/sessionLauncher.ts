import {
  buildTargetSummary,
  connectionToDesktopProfile,
  connectionToSshConnection,
  type ConnectionRecord,
  type HostRecord,
} from './hosts';
import type { Secret } from '@/store/secretStore';
import { useSessionStore, type SplitDirection } from '@/store/sessionStore';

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

export type LaunchOptions = {
  newSession?: boolean;
  splitFrom?: { paneId: string; direction: SplitDirection };
  allHosts: readonly HostRecord[];
  secrets: readonly Secret[];
  sshSessionId?: string;
  viewOnly?: boolean;
  allowPendingTunnel?: boolean;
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
  // A request lives exactly as long as its connecting pane. Closing the pane
  // releases its slot even when no native connection has started yet.
  // Separate splits of the same saved connection can be pending in different tabs.
  const launchKey = JSON.stringify([mode, conn.id, options.splitFrom?.paneId]);
  const inFlight = sessions.sessions.find(
    s => s.launchKey === launchKey && s.status === 'connecting',
  );
  if (inFlight) {
    if (mode !== 'split') sessions.activate(inFlight.id);
    return { kind: 'duplicate', requestId: inFlight.id };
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
    const sshConn = connectionToSshConnection(host, conn);
    const meta = {
      hostId: host.id,
      hostName: host.name,
      environment: host.environment ?? null,
      connectionLabel: conn.label,
      effectiveEndpoint: summary.effectiveEndpoint,
      routeSummary: summary.routeSummary,
      launchKey,
    };
    const openedId = options.splitFrom
      ? sessions.splitWithTarget(options.splitFrom.paneId, options.splitFrom.direction, {
          kind: 'ssh',
          connection: sshConn,
          ...meta,
        })
      : sessions.openTabWithMeta({ kind: 'ssh', connection: sshConn, ...meta });
    if (!openedId) return { kind: 'limit_reached' };
    return { kind: 'opened', sessionId: openedId, requestId: openedId };
  }

  // RDP / VNC desktop launch
  if (!options.newSession && !options.splitFrom) {
    const existing = sessions.desktopSessions.find(s => s.connectionId === conn.id);
    if (existing) {
      sessions.activate(existing.id);
      return { kind: 'focused', sessionId: existing.id };
    }
  }

  let parentSshSessionId: string | undefined;
  if (conn.desktopSshConnectionId) {
    const anchor = sessions.sshSessions.find(s => s.id === options.splitFrom?.paneId);
    parentSshSessionId =
      options.sshSessionId ??
      (anchor?.connection.id === conn.desktopSshConnectionId ? anchor.id : undefined);
    const liveSsh = sessions.sshSessions.find(
      s =>
        s.connection.id === conn.desktopSshConnectionId &&
        (s.status === 'connected' ||
          (options.allowPendingTunnel && parentSshSessionId && s.status === 'connecting')) &&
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
    launchKey,
    autoConnect: Boolean(conn.secretId || !conn.desktopTls),
  };

  const openedId = options.splitFrom
    ? sessions.splitWithTarget(options.splitFrom.paneId, options.splitFrom.direction, desktopTarget)
    : sessions.openTabWithMeta(desktopTarget);
  if (!openedId) return { kind: 'limit_reached' };
  return { kind: 'opened', sessionId: openedId, requestId: openedId };
};
