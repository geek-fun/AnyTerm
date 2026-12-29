import { touchTerminal } from '@/composables/usePlatform';
import { useHostLibrary } from './hostLibrary';
import { defineStore } from 'pinia';
import { ulid } from 'ulidx';
import { useConnectionStore, type Connection } from './connectionStore';
import { useSecretStore } from './secretStore';
import type { LocalShell } from '@/common/localShells';
import {
  buildTargetSummary,
  savedSshTarget,
  matchesSshTarget,
  formatEndpoint,
  connectionToDesktopProfile,
  type HostRecord,
} from '@/common/hosts';
import type {
  DesktopDiagnostics,
  DesktopTerminationInfo,
  DesktopTerminationReason,
  Profile,
} from '@/views/ssh/components/desktop/profiles';
import {
  clampRatio,
  LAYOUT_V1_KEY,
  LAYOUT_V2_KEY,
  parseStoredLayout,
  replacePane,
  serializeSafeLayout,
  splitSeparators,
  swapInTree,
  terminalPanes,
  updateRatioAtPath,
} from '@/common/workspaceTree';

export { serializeSafeLayout, splitSeparators, terminalPanes };
export type { DesktopDiagnostics, DesktopTerminationInfo, DesktopTerminationReason };

export const MAX_TERMINAL_SESSIONS = 10;
export const MAX_WORKSPACE_SESSIONS = 20;

export type SessionStatus = 'connecting' | 'connected' | 'disconnected' | 'error';
export type SplitDirection = 'side' | 'below';
export type SplitPathStep = 'first' | 'second';

export type SplitNode = {
  direction: SplitDirection;
  ratio?: number;
  first: PaneTree;
  second: PaneTree;
};

export type PaneTree = string | SplitNode;

export type TerminalTab = {
  id: string;
  tree: PaneTree;
  focusedId: string;
  broadcast: boolean;
  maximizedId?: string;
};

export type PaneBounds = { left: number; top: number; width: number; height: number };

export type SplitSeparator = {
  key: string;
  path: SplitPathStep[];
  direction: SplitDirection;
  ratio: number;
  bounds: PaneBounds;
};

export const sessionStatusTone = (status?: SessionStatus) => {
  if (status === 'connected') return 'success';
  if (status === 'error') return 'error';
  if (status === 'disconnected') return 'warning';
  return undefined;
};

export type Multiplexer = {
  id: number;
  server: number;
  created: number;
  name: string;
  attached: number;
};

export type DesktopWindowMode = 'embedded' | 'window' | 'mini';

type SessionBase = {
  id: string;
  tabId: string;
  status: SessionStatus;
  username?: string;
  error?: string;
  launchKey?: string;
  termination?: DesktopTerminationInfo;
  restoreKind?: 'fresh' | 'tmux' | 'takeover_paused';
};

export type SshTarget = {
  kind: 'ssh';
  connection: Connection;
  account?: string;
  revisions?: number[];
  jumps?: ReturnType<typeof savedSshTarget>['jumps'];
  hostId?: string;
  hostName?: string;
  environment?: string | null;
  connectionLabel?: string;
  effectiveEndpoint?: string;
  routeSummary?: string;
  tmux?: Multiplexer;
  retried?: boolean;
  lastVerifiedCwd?: string;
  shellHintHost?: string;
  shellUncertain?: boolean;
  shellHintUser?: string;
};

export type LocalTarget = {
  kind: 'local';
  shell: LocalShell;
};

export type DesktopTarget = {
  kind: 'rdp' | 'vnc';
  hostId?: string;
  hostName: string;
  environment?: string | null;
  connectionId?: string;
  connectionLabel?: string;
  account: string;
  effectiveEndpoint: string;
  routeSummary: string;
  profile: Profile;
  parentSshSessionId?: string;
  viewOnly: boolean;
  windowMode: DesktopWindowMode;
  detachedWindowLabel?: string | null;
  displayWindows: { displayId: number; windowLabel: string }[];
  diagnostics?: DesktopDiagnostics;
  autoConnect?: boolean;
  quickConnect?: boolean;
};

export type FilesTarget = {
  kind: 'files';
  hostId?: string;
  hostName: string;
  environment?: string | null;
  connectionId: string;
  connectionLabel?: string;
  account: string;
  effectiveEndpoint: string;
  routeSummary: string;
  parentSshSessionId: string;
  requestedFile?: { path: string };
  attached?: boolean;
};

export type SshSession = SessionBase & SshTarget;
export type LocalSession = SessionBase & LocalTarget;
export type DesktopSession = SessionBase & DesktopTarget;
export type FilesSession = SessionBase & FilesTarget;
export type TerminalSession = SshSession | LocalSession;
export type WorkspaceSession = SshSession | LocalSession | DesktopSession | FilesSession;
export type WorkspaceTarget = SshTarget | LocalTarget | DesktopTarget | FilesTarget;

export const isTerminalSession = (session?: WorkspaceSession): session is TerminalSession =>
  Boolean(session && (session.kind === 'ssh' || session.kind === 'local'));

export const isDesktopSession = (session?: WorkspaceSession): session is DesktopSession =>
  Boolean(session && (session.kind === 'rdp' || session.kind === 'vnc'));

export const isFilesSession = (session?: WorkspaceSession): session is FilesSession =>
  Boolean(session && session.kind === 'files');

export type SavedLayoutPane = {
  id: string;
  kind: 'ssh' | 'local' | 'rdp' | 'vnc' | 'files';
  hostId?: string;
  host?: string; // legacy v1 SSH connection ID alias
  connectionId?: string;
  shell?: string;
  parentPaneId?: string;
  tmux?: Pick<Multiplexer, 'id' | 'server' | 'created'>;
  viewOnly?: boolean;
  lastVerifiedCwd?: string;
  windowMode?: DesktopWindowMode;
  lastTermination?: DesktopTerminationReason;
};

export type WorkspaceLayout = {
  version: 2;
  tabs: Pick<TerminalTab, 'tree' | 'focusedId'>[];
  panes: SavedLayoutPane[];
  activeId: string;
};

export type SkippedRestoreItem = {
  paneId: string;
  kind: SavedLayoutPane['kind'];
  connectionId?: string;
  reason: 'missing' | 'repair_required' | 'parent_missing' | 'unsupported';
};

export type RestoreReport = {
  restored: number;
  skipped: number;
  skippedItems: SkippedRestoreItem[];
};

const readLayout = (): WorkspaceLayout | undefined => {
  try {
    return parseStoredLayout(
      localStorage.getItem(LAYOUT_V2_KEY),
      localStorage.getItem(LAYOUT_V1_KEY),
      MAX_WORKSPACE_SESSIONS,
      MAX_TERMINAL_SESSIONS,
    );
  } catch {
    return undefined;
  }
};

const resolveTarget = (target: SshTarget): SshTarget | null => {
  const hosts = useConnectionStore();
  const saved = hosts.findConnectionById(target.connection.id);
  if (
    target.connection.repairIssue ||
    saved?.connection.repairIssue ||
    (saved && saved.connection.protocol !== 'ssh')
  )
    return null;
  return saved
    ? {
        ...target,
        ...savedSshTarget(
          saved.host,
          saved.connection,
          hosts.hostRecords,
          useSecretStore().secrets,
        ),
      }
    : target;
};

export const useSessionStore = defineStore('terminalSessions', {
  state: () => ({
    sessions: [] as WorkspaceSession[],
    tabs: [] as TerminalTab[],
    activeId: '',
    // Kept as compatibility mirror (empty string when active pane is in unified tabs).
    activeWorkspaceId: '',
    previousLayout: readLayout(),
    lastRestoreReport: null as RestoreReport | null,
  }),
  getters: {
    canOpenTerminal: state =>
      state.sessions.length < MAX_WORKSPACE_SESSIONS &&
      state.sessions.filter(isTerminalSession).length < MAX_TERMINAL_SESSIONS,
    terminalSessions: state => state.sessions.filter(isTerminalSession),
    sshSessions: state => state.sessions.filter((s): s is SshSession => s.kind === 'ssh'),
    desktopSessions: state => state.sessions.filter(isDesktopSession),
    filesSessions: state => state.sessions.filter(isFilesSession),
    activeSession: state => state.sessions.find(session => session.id === state.activeId),
    activeTerminalSession(): TerminalSession | undefined {
      const s = this.activeSession;
      return isTerminalSession(s) ? s : undefined;
    },
    activeTab(): TerminalTab | undefined {
      return this.tabs.find(tab => tab.id === this.activeSession?.tabId);
    },
  },
  actions: {
    eligibleBroadcastPanes(tabId: string): TerminalSession[] {
      const tab = this.tabs.find(t => t.id === tabId);
      if (!tab || tab.maximizedId) return [];
      const ids = new Set(terminalPanes(tab.tree).map(p => p.id));
      return this.sessions.filter(
        (s): s is TerminalSession => ids.has(s.id) && isTerminalSession(s),
      );
    },
    saveLayout(remember: boolean) {
      if (!remember) {
        this.discardLayout();
        return;
      }
      if (!this.sessions.length && this.previousLayout) return;
      const layout = serializeSafeLayout(this.tabs, this.sessions, this.activeId);
      try {
        if (layout) {
          localStorage.setItem(LAYOUT_V2_KEY, JSON.stringify(layout));
          localStorage.removeItem(LAYOUT_V1_KEY);
        } else {
          localStorage.removeItem(LAYOUT_V2_KEY);
          localStorage.removeItem(LAYOUT_V1_KEY);
        }
        this.previousLayout = undefined;
      } catch {
        /* Storage can be disabled by the webview. */
      }
    },
    discardLayout() {
      this.previousLayout = undefined;
      try {
        localStorage.removeItem(LAYOUT_V2_KEY);
        localStorage.removeItem(LAYOUT_V1_KEY);
      } catch {
        /* Storage can be disabled by the webview. */
      }
    },
    restoreLayout(hostsOrRecords: (Connection | HostRecord)[], shells: readonly LocalShell[]) {
      const snapshot = this.previousLayout;
      if (!snapshot || this.sessions.length) return 0;

      // Support both unified HostRecord[] and legacy Connection[] callers.
      const hostRecords: HostRecord[] = [];
      const legacyConnections: Connection[] = [];
      for (const item of hostsOrRecords) {
        if ('connections' in item && Array.isArray(item.connections)) hostRecords.push(item);
        else legacyConnections.push(item as Connection);
      }
      const findConnRecord = (id?: string) => {
        if (!id) return undefined;
        for (const host of hostRecords) {
          const conn = host.connections.find(c => c.id === id);
          if (conn) return { host, conn };
        }
        return undefined;
      };

      const secrets = useSecretStore().secrets;
      const ids = new Map<string, string>();
      const skippedItems: SkippedRestoreItem[] = [];
      const referenced = new Set(
        snapshot.tabs.flatMap(tab => terminalPanes(tab.tree).map(p => p.id)),
      );
      const panes = snapshot.panes
        .filter(p => referenced.has(p.id))
        .slice(0, MAX_WORKSPACE_SESSIONS);

      // First pass: restore SSH & local panes so parentSshSessionId links resolve cleanly.
      const paneEntries = new Map<string, WorkspaceSession>();
      for (const pane of panes) {
        if (paneEntries.size >= MAX_TERMINAL_SESSIONS) break;
        const connId = pane.connectionId ?? pane.host;
        if (pane.kind === 'local') {
          const shell = !touchTerminal && shells.find(s => s.id === pane.shell);
          if (!shell) {
            skippedItems.push({ paneId: pane.id, kind: 'local', reason: 'unsupported' });
            continue;
          }
          const id = ulid();
          ids.set(pane.id, id);
          paneEntries.set(pane.id, {
            id,
            tabId: '',
            kind: 'local',
            shell: { ...shell },
            status: 'connecting',
            restoreKind: 'fresh',
          });
        } else if (pane.kind === 'ssh') {
          const tmux = pane.tmux;
          if (
            tmux &&
            ![tmux.id, tmux.server, tmux.created].every(n => Number.isSafeInteger(n) && n >= 0)
          ) {
            skippedItems.push({
              paneId: pane.id,
              kind: 'ssh',
              connectionId: connId,
              reason: 'missing',
            });
            continue;
          }
          const found = findConnRecord(connId);
          if (found?.conn.protocol === 'ssh') {
            if (found.conn.repairIssue) {
              skippedItems.push({
                paneId: pane.id,
                kind: 'ssh',
                connectionId: connId,
                reason: 'repair_required',
              });
              continue;
            }
            const id = ulid();
            ids.set(pane.id, id);
            paneEntries.set(pane.id, {
              id,
              tabId: '',
              ...savedSshTarget(found.host, found.conn, hostRecords, secrets),
              lastVerifiedCwd: pane.lastVerifiedCwd,
              status: 'connecting',
              restoreKind: tmux ? 'tmux' : 'fresh',
              tmux: tmux
                ? {
                    id: tmux.id,
                    server: tmux.server,
                    created: tmux.created,
                    attached: 0,
                    name: '$' + tmux.id,
                  }
                : undefined,
            });
          } else {
            const legacy = legacyConnections.find(c => c.id && c.id === connId);
            if (!legacy) {
              skippedItems.push({
                paneId: pane.id,
                kind: 'ssh',
                connectionId: connId,
                reason: 'missing',
              });
              continue;
            }
            const id = ulid();
            ids.set(pane.id, id);
            paneEntries.set(pane.id, {
              id,
              tabId: '',
              kind: 'ssh',
              connection: { ...legacy },
              lastVerifiedCwd: pane.lastVerifiedCwd,
              status: 'connecting',
              restoreKind: tmux ? 'tmux' : 'fresh',
              tmux: tmux
                ? {
                    id: tmux.id,
                    server: tmux.server,
                    created: tmux.created,
                    attached: 0,
                    name: '$' + tmux.id,
                  }
                : undefined,
            });
          }
        }
      }

      // Second pass: restore RDP/VNC & Files panes after SSH panes have IDs.
      for (const pane of panes) {
        const connId = pane.connectionId ?? pane.host;
        if (pane.kind === 'rdp' || pane.kind === 'vnc') {
          if (touchTerminal) {
            skippedItems.push({
              paneId: pane.id,
              kind: pane.kind,
              connectionId: connId,
              reason: 'unsupported',
            });
            continue;
          }
          const found = findConnRecord(connId);
          if (!found || found.conn.protocol !== pane.kind) {
            skippedItems.push({
              paneId: pane.id,
              kind: pane.kind,
              connectionId: connId,
              reason: 'missing',
            });
            continue;
          }
          if (found.conn.repairIssue) {
            skippedItems.push({
              paneId: pane.id,
              kind: pane.kind,
              connectionId: connId,
              reason: 'repair_required',
            });
            continue;
          }
          const parentSsh = pane.parentPaneId ? ids.get(pane.parentPaneId) : undefined;
          const parent = pane.parentPaneId ? paneEntries.get(pane.parentPaneId) : undefined;
          // Restoring an old tunnel must never silently change the route to direct.
          const tunnel = found.conn.desktopSshConnectionId;
          if (
            tunnel
              ? !parentSsh || parent?.kind !== 'ssh' || parent.connection.id !== tunnel
              : Boolean(pane.parentPaneId)
          ) {
            skippedItems.push({
              paneId: pane.id,
              kind: pane.kind,
              connectionId: connId,
              reason: 'parent_missing',
            });
            continue;
          }
          const id = ulid();
          ids.set(pane.id, id);
          const summary = buildTargetSummary(found.host, found.conn, hostRecords, secrets);
          const blockedAutoReconnect =
            pane.lastTermination === 'localTakeover' ||
            pane.lastTermination === 'serverEnded' ||
            pane.lastTermination === 'permissionRevoked';
          const autoConnect = !blockedAutoReconnect && Boolean(found.conn.secretId);
          paneEntries.set(pane.id, {
            id,
            tabId: '',
            kind: pane.kind,
            hostId: found.host.id,
            hostName: found.host.name,
            environment: found.host.environment ?? null,
            connectionId: found.conn.id,
            connectionLabel: found.conn.label,
            account: summary.account,
            effectiveEndpoint: summary.effectiveEndpoint,
            routeSummary: summary.routeSummary,
            profile: connectionToDesktopProfile(found.host, found.conn, secrets),
            parentSshSessionId: parentSsh,
            viewOnly: Boolean(pane.viewOnly || found.conn.desktopPreferences?.viewOnly),
            windowMode: 'embedded',
            detachedWindowLabel: null,
            displayWindows: [],
            status: autoConnect ? 'connecting' : 'disconnected',
            autoConnect,
            restoreKind: blockedAutoReconnect ? 'takeover_paused' : 'fresh',
            termination: blockedAutoReconnect
              ? {
                  reason: pane.lastTermination!,
                  retryable: false,
                  detail: pane.lastTermination!,
                }
              : undefined,
          });
        } else if (pane.kind === 'files') {
          const parentSsh = pane.parentPaneId ? ids.get(pane.parentPaneId) : undefined;
          const found = findConnRecord(connId);
          const parent = pane.parentPaneId ? paneEntries.get(pane.parentPaneId) : undefined;
          if (
            !parentSsh ||
            found?.conn.protocol !== 'ssh' ||
            parent?.kind !== 'ssh' ||
            parent.connection.id !== found.conn.id
          ) {
            skippedItems.push({
              paneId: pane.id,
              kind: 'files',
              connectionId: connId,
              reason: 'parent_missing',
            });
            continue;
          }
          const id = ulid();
          ids.set(pane.id, id);
          const summary = buildTargetSummary(found.host, found.conn, hostRecords, secrets);
          paneEntries.set(pane.id, {
            id,
            tabId: '',
            kind: 'files',
            hostId: found.host.id,
            hostName: found.host.name,
            environment: found.host.environment ?? null,
            connectionId: found.conn.id,
            connectionLabel: found.conn.label,
            account: summary.account,
            effectiveEndpoint: summary.effectiveEndpoint,
            routeSummary: summary.routeSummary,
            parentSshSessionId: parentSsh,
            status: 'connecting',
            restoreKind: 'fresh',
          });
        }
      }

      const usedOldIds = new Set<string>();
      for (const tab of snapshot.tabs) {
        const tabId = ulid();
        const restore = (node: PaneTree): PaneTree | undefined => {
          if (typeof node === 'string') {
            if (usedOldIds.has(node)) return;
            const entry = paneEntries.get(node);
            if (!entry) return;
            usedOldIds.add(node);
            entry.tabId = tabId;
            this.sessions.push(entry);
            return entry.id;
          }
          if (node.direction !== 'side' && node.direction !== 'below') return;
          const first = restore(node.first);
          const second = restore(node.second);
          return first && second
            ? { direction: node.direction, ratio: clampRatio(node.ratio), first, second }
            : (first ?? second);
        };
        const tree = restore(tab?.tree);
        if (!tree) continue;
        const panes = terminalPanes(tree);
        const focusedId = panes.find(p => p.id === ids.get(tab.focusedId))?.id ?? panes[0].id;
        this.tabs.push({ id: tabId, tree, focusedId, broadcast: false });
      }

      const skipped = snapshot.panes.length - usedOldIds.size;
      const requested = usedOldIds.has(snapshot.activeId) ? ids.get(snapshot.activeId) : undefined;
      this.activeId = '';
      this.activate(requested ?? this.tabs[0]?.focusedId ?? '');
      this.activeWorkspaceId = '';
      this.lastRestoreReport = {
        restored: usedOldIds.size,
        skipped,
        skippedItems,
      };
      this.discardLayout();
      return skipped;
    },
    activate(id: string) {
      const session = this.sessions.find(entry => entry.id === id);
      const tab = this.tabs.find(entry => entry.id === session?.tabId);
      if (!tab) return;
      if (tab.maximizedId && tab.maximizedId !== id) tab.maximizedId = undefined;
      tab.focusedId = id;
      this.activeWorkspaceId = '';
      this.activeId = id;
    },
    open(connection: Connection, newSession = false, requestedSessionId?: string) {
      if (
        connection.repairIssue ||
        useConnectionStore().findConnectionById(connection.id)?.connection.repairIssue
      )
        return false;
      if (!newSession && connection.id) {
        const current = resolveTarget({ kind: 'ssh', connection });
        if (!current) return false;
        const matches = this.sshSessions.filter(session => matchesSshTarget(session, current));
        const reusable = matches.find(session => session.status === 'connected') ?? matches[0];
        if (reusable) {
          this.activate(reusable.id);
          return true;
        }
      }
      return this.openTab({ kind: 'ssh', connection: { ...connection } }, requestedSessionId);
    },
    openLocal(shell: LocalShell) {
      if (touchTerminal) return false;
      return this.openTab({ kind: 'local', shell: { ...shell } });
    },
    openTab(target: SshTarget | LocalTarget, id = ulid()) {
      return Boolean(this.openTabWithMeta(target, id));
    },
    openTabWithMeta(target: WorkspaceTarget, id = ulid(), foreground = true): string | null {
      if (target.kind === 'ssh') {
        const current = resolveTarget(target);
        if (!current) return null;
        target = current;
      }
      const terminalCount = this.terminalSessions.length;
      if (
        (target.kind === 'ssh' || target.kind === 'local') &&
        terminalCount >= MAX_TERMINAL_SESSIONS
      ) {
        return null;
      }
      if (this.sessions.length >= MAX_WORKSPACE_SESSIONS) return null;
      const initialStatus: SessionStatus =
        target.kind === 'rdp' || target.kind === 'vnc'
          ? target.autoConnect
            ? 'connecting'
            : 'disconnected'
          : 'connecting';
      this.sessions.push({ ...target, id, tabId: id, status: initialStatus } as WorkspaceSession);
      this.tabs.push({ id, tree: id, focusedId: id, broadcast: false });
      if (foreground || !this.activeId) this.activate(id);
      return id;
    },
    split(direction: SplitDirection) {
      const session = this.activeSession;
      if (!session || !isTerminalSession(session)) return;
      const target: SshTarget | LocalTarget =
        session.kind === 'ssh'
          ? {
              kind: 'ssh',
              connection: { ...session.connection },
              hostId: session.hostId,
              hostName: session.hostName,
              environment: session.environment,
              connectionLabel: session.connectionLabel,
              effectiveEndpoint: session.effectiveEndpoint,
              routeSummary: session.routeSummary,
            }
          : { kind: 'local', shell: session.shell };
      this.splitWithTarget(session.id, direction, target);
    },
    splitWithTarget(
      anchorPaneId: string,
      direction: SplitDirection,
      target: WorkspaceTarget,
      id = ulid(),
      foreground = true,
    ): string | null {
      if (target.kind === 'ssh') {
        const current = resolveTarget(target);
        if (!current) return null;
        target = current;
      }
      const anchor = this.sessions.find(s => s.id === anchorPaneId);
      const tab = this.tabs.find(t => t.id === anchor?.tabId);
      if (!anchor || !tab) return null;
      if (
        (target.kind === 'ssh' || target.kind === 'local') &&
        this.terminalSessions.length >= MAX_TERMINAL_SESSIONS
      ) {
        return null;
      }
      if (this.sessions.length >= MAX_WORKSPACE_SESSIONS) return null;
      const tree = replacePane(tab.tree, anchor.id, {
        direction,
        ratio: 0.5,
        first: anchor.id,
        second: id,
      });
      if (!tree) return null;
      tab.tree = tree;
      tab.maximizedId = undefined;
      tab.broadcast = false;
      const initialStatus: SessionStatus =
        target.kind === 'rdp' || target.kind === 'vnc'
          ? target.autoConnect
            ? 'connecting'
            : 'disconnected'
          : 'connecting';
      this.sessions.push({
        ...target,
        id,
        tabId: tab.id,
        status: initialStatus,
      } as WorkspaceSession);
      if (foreground) this.activate(id);
      return id;
    },
    resizeSplit(tabId: string, path: readonly SplitPathStep[], ratio: number) {
      const tab = this.tabs.find(t => t.id === tabId);
      if (!tab) return;
      tab.tree = updateRatioAtPath(tab.tree, path, ratio);
    },
    swapPanes(tabId: string, paneIdA: string, paneIdB: string) {
      if (paneIdA === paneIdB) return;
      const tab = this.tabs.find(t => t.id === tabId);
      if (
        !tab ||
        ![paneIdA, paneIdB].every(id => this.sessions.some(s => s.id === id && s.tabId === tabId))
      )
        return;
      tab.tree = swapInTree(tab.tree, paneIdA, paneIdB);
    },
    movePaneToTab(paneId: string, targetTabId: string, direction: SplitDirection = 'side') {
      const session = this.sessions.find(s => s.id === paneId);
      const sourceTab = this.tabs.find(t => t.id === session?.tabId);
      const targetTab = this.tabs.find(t => t.id === targetTabId);
      if (!session || !sourceTab || !targetTab || sourceTab.id === targetTab.id) return false;

      // Insert into target tab beside its focused pane without unmounting the session!
      const nextTargetTree = replacePane(targetTab.tree, targetTab.focusedId, {
        direction,
        ratio: 0.5,
        first: targetTab.focusedId,
        second: paneId,
      });
      if (!nextTargetTree) return false;

      const nextSourceTree = replacePane(sourceTab.tree, paneId);
      if (!nextSourceTree) {
        const idx = this.tabs.findIndex(t => t.id === sourceTab.id);
        if (idx >= 0) this.tabs.splice(idx, 1);
      } else {
        sourceTab.tree = nextSourceTree;
        sourceTab.broadcast = false;
        if (typeof nextSourceTree === 'string' || sourceTab.maximizedId === paneId)
          sourceTab.maximizedId = undefined;
        if (sourceTab.focusedId === paneId) {
          sourceTab.focusedId = terminalPanes(nextSourceTree)[0].id;
        }
      }

      session.tabId = targetTab.id;
      targetTab.tree = nextTargetTree;
      targetTab.broadcast = false;
      targetTab.maximizedId = undefined;
      this.activate(paneId);
      return true;
    },
    detachPaneToTab(paneId: string) {
      const session = this.sessions.find(s => s.id === paneId);
      const sourceTab = this.tabs.find(t => t.id === session?.tabId);
      if (!session || !sourceTab || typeof sourceTab.tree === 'string') return false;
      const nextSourceTree = replacePane(sourceTab.tree, paneId);
      if (!nextSourceTree) return false;
      sourceTab.tree = nextSourceTree;
      sourceTab.broadcast = false;
      if (typeof nextSourceTree === 'string' || sourceTab.maximizedId === paneId)
        sourceTab.maximizedId = undefined;
      if (sourceTab.focusedId === paneId) {
        sourceTab.focusedId = terminalPanes(nextSourceTree)[0].id;
      }
      const newTabId = ulid();
      session.tabId = newTabId;
      this.tabs.push({ id: newTabId, tree: paneId, focusedId: paneId, broadcast: false });
      this.activate(paneId);
      return true;
    },
    toggleMaximizePane(tabId: string, paneId: string) {
      const tab = this.tabs.find(t => t.id === tabId);
      if (
        !tab ||
        typeof tab.tree === 'string' ||
        !this.sessions.some(s => s.id === paneId && s.tabId === tabId)
      )
        return;
      tab.broadcast = false;
      tab.maximizedId = tab.maximizedId === paneId ? undefined : paneId;
      tab.focusedId = paneId;
      this.activeId = paneId;
    },
    closeTab(id: string) {
      const index = this.tabs.findIndex(tab => tab.id === id);
      if (index < 0) return;
      const wasActive = this.activeTab?.id === id;
      this.tabs.splice(index, 1);
      this.sessions = this.sessions.filter(session => session.tabId !== id);
      if (wasActive)
        this.activeId = this.tabs[Math.min(index, this.tabs.length - 1)]?.focusedId ?? '';
    },
    close(id: string) {
      const session = this.sessions.find(entry => entry.id === id);
      const tab = this.tabs.find(entry => entry.id === session?.tabId);
      if (!tab) return;
      const tree = replacePane(tab.tree, id);
      if (!tree) {
        this.closeTab(tab.id);
        return;
      }
      tab.tree = tree;
      tab.broadcast = false;
      if (typeof tree === 'string' || tab.maximizedId === id) tab.maximizedId = undefined;
      this.sessions = this.sessions.filter(entry => entry.id !== id);
      if (tab.focusedId === id) tab.focusedId = terminalPanes(tree)[0].id;
      if (this.activeId === id) this.activate(tab.focusedId);
    },
    reconnect(id: string, connection?: Connection, mode: 'manual' | 'retry' | 'plain' = 'manual') {
      const index = this.sessions.findIndex(session => session.id === id);
      const session = this.sessions[index];
      if (!session || !isTerminalSession(session)) return;
      const tab = this.tabs.find(entry => entry.id === session.tabId);
      if (!tab) return;
      const replacement = ulid();
      const tree = replacePane(tab.tree, id, replacement);
      if (!tree) return;
      let target: SshTarget | LocalTarget;
      if (session.kind === 'ssh') {
        const current = resolveTarget({
          kind: 'ssh',
          connection: connection ?? session.connection,
        });
        if (!current) return;
        const unchanged = matchesSshTarget(session, current);
        if (!unchanged && mode === 'retry') return;
        // A replacement only inherits dependencies owned by this exact login.
        for (const child of this.sessions) {
          if (child.kind !== 'files' && !isDesktopSession(child)) continue;
          if (child.parentSshSessionId !== id) continue;
          if (child.kind === 'files') {
            child.attached ??= child.status === 'connected';
            if (!unchanged) {
              child.status = 'disconnected';
              child.error = undefined;
              continue;
            }
            child.status = 'connecting';
            child.error = undefined;
          } else {
            if (!unchanged) continue;
            child.autoConnect = false;
          }
          child.parentSshSessionId = replacement;
        }
        const next = current.connection;
        target = {
          ...current,
          hostId: next.hostId,
          hostName: next.hostName ?? next.name,
          environment: next.environment ?? null,
          connectionLabel: next.label,
          effectiveEndpoint:
            current.effectiveEndpoint ??
            (next.username ? next.username + '@' : '') + formatEndpoint(next.host, next.port),
          routeSummary: current.routeSummary ?? (unchanged ? session.routeSummary : undefined),
          tmux: unchanged && mode !== 'plain' ? session.tmux : undefined,
          retried: mode === 'retry',
          lastVerifiedCwd: unchanged ? session.lastVerifiedCwd : undefined,
        };
      } else {
        target = { kind: 'local', shell: session.shell };
      }
      this.sessions[index] = { ...target, id: replacement, tabId: tab.id, status: 'connecting' };
      tab.tree = tree;
      tab.broadcast = false;
      if (tab.maximizedId === id) tab.maximizedId = replacement;
      if (tab.focusedId === id) tab.focusedId = replacement;
      if (this.activeId === id) this.activate(replacement);
    },
    toggleBroadcast() {
      const tab = this.activeTab;
      if (!tab || typeof tab.tree === 'string') return;
      // Broadcast is strictly limited to tabs with 2+ eligible terminal panes (never desktops/files).
      if (this.eligibleBroadcastPanes(tab.id).length < 2) {
        tab.broadcast = false;
        return;
      }
      tab.broadcast = !tab.broadcast;
    },
    refreshMultiplexer(id: string, found: Multiplexer[]) {
      const session = this.sessions.find(s => s.id === id);
      if (session?.kind !== 'ssh' || !session.tmux) return;
      const current = session.tmux;
      const match = found.find(
        item =>
          item.server === current.server &&
          item.id === current.id &&
          item.created === current.created,
      );
      if (match) session.tmux = match;
    },
    setDesktopLogin(id: string, username: string, keychainId: string | null) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session)) return;
      // A retry may use a different account. Keep only identity metadata in the live tab.
      session.profile.username = username;
      session.profile.keychainId = keychainId;
      session.account = username;
      if (!session.quickConnect) {
        const address = formatEndpoint(session.profile.host, session.profile.port);
        session.effectiveEndpoint = username ? username + '@' + address : address;
      }
    },
    setDesktopViewOnly(id: string, viewOnly: boolean) {
      const session = this.sessions.find(entry => entry.id === id);
      if (isDesktopSession(session)) session.viewOnly = viewOnly;
    },
    setDesktopWindowMode(id: string, mode: DesktopWindowMode, detachedWindowLabel?: string | null) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session)) return;
      session.windowMode = mode;
      session.detachedWindowLabel = detachedWindowLabel ?? null;
    },
    addDesktopDisplayWindow(id: string, displayId: number, windowLabel: string) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session)) return;
      if (!session.displayWindows.some(item => item.displayId === displayId)) {
        session.displayWindows.push({ displayId, windowLabel });
      }
    },
    removeDesktopDisplayWindow(id: string, windowLabel: string) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session)) return;
      session.displayWindows = session.displayWindows.filter(
        item => item.windowLabel !== windowLabel,
      );
      if (session.detachedWindowLabel === windowLabel) {
        session.detachedWindowLabel = null;
        session.windowMode = 'embedded';
      }
    },
    setDesktopTunnel(id: string, parentId?: string) {
      const session = this.sessions.find(s => s.id === id);
      if (!isDesktopSession(session) || !session.quickConnect) return;
      const parent = this.sshSessions.find(s => s.id === parentId);
      session.parentSshSessionId = parentId;
      session.routeSummary = parent ? 'SSH · ' + parent.connection.name : 'Direct';
    },
    setQuickDesktopTitle(id: string, name: string, address: string) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session) || !session.quickConnect) return;
      session.hostName = name;
      session.effectiveEndpoint = address;
    },
    setQuickDesktopProtocol(id: string, protocol: DesktopSession['kind']) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!isDesktopSession(session) || !session.quickConnect) return;
      session.kind = protocol;
    },
    setDesktopDiagnostics(id: string, diagnostics: DesktopDiagnostics | undefined) {
      const session = this.sessions.find(entry => entry.id === id);
      if (isDesktopSession(session)) session.diagnostics = diagnostics;
    },
    updateShellHint(
      id: string,
      hint: { host?: string; user?: string; cwd?: string; uncertain?: boolean },
    ) {
      const session = this.sessions.find(entry => entry.id === id);
      if (session?.kind !== 'ssh') return;
      session.shellUncertain = hint.uncertain;
      if (hint.host !== undefined) session.shellHintHost = hint.host;
      if (hint.user !== undefined) session.shellHintUser = hint.user;
      if (hint.cwd !== undefined) session.lastVerifiedCwd = hint.cwd;
    },
    update(
      id: string,
      status: SessionStatus,
      details?: { username?: string; error?: string; termination?: DesktopTerminationInfo },
    ) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!session) return;
      if (
        touchTerminal &&
        status === 'connected' &&
        session.status !== status &&
        session.kind === 'ssh' &&
        session.connection.id
      ) {
        useHostLibrary().connected(session.connection.id);
      }
      session.status = status;
      if (details?.username) {
        session.username = details.username;
        if (session.kind === 'ssh') {
          session.effectiveEndpoint =
            details.username +
            '@' +
            formatEndpoint(session.connection.host, session.connection.port);
        }
      }
      session.error = details?.error;
      if (isDesktopSession(session) && status === 'connected') {
        session.termination = undefined;
        session.restoreKind = 'fresh';
        session.displayWindows = [];
      } else if (details?.termination !== undefined) session.termination = details.termination;
      if (status === 'disconnected' || status === 'error') {
        const tab = this.tabs.find(entry => entry.id === session.tabId);
        if (tab) tab.broadcast = false;
      }
    },
  },
});
