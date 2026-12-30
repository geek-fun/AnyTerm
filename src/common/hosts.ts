import type { Connection, SshAuthMethod } from '@/store/connectionStore';
import type { Secret } from '@/store/secretStore';
import type { Profile, RsaMode } from '@/views/ssh/components/desktop/profiles';

export type ConnectionProtocol = 'ssh' | 'rdp' | 'vnc';

export type DesktopPreferences = {
  rsa: RsaMode;
  sound: boolean;
  span: boolean;
  viewOnly: boolean;
};

export type ConnectionRecord = {
  id: string;
  hostId: string;
  label: string;
  protocol: ConnectionProtocol;
  hostOverride?: string | null;
  effectiveHost: string;
  port: number;
  username: string;
  secretId: string | null;
  authMethod: SshAuthMethod;
  identityFile?: string | null;
  agentSocket?: string | null;
  agentIdentity?: string | null;
  routeHops: string[];
  useSystemProxy: boolean;
  keepaliveSeconds?: number | null;
  sshOptions: string[];
  aiPrompt?: string | null;
  aiPermissions?: string | null;
  desktopTls: boolean;
  desktopResolution: string;
  desktopSshConnectionId?: string | null;
  desktopPreferences: DesktopPreferences;
  repairIssue?: string | null;
  revision: number;
  updatedAt: number;
};

export type HostSystemUpdate = {
  hostId: string;
  operatingSystem: string;
  revision: number;
  updatedAt: number;
};

export type HostRecord = {
  id: string;
  name: string;
  address: string;
  environment?: string | null;
  operatingSystem?: string | null;
  group?: string | null;
  tags: string[];
  color?: string | null;
  icon?: string | null;
  favorite: boolean;
  managedDeviceId?: string | null;
  revision: number;
  updatedAt: number;
  connections: ConnectionRecord[];
};

export type MigrationIdMapping = {
  sourceType: string;
  sourceId: string;
  hostId: string;
  connectionId: string;
};

export type AffectedConnection = {
  connectionId: string;
  label: string;
  protocol: ConnectionProtocol;
  account: string;
  inheritsHostAddress: boolean;
  previousHost: string;
  nextHost: string;
  port: number;
};

export type DependencyRef = {
  connectionId: string;
  hostId: string;
  hostName: string;
  label: string;
  protocol: ConnectionProtocol;
};

export type ConnectionDependencies = {
  connectionId: string;
  label: string;
  protocol: ConnectionProtocol;
  dependentJumps: DependencyRef[];
  dependentDesktops: DependencyRef[];
  forwardingRuleCount: number;
  blocked: boolean;
};

export type HostImpactPreview = {
  addressChanged: boolean;
  affectedConnections: AffectedConnection[];
  removedConnections: ConnectionDependencies[];
};

export type MoveConnectionPreview = {
  connectionId: string;
  fromHostId: string;
  fromHostName: string;
  toHostId: string;
  toHostName: string;
  preservesId: boolean;
  inheritsHostAddress: boolean;
  effectiveHostBefore: string;
  effectiveHostAfterInherit: string;
  trustScopeChanges: boolean;
  dependentJumps: DependencyRef[];
  dependentDesktops: DependencyRef[];
  forwardingRuleCount: number;
};

export const defaultDesktopPreferences = (): DesktopPreferences => ({
  rsa: 'off',
  sound: false,
  span: false,
  viewOnly: false,
});

export const defaultPortForProtocol = (protocol: ConnectionProtocol) => {
  if (protocol === 'rdp') return 3389;
  if (protocol === 'vnc') return 5900;
  return 22;
};

export const effectiveHostAddress = (
  hostAddress: string,
  conn: Pick<ConnectionRecord, 'hostOverride' | 'effectiveHost'>,
) => {
  const override = conn.hostOverride?.trim();
  if (override) return override;
  const fallback = hostAddress.trim();
  return fallback || conn.effectiveHost?.trim() || '';
};

export const sameSshTarget = (a: Connection, b: Connection) =>
  a.id === b.id &&
  a.host === b.host &&
  a.port === b.port &&
  a.username === b.username &&
  a.secretId === b.secretId &&
  a.authMethod === b.authMethod &&
  a.identityFile === b.identityFile &&
  a.agentSocket === b.agentSocket &&
  a.agentIdentity === b.agentIdentity &&
  !!a.useSystemProxy === !!b.useSystemProxy &&
  JSON.stringify(a.routeHops ?? []) === JSON.stringify(b.routeHops ?? []) &&
  JSON.stringify(a.sshOptions ?? []) === JSON.stringify(b.sshOptions ?? []);

export const formatEndpoint = (host: string, port: number) =>
  host.includes(':') && !host.startsWith('[') ? `[${host}]:${port}` : `${host}:${port}`;

export const usesPasswordLogin = (conn: Pick<ConnectionRecord, 'protocol' | 'authMethod'>) =>
  conn.protocol !== 'ssh' || conn.authMethod === 'password';

export const connectionAccount = (
  conn: Pick<ConnectionRecord, 'username' | 'secretId' | 'authMethod' | 'protocol'>,
  secrets: readonly Secret[] = [],
) => {
  const linked = conn.secretId ? secrets.find(s => s.id === conn.secretId) : undefined;
  if (usesPasswordLogin(conn) && conn.secretId !== null) {
    return linked?.type === 'PASSWORD' ? linked.username.trim() : '';
  }
  if (!conn.username.trim() && linked?.username?.trim()) return linked.username.trim();
  return conn.username.trim();
};

export const connectionToSshConnection = (host: HostRecord, conn: ConnectionRecord): Connection => {
  const effective = effectiveHostAddress(host.address, conn);
  return {
    id: conn.id,
    hostId: host.id,
    hostName: host.name,
    label: conn.label || undefined,
    environment: host.environment ?? null,
    operatingSystem: host.operatingSystem ?? null,
    repairIssue: conn.repairIssue ?? null,
    name: conn.label.trim() ? `${host.name} (${conn.label.trim()})` : host.name,
    host: effective,
    port: conn.port,
    username: conn.username,
    secretId: conn.secretId,
    authMethod: conn.authMethod,
    identityFile: conn.identityFile ?? null,
    agentSocket: conn.agentSocket ?? null,
    agentIdentity: conn.agentIdentity ?? null,
    routeHops: [...(conn.routeHops ?? [])],
    useSystemProxy: Boolean(conn.useSystemProxy),
    keepaliveSeconds: conn.keepaliveSeconds ?? null,
    group: host.group ?? null,
    tags: [...(host.tags ?? [])],
    color: host.color ?? null,
    icon: host.icon ?? null,
    sshOptions: [...(conn.sshOptions ?? [])],
    aiPrompt: conn.aiPrompt ?? null,
    aiPermissions: conn.aiPermissions ?? null,
  };
};

// Keep a snapshot of each hop. A saved ID can survive an address or account edit.
export const savedSshTarget = (
  host: HostRecord,
  connection: ConnectionRecord,
  hosts: readonly HostRecord[],
  secrets: readonly Secret[],
) => {
  const summary = buildTargetSummary(host, connection, hosts, secrets);
  const jumps = (connection.routeHops ?? []).map(id => {
    for (const owner of hosts) {
      const hop = owner.connections.find(item => item.id === id && item.protocol === 'ssh');
      if (hop && !hop.repairIssue)
        return {
          connection: connectionToSshConnection(owner, hop),
          revision: hop.revision,
          account: connectionAccount(hop, secrets),
        };
    }
    return null;
  });
  return {
    kind: 'ssh' as const,
    connection: connectionToSshConnection(host, connection),
    hostId: host.id,
    hostName: host.name,
    environment: host.environment ?? null,
    connectionLabel: connection.label,
    effectiveEndpoint: summary.effectiveEndpoint,
    routeSummary: summary.routeSummary,
    account: summary.account,
    revisions: [...jumps.map(hop => hop?.revision ?? -1), connection.revision],
    jumps,
  };
};

type SshSnapshot = Pick<ReturnType<typeof savedSshTarget>, 'connection'> &
  Partial<Pick<ReturnType<typeof savedSshTarget>, 'jumps' | 'account' | 'environment'>> & {
    username?: string;
  };

export const matchesSshTarget = (session: SshSnapshot, target: SshSnapshot) => {
  const account = session.username || session.account;
  const jumps = session.jumps ?? [];
  return (
    sameSshTarget(session.connection, target.connection) &&
    (!account || !target.account || account === target.account) &&
    (session.environment ?? null) === (target.environment ?? null) &&
    jumps.length === (target.jumps?.length ?? 0) &&
    jumps.every((hop, i) => {
      const next = target.jumps?.[i];
      return (
        hop &&
        next &&
        hop.account === next.account &&
        sameSshTarget(hop.connection, next.connection)
      );
    })
  );
};

export const legacyConnectionToHostRecord = (conn: Connection): HostRecord => {
  const id = conn.id ?? '';
  const hostId = conn.hostId ?? id;
  return {
    id: hostId,
    name: conn.hostName ?? conn.name,
    address: conn.host,
    environment: conn.environment ?? null,
    operatingSystem: conn.operatingSystem ?? null,
    group: conn.group ?? null,
    tags: [...(conn.tags ?? [])],
    color: conn.color ?? null,
    icon: conn.icon ?? null,
    favorite: false,
    managedDeviceId: null,
    revision: 1,
    updatedAt: 0,
    connections: [
      {
        id,
        hostId,
        label: conn.label ?? '',
        protocol: 'ssh',
        hostOverride: null,
        effectiveHost: conn.host,
        port: conn.port,
        username: conn.username,
        secretId: conn.secretId,
        authMethod: conn.authMethod ?? 'password',
        identityFile: conn.identityFile ?? null,
        agentSocket: conn.agentSocket ?? null,
        agentIdentity: conn.agentIdentity ?? null,
        routeHops: [...(conn.routeHops ?? [])],
        useSystemProxy: Boolean(conn.useSystemProxy),
        keepaliveSeconds: conn.keepaliveSeconds ?? null,
        sshOptions: [...(conn.sshOptions ?? [])],
        aiPrompt: conn.aiPrompt ?? null,
        aiPermissions: conn.aiPermissions ?? null,
        desktopTls: false,
        desktopResolution: '1920x1080',
        desktopSshConnectionId: null,
        desktopPreferences: defaultDesktopPreferences(),
        repairIssue: conn.repairIssue ?? null,
        revision: 1,
        updatedAt: 0,
      },
    ],
  };
};

export const connectionToDesktopProfile = (
  host: HostRecord,
  conn: ConnectionRecord,
  secrets: readonly Secret[] = [],
): Profile => ({
  id: conn.id,
  name: conn.label.trim() ? `${host.name} · ${conn.label.trim()}` : host.name,
  protocol: conn.protocol === 'rdp' ? 'rdp' : 'vnc',
  host: conn.desktopSshConnectionId ? '127.0.0.1' : effectiveHostAddress(host.address, conn),
  port: conn.port,
  username: connectionAccount(conn, secrets),
  resolution: conn.desktopResolution || '1920x1080',
  sshHostId: conn.desktopSshConnectionId ?? null,
  keychainId: conn.secretId ?? null,
  tls: conn.protocol === 'rdp' ? true : Boolean(conn.desktopTls),
  preferences: {
    rsa: conn.desktopPreferences?.rsa ?? 'off',
    sound: Boolean(conn.desktopPreferences?.sound),
    span: Boolean(conn.desktopPreferences?.span),
    viewOnly: Boolean(conn.desktopPreferences?.viewOnly),
  },
});

export const describeRoute = (
  conn: ConnectionRecord,
  allHosts: readonly HostRecord[],
  secrets: readonly Secret[] = [],
): string => {
  const findConn = (id: string) => {
    for (const host of allHosts) {
      const match = host.connections.find(c => c.id === id);
      if (match) return { host, conn: match };
    }
    return undefined;
  };
  if (conn.protocol !== 'ssh') {
    if (conn.desktopSshConnectionId) {
      const via = findConn(conn.desktopSshConnectionId);
      if (via) {
        const account = connectionAccount(via.conn, secrets);
        const label = account ? `${account}@${via.host.name}` : via.host.name;
        return `SSH · ${label} → 127.0.0.1:${conn.port}`;
      }
      return `SSH · ${conn.desktopSshConnectionId}`;
    }
    return 'Direct';
  }
  const parts: string[] = [];
  if (conn.useSystemProxy) parts.push('Proxy');
  for (const hopId of conn.routeHops ?? []) {
    const hop = findConn(hopId);
    parts.push(
      hop ? (hop.conn.label ? `${hop.host.name} (${hop.conn.label})` : hop.host.name) : hopId,
    );
  }
  return parts.length ? parts.join(' → ') : 'Direct';
};

export const buildTargetSummary = (
  host: Pick<HostRecord, 'name' | 'address' | 'environment'>,
  conn: ConnectionRecord,
  allHosts: readonly HostRecord[],
  secrets: readonly Secret[] = [],
) => {
  const account = connectionAccount(conn, secrets);
  const effective = conn.desktopSshConnectionId
    ? `127.0.0.1:${conn.port}`
    : formatEndpoint(effectiveHostAddress(host.address, conn), conn.port);
  const route = describeRoute(conn, allHosts, secrets);
  return {
    hostName: host.name,
    environment: host.environment ?? null,
    protocol: conn.protocol,
    label: conn.label.trim(),
    account,
    effectiveEndpoint: account ? `${account}@${effective}` : effective,
    rawEndpoint: effective,
    routeSummary: route,
  };
};

/**
 * Compares shell-reported host/user hints (from OSC 7 or prompts) against the verified
 * SSH transport target. Hints are never trusted to retarget SFTP or grant tool access;
 * they only warn the operator when a terminal may have hopped into another host/container.
 */
export type TargetContextMatch = {
  state: 'matched' | 'mismatch' | 'unknown';
  hintHost?: string;
  hintUser?: string;
};

const normalizeHostToken = (value?: string | null) =>
  (value ?? '').trim().toLowerCase().replace(/\.$/, '');

export const evaluateShellTargetContext = (
  expectedHost: string,
  expectedUser: string | undefined,
  hintHost?: string | null,
  hintUser?: string | null,
): TargetContextMatch => {
  const cleanHintHost = hintHost?.trim() ?? '';
  const cleanHintUser = hintUser?.trim() ?? '';
  if (!cleanHintHost && !cleanHintUser) {
    return { state: 'unknown' };
  }
  const expected = normalizeHostToken(expectedHost);
  const actual = normalizeHostToken(cleanHintHost);
  const shortAlias = (short: string, full: string) =>
    !short.includes('.') && !/^\d+$/.test(short) && full.startsWith(short + '.');
  const hostDiffers =
    Boolean(actual && expected) &&
    actual !== expected &&
    !shortAlias(actual, expected) &&
    !shortAlias(expected, actual);
  const userDiffers =
    Boolean(cleanHintUser) &&
    Boolean(expectedUser?.trim()) &&
    cleanHintUser !== expectedUser?.trim();
  if (hostDiffers || userDiffers) {
    return {
      state: 'mismatch',
      hintHost: cleanHintHost || undefined,
      hintUser: cleanHintUser || undefined,
    };
  }
  return {
    state: 'matched',
    hintHost: cleanHintHost || undefined,
    hintUser: cleanHintUser || undefined,
  };
};
