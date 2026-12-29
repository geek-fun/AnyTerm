import { enqueueDesktopInput, type InputEvent } from '@/views/ssh/components/desktop/protocol';
import {
  buildTargetSummary,
  connectionAccount,
  connectionToDesktopProfile,
  savedSshTarget,
  matchesSshTarget,
  defaultDesktopPreferences,
  effectiveHostAddress,
  evaluateShellTargetContext,
  type ConnectionRecord,
  type HostRecord,
} from '@/common/hosts';
import {
  eligibleBroadcastIds,
  parseStoredLayout,
  replacePane,
  serializeSafeLayout,
  splitSeparators,
  swapInTree,
  terminalPanes,
  updateRatioAtPath,
} from '@/common/workspaceTree';
import type { PaneTree, WorkspaceSession } from '@/store/sessionStore';

const password = {
  id: 'key-pw-1',
  name: 'Studio',
  username: 'designer',
  type: 'PASSWORD',
} as import('@/store/secretStore').Secret;
const makeHost = (): HostRecord => ({
  id: 'host-ws03',
  name: 'Design workstation',
  address: 'ws-03.example',
  environment: 'production',
  group: 'Studio',
  tags: ['workstation'],
  color: 'blue',
  icon: 'monitor',
  favorite: false,
  managedDeviceId: null,
  revision: 1,
  updatedAt: 1,
  connections: [
    {
      id: 'conn-ssh-ops',
      hostId: 'host-ws03',
      label: 'Ops',
      protocol: 'ssh',
      hostOverride: null,
      effectiveHost: 'ws-03.example',
      port: 22,
      username: 'ops',
      secretId: null,
      authMethod: 'agent',
      routeHops: [],
      useSystemProxy: false,
      sshOptions: [],
      desktopTls: false,
      desktopResolution: '1920x1080',
      desktopSshConnectionId: null,
      desktopPreferences: defaultDesktopPreferences(),
      revision: 1,
      updatedAt: 1,
    },
    {
      id: 'conn-rdp-designer',
      hostId: 'host-ws03',
      label: 'Designer',
      protocol: 'rdp',
      hostOverride: '127.0.0.1',
      effectiveHost: '127.0.0.1',
      port: 3389,
      username: '',
      secretId: 'key-pw-1',
      authMethod: 'password',
      routeHops: [],
      useSystemProxy: false,
      sshOptions: [],
      desktopTls: true,
      desktopResolution: '1920x1080',
      desktopSshConnectionId: 'conn-ssh-ops',
      desktopPreferences: { rsa: 'off', sound: true, span: false, viewOnly: true },
      revision: 1,
      updatedAt: 1,
    },
  ],
});

describe('unified hosts and mixed workspace pure transforms', () => {
  test('uses the linked password account across protocols and never guesses a missing account', () => {
    const host = makeHost();
    for (const protocol of ['ssh', 'rdp', 'vnc'] as const) {
      const conn = { ...host.connections[1]!, protocol, username: 'obsolete' };
      expect(connectionAccount(conn, [password])).toBe('designer');
      expect(connectionAccount(conn, [])).toBe('');
      expect(connectionAccount({ ...conn, secretId: null }, [password])).toBe('obsolete');
      if (protocol === 'ssh') {
        const previous = savedSshTarget(host, conn, [host], [password]);
        const current = savedSshTarget(
          host,
          conn,
          [host],
          [{ ...password, username: 'different' }],
        );
        expect(matchesSshTarget(previous, current)).toBe(false);
      } else {
        expect(connectionToDesktopProfile(host, conn, [password])).toMatchObject({
          username: 'designer',
          keychainId: password.id,
        });
      }
    }
  });

  test('computes effective addresses, route summaries, and shell target mismatch hints', () => {
    const host = makeHost();
    const ssh = host.connections[0] as ConnectionRecord;
    const rdp = host.connections[1] as ConnectionRecord;

    expect(effectiveHostAddress(host.address, ssh)).toBe('ws-03.example');
    expect(effectiveHostAddress(host.address, rdp)).toBe('127.0.0.1');

    const rdpSummary = buildTargetSummary(host, rdp, [host], [password]);
    expect(rdpSummary.effectiveEndpoint).toBe('designer@127.0.0.1:3389');
    expect(rdpSummary.routeSummary).toContain('ops@Design workstation');
    expect(rdpSummary.environment).toBe('production');

    expect(evaluateShellTargetContext('10.1.1.2', 'ops', '10.1.1.3', 'ops').state).toBe('mismatch');
    expect(evaluateShellTargetContext('db.prod', 'ops', 'db.staging', 'ops').state).toBe(
      'mismatch',
    );
    expect(evaluateShellTargetContext('ws-03.example', 'ops', null, null).state).toBe('unknown');
    expect(evaluateShellTargetContext('ws-03.example', 'ops', 'ws-03', 'ops').state).toBe(
      'matched',
    );
    expect(
      evaluateShellTargetContext('ws-03.example', 'ops', 'inner-db.internal', 'root').state,
    ).toBe('mismatch');
  });

  test('computes weighted split bounds, separators, swaps, removals, and terminal-only broadcast eligibility', () => {
    let tree: PaneTree = {
      direction: 'side',
      ratio: 0.5,
      first: 'rdp-1',
      second: {
        direction: 'below',
        ratio: 0.5,
        first: 'ssh-1',
        second: 'files-1',
      },
    };

    // Only SSH/local panes are eligible for broadcast (never RDP/VNC/Files).
    expect(
      eligibleBroadcastIds(tree, [
        { id: 'rdp-1', kind: 'rdp' },
        { id: 'ssh-1', kind: 'ssh' },
        { id: 'files-1', kind: 'files' },
      ]),
    ).toEqual(['ssh-1']);

    tree = updateRatioAtPath(tree, [], 0.35);
    const bounds = terminalPanes(tree);
    expect(bounds.find(b => b.id === 'rdp-1')?.bounds.width).toBeCloseTo(35, 1);
    expect(bounds.find(b => b.id === 'ssh-1')?.bounds.width).toBeCloseTo(65, 1);
    expect(splitSeparators(tree)).toHaveLength(2);

    const swapped = swapInTree(tree, 'rdp-1', 'ssh-1');
    expect(terminalPanes(swapped)[0].id).toBe('ssh-1');

    const pruned = replacePane(swapped, 'files-1');
    expect(pruned && terminalPanes(pruned).map(p => p.id)).toEqual(['ssh-1', 'rdp-1']);
  });

  test('serializes safe v2 layout without secrets or unsaved quick-connects and parses legacy v1', () => {
    const host = makeHost();
    const sessions: WorkspaceSession[] = [
      {
        id: 'ssh-1',
        tabId: 'tab-1',
        status: 'connected',
        kind: 'ssh',
        hostId: host.id,
        hostName: host.name,
        connection: {
          id: 'conn-ssh-ops',
          name: host.name,
          host: 'ws-03.example',
          port: 22,
          username: 'ops',
          secretId: 'secret-id-must-not-leak',
          authMethod: 'password',
        },
        tmux: { id: 1, server: 100, created: 200, name: 'dev', attached: 1 },
      },
      {
        id: 'rdp-1',
        tabId: 'tab-1',
        status: 'disconnected',
        kind: 'rdp',
        hostId: host.id,
        hostName: host.name,
        connectionId: 'conn-rdp-designer',
        account: 'designer',
        effectiveEndpoint: 'designer@127.0.0.1:3389',
        routeSummary: 'SSH',
        profile: {
          id: 'conn-rdp-designer',
          name: host.name,
          protocol: 'rdp',
          host: '127.0.0.1',
          port: 3389,
          username: 'designer',
          resolution: '1920x1080',
          sshHostId: 'conn-ssh-ops',
          keychainId: 'key-pw-1',
          tls: true,
          preferences: { rsa: 'off', sound: false, span: false, viewOnly: true },
        },
        parentSshSessionId: 'ssh-1',
        viewOnly: true,
        windowMode: 'embedded',
        displayWindows: [],
        termination: {
          reason: 'localTakeover',
          retryable: false,
          detail: 'Replaced by local session',
        },
      },
      {
        id: 'vnc-ephemeral',
        tabId: 'tab-2',
        status: 'connected',
        kind: 'vnc',
        hostName: 'Quick Box',
        account: '',
        effectiveEndpoint: 'internal-secret.local:5900',
        routeSummary: 'Direct',
        profile: {
          id: '',
          name: 'Quick Box',
          protocol: 'vnc',
          host: 'internal-secret.local',
          port: 5900,
          username: '',
          resolution: '1280x720',
          sshHostId: null,
          keychainId: null,
          tls: false,
          preferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
        },
        viewOnly: false,
        windowMode: 'embedded',
        displayWindows: [],
        quickConnect: true,
      },
    ];

    const layout = serializeSafeLayout(
      [
        {
          tree: { direction: 'side', ratio: 0.4, first: 'ssh-1', second: 'rdp-1' },
          focusedId: 'rdp-1',
        },
        { tree: 'vnc-ephemeral', focusedId: 'vnc-ephemeral' },
      ],
      sessions,
      'rdp-1',
    )!;

    const json = JSON.stringify(layout);
    expect(json).not.toContain('internal-secret.local');
    expect(json).not.toContain('secret-id-must-not-leak');
    expect(json).not.toContain('key-pw-1');
    expect(layout.tabs).toHaveLength(1);
    expect(layout.panes).toHaveLength(2);
    expect(layout.panes.find(p => p.kind === 'rdp')?.viewOnly).toBe(true);
    expect(layout.panes.find(p => p.kind === 'rdp')?.lastTermination).toBe('localTakeover');

    // Legacy v1 layout compatibility.
    const v1 = parseStoredLayout(
      null,
      JSON.stringify({
        tabs: [{ tree: 'p1', focusedId: 'p1' }],
        panes: [{ id: 'p1', host: 'conn-ssh-ops' }],
        activeId: 'p1',
      }),
    )!;
    expect(v1.version).toBe(2);
    expect(v1.panes[0].kind).toBe('ssh');
    expect(v1.panes[0].connectionId).toBe('conn-ssh-ops');
  });
});

test('invalid or deeply nested v2 layouts fall back without traversing arbitrary trees', () => {
  const valid = {
    tabs: [{ tree: 's', focusedId: 's' }],
    panes: [{ id: 's', host: 'host' }],
    activeId: 's',
  };
  const legacy = JSON.stringify(valid);
  const current = {
    ...valid,
    version: 2,
    panes: [{ id: 's', kind: 'ssh', connectionId: 'connection' }],
  };
  const deep = Array.from({ length: 50 }).reduce<unknown>(
    first => ({ first, second: 's', direction: 'below' }),
    's',
  );
  for (const invalid of [
    null,
    { ...current, panes: [null] },
    { ...current, tabs: [null] },
    { ...current, tabs: [{ tree: deep, focusedId: 's' }] },
    { ...current, panes: [...current.panes, ...current.panes] },
  ]) {
    expect(parseStoredLayout(JSON.stringify(invalid), legacy)?.panes[0].connectionId).toBe('host');
  }
  expect(parseStoredLayout('{', legacy)?.panes[0].kind).toBe('ssh');
  expect(replacePane('present', 'absent', 'replacement')).toBeUndefined();
});

test('desktop input coalesces motion without losing button transitions and bounds backlog', () => {
  const queue: InputEvent[] = [];
  const move = (x: number, mask: number) =>
    enqueueDesktopInput(queue, [{ kind: 'pointer', mask, x, y: 0 }]);
  move(0, 0);
  move(1, 0);
  move(2, 0);
  move(3, 1);
  move(4, 0);
  expect(queue).toMatchObject([
    { x: 0, mask: 0 },
    { x: 2, mask: 0 },
    { x: 3, mask: 1 },
    { x: 4, mask: 0 },
  ]);
  const key: InputEvent = { kind: 'key', keysym: 65, down: true };
  expect(enqueueDesktopInput(queue, Array(1020).fill(key))).toBe(true);
  expect(enqueueDesktopInput(queue, [key])).toBe(false);
  expect(queue).toHaveLength(1024);
});

test('a drag keeps the initial press and release on both sides of a long motion burst', () => {
  const queue: InputEvent[] = [];
  const move = (x: number, mask: number) =>
    enqueueDesktopInput(queue, [{ kind: 'pointer', mask, x, y: 0 }]);
  for (let x = 0; x < 2000; x++) move(x, 1);
  move(2000, 5);
  move(2001, 1);
  for (let x = 2002; x < 4000; x++) move(x, 0);
  expect(queue).toMatchObject([
    { x: 0, mask: 1 },
    { x: 1, mask: 1 },
    { x: 1999, mask: 1 },
    { x: 2000, mask: 5 },
    { x: 2001, mask: 1 },
    { x: 2002, mask: 0 },
    { x: 3999, mask: 0 },
  ]);
});

test('saved SSH reuse checks the resolved account, route and jump snapshots', () => {
  const host = makeHost();
  const connection = host.connections[0];
  const jump = { ...connection, id: 'gateway', hostId: 'jump', username: 'relay' };
  const gateway = { ...host, id: 'jump', address: 'jump.example.test', connections: [jump] };
  connection.routeHops = ['gateway'];
  const target = () => savedSshTarget(host, connection, [host, gateway], []);
  const original = target();
  host.name = 'A renamed host';
  expect(matchesSshTarget(original, target())).toBe(true);
  expect(matchesSshTarget({ ...original, username: 'different' }, target())).toBe(false);
  gateway.address = 'other.example.test';
  expect(matchesSshTarget(original, target())).toBe(false);
  gateway.address = 'jump.example.test';
  jump.username = 'admin';
  expect(matchesSshTarget(original, target())).toBe(false);
  jump.username = 'relay';
  connection.useSystemProxy = true;
  expect(matchesSshTarget(original, target())).toBe(false);
  connection.useSystemProxy = false;
  connection.routeHops = [];
  expect(matchesSshTarget(original, target())).toBe(false);
});
