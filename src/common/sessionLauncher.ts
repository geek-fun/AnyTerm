import {
  buildTargetSummary,
  connectionToDesktopProfile,
  savedSshTarget,
  matchesSshTarget,
  type ConnectionRecord,
  type HostRecord,
} from './hosts';
import type { Secret } from '@/store/secretStore';
import { useSessionStore, type SplitDirection, type DesktopSession } from '@/store/sessionStore';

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

const resolveSavedTarget = (
  host: HostRecord,
  conn: ConnectionRecord,
  options: Pick<LaunchOptions, 'allHosts' | 'secrets'>,
) => {
  const sessions = useSessionStore();
  const ssh =
    conn.protocol === 'ssh'
      ? savedSshTarget(host, conn, options.allHosts, options.secrets)
      : undefined;
  const profile = connectionToDesktopProfile(host, conn, options.secrets);
  let sshHost: HostRecord | undefined;
  let sshConnection: ConnectionRecord | undefined;
  if (conn.desktopSshConnectionId) {
    for (const candidate of options.allHosts) {
      const found = candidate.connections.find(
        c => c.id === conn.desktopSshConnectionId && c.protocol === 'ssh' && !c.repairIssue,
      );
      if (found) {
        sshHost = candidate;
        sshConnection = found;
        break;
      }
    }
  }
  const via =
    sshHost &&
    sshConnection &&
    savedSshTarget(sshHost, sshConnection, options.allHosts, options.secrets);
  const sameDesktop = (session: DesktopSession) => {
    const original = session.profile;
    if (
      session.connectionId !== conn.id ||
      original.protocol !== profile.protocol ||
      original.host !== profile.host ||
      original.port !== profile.port ||
      original.keychainId !== profile.keychainId ||
      original.username !== profile.username ||
      original.sshHostId !== profile.sshHostId ||
      original.tls !== profile.tls ||
      original.preferences.rsa !== profile.preferences.rsa
    )
      return false;
    if (!profile.sshHostId) return true;
    const parent = sessions.sshSessions.find(s => s.id === session.parentSshSessionId);
    return !!via && !!parent && matchesSshTarget(parent, via);
  };
  return { ssh, profile, via, sshHost, sshConnection, sameDesktop };
};

// An edited connection can still have tabs for its previous address or route.
export const openSessionsForConnection = (
  host: HostRecord,
  conn: ConnectionRecord,
  options: Pick<LaunchOptions, 'allHosts' | 'secrets'>,
) => {
  if (conn.repairIssue) return [];
  const sessions = useSessionStore();
  const { ssh, sameDesktop } = resolveSavedTarget(host, conn, options);
  return ssh
    ? sessions.sshSessions.filter(session => matchesSshTarget(session, ssh))
    : sessions.desktopSessions.filter(sameDesktop);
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
  const { ssh, profile, via, sshHost, sshConnection, sameDesktop } = resolveSavedTarget(
    host,
    conn,
    options,
  );
  const inFlight = sessions.sessions.find(
    s =>
      s.launchKey === launchKey &&
      s.status === 'connecting' &&
      (ssh
        ? s.kind === 'ssh' && matchesSshTarget(s, ssh)
        : (s.kind === 'rdp' || s.kind === 'vnc') && sameDesktop(s)),
  );
  if (inFlight) {
    if (mode !== 'split') sessions.activate(inFlight.id);
    return { kind: 'duplicate', requestId: inFlight.id };
  }

  if (ssh) {
    if (!options.newSession && !options.splitFrom) {
      const matches = sessions.sshSessions.filter(s => matchesSshTarget(s, ssh));
      const existing = matches.find(s => s.status === 'connected') ?? matches[0];
      if (existing) {
        sessions.activate(existing.id);
        return { kind: 'focused', sessionId: existing.id };
      }
    }
    const target = { ...ssh, launchKey };
    const openedId = options.splitFrom
      ? sessions.splitWithTarget(options.splitFrom.paneId, options.splitFrom.direction, target)
      : sessions.openTabWithMeta(target);
    if (!openedId) return { kind: 'limit_reached' };
    return { kind: 'opened', sessionId: openedId, requestId: openedId };
  }

  // RDP / VNC desktop launch
  if (!options.newSession && !options.splitFrom) {
    const existing = sessions.desktopSessions.find(sameDesktop);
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
    const liveSsh =
      via &&
      sessions.sshSessions.find(
        s =>
          matchesSshTarget(s, via) &&
          (s.status === 'connected' ||
            (options.allowPendingTunnel && parentSshSessionId && s.status === 'connecting')) &&
          (!parentSshSessionId || s.id === parentSshSessionId),
      );
    if (!liveSsh) {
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

  const summary = buildTargetSummary(host, conn, options.allHosts, options.secrets);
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
