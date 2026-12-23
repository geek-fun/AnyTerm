import { touchTerminal } from '@/composables/usePlatform';
import { useHostLibrary } from './hostLibrary';
import { defineStore } from 'pinia';
import { ulid } from 'ulidx';
import type { Connection } from './connectionStore';
import type { LocalShell } from '@/common/localShells';

export const MAX_TERMINAL_SESSIONS = 10;

type SessionStatus = 'connecting' | 'connected' | 'disconnected' | 'error';
export type SplitDirection = 'side' | 'below';

type PaneTree = string | { direction: SplitDirection; first: PaneTree; second: PaneTree };

type TerminalTab = {
  id: string;
  tree: PaneTree;
  focusedId: string;
  broadcast: boolean;
};

type PaneBounds = { left: number; top: number; width: number; height: number };

const replacePane = (tree: PaneTree, id: string, replacement?: PaneTree): PaneTree | undefined => {
  if (typeof tree === 'string') return tree === id ? replacement : tree;
  const first = replacePane(tree.first, id, replacement);
  const second = replacePane(tree.second, id, replacement);
  return first && second ? { ...tree, first, second } : (first ?? second);
};

export const terminalPanes = (
  tree: PaneTree,
  bounds: PaneBounds = { left: 0, top: 0, width: 100, height: 100 },
): { id: string; bounds: PaneBounds }[] => {
  if (typeof tree === 'string') return [{ id: tree, bounds }];
  const side = tree.direction === 'side';
  const width = side ? bounds.width / 2 : bounds.width;
  const height = side ? bounds.height : bounds.height / 2;
  return [
    ...terminalPanes(tree.first, { ...bounds, width, height }),
    ...terminalPanes(tree.second, {
      left: bounds.left + (side ? width : 0),
      top: bounds.top + (side ? 0 : height),
      width,
      height,
    }),
  ];
};

export const sessionStatusTone = (status?: SessionStatus) => {
  if (status === 'connected') return 'success';
  if (status === 'error') return 'error';
  return undefined;
};

export type Multiplexer = {
  id: number;
  server: number;
  created: number;
  name: string;
  attached: number;
};
type SshTarget = { kind: 'ssh'; connection: Connection; tmux?: Multiplexer; retried?: boolean };
const layoutKey = 'anyterm.terminalLayout.v1';
type Layout = {
  tabs: Pick<TerminalTab, 'tree' | 'focusedId'>[];
  panes: {
    id: string;
    host?: string;
    shell?: string;
    tmux?: Pick<Multiplexer, 'id' | 'server' | 'created'>;
  }[];
  activeId: string;
};

const readLayout = (): Layout | undefined => {
  try {
    const parsed = JSON.parse(localStorage.getItem(layoutKey) ?? 'null');
    if (
      Array.isArray(parsed?.tabs) &&
      parsed.tabs.length <= MAX_TERMINAL_SESSIONS &&
      Array.isArray(parsed.panes) &&
      parsed.panes.length <= MAX_TERMINAL_SESSIONS &&
      parsed.panes.length > 0
    )
      return parsed;
  } catch {
    /* An invalid snapshot must never block startup. */
  }
};
type LocalTarget = { kind: 'local'; shell: LocalShell };

type SessionInfo = {
  id: string;
  tabId: string;
  status: SessionStatus;
  username?: string;
  error?: string;
  routeSkipped?: boolean;
};

export type SshSession = SessionInfo & SshTarget;
export type TerminalSession = SshSession | (SessionInfo & LocalTarget);

export const useSessionStore = defineStore('terminalSessions', {
  state: () => ({
    sessions: [] as TerminalSession[],
    tabs: [] as TerminalTab[],
    activeId: '',
    activeWorkspaceId: '',
    previousLayout: readLayout(),
  }),
  getters: {
    sshSessions: state => state.sessions.filter(session => session.kind === 'ssh'),
    activeSession: state => state.sessions.find(session => session.id === state.activeId),
    activeTab(): TerminalTab | undefined {
      return this.tabs.find(tab => tab.id === this.activeSession?.tabId);
    },
  },
  actions: {
    saveLayout(remember: boolean) {
      if (!remember) {
        this.discardLayout();
        return;
      }
      if (!this.sessions.length && this.previousLayout) return;
      const layout: Layout = {
        tabs: this.tabs.map(({ tree, focusedId }) => ({ tree, focusedId })),
        panes: this.sessions.map(s =>
          s.kind === 'local'
            ? { id: s.id, shell: s.shell.id }
            : {
                id: s.id,
                host: s.connection.id,
                tmux: s.tmux
                  ? { id: s.tmux.id, server: s.tmux.server, created: s.tmux.created }
                  : undefined,
              },
        ),
        activeId: this.activeId,
      };
      try {
        if (layout.panes.length) localStorage.setItem(layoutKey, JSON.stringify(layout));
        else localStorage.removeItem(layoutKey);
        this.previousLayout = undefined;
      } catch {
        /* Storage can be disabled by the webview. */
      }
    },
    discardLayout() {
      this.previousLayout = undefined;
      try {
        localStorage.removeItem(layoutKey);
      } catch {
        /* Storage can be disabled by the webview. */
      }
    },
    restoreLayout(hosts: Connection[], shells: readonly LocalShell[]) {
      const snapshot = this.previousLayout;
      if (!snapshot || this.sessions.length) return 0;
      const ids = new Map<string, string>();
      let remaining = MAX_TERMINAL_SESSIONS * 2;
      for (const tab of snapshot.tabs) {
        const tabId = ulid();
        const restore = (node: PaneTree): PaneTree | undefined => {
          if (--remaining < 0 || !node) return;
          if (typeof node === 'string') {
            if (ids.has(node)) return;
            const pane = snapshot.panes.find(p => p?.id === node);
            if (!pane) return;
            const id = ulid();
            const info = { id, tabId, status: 'connecting' as const };
            const shell = !touchTerminal && shells.find(s => s.id === pane.shell);
            const connection = hosts.find(c => c.id && c.id === pane.host);
            if (shell) this.sessions.push({ ...info, kind: 'local', shell: { ...shell } });
            else if (connection) {
              const tmux = pane.tmux;
              if (
                tmux &&
                ![tmux.id, tmux.server, tmux.created].every(n => Number.isSafeInteger(n) && n >= 0)
              )
                return;
              this.sessions.push({
                ...info,
                kind: 'ssh',
                connection: { ...connection },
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
            } else return;
            ids.set(node, id);
            return id;
          }
          if (node.direction !== 'side' && node.direction !== 'below') return;
          const first = restore(node.first);
          const second = restore(node.second);
          return first && second ? { direction: node.direction, first, second } : (first ?? second);
        };
        const tree = restore(tab?.tree);
        if (!tree) continue;
        const panes = terminalPanes(tree);
        const focusedId = panes.find(p => p.id === ids.get(tab.focusedId))?.id ?? panes[0].id;
        this.tabs.push({ id: tabId, tree, focusedId, broadcast: false });
      }
      const skipped = snapshot.panes.length - ids.size;
      this.activeId = ids.get(snapshot.activeId) ?? this.tabs[0]?.focusedId ?? '';
      this.discardLayout();
      return skipped;
    },
    activate(id: string) {
      const session = this.sessions.find(entry => entry.id === id);
      const tab = this.tabs.find(entry => entry.id === session?.tabId);
      if (!tab) return;
      tab.focusedId = id;
      this.activeWorkspaceId = '';
      this.activeId = id;
    },
    open(connection: Connection, newSession = false, requestedSessionId?: string) {
      if (!newSession) {
        const matches = this.sshSessions.filter(session => session.connection.id === connection.id);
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
      if (this.sessions.length >= MAX_TERMINAL_SESSIONS) return false;
      this.sessions.push({ ...target, id, tabId: id, status: 'connecting' });
      this.tabs.push({ id, tree: id, focusedId: id, broadcast: false });
      this.activeWorkspaceId = '';
      this.activeId = id;
      return true;
    },
    split(direction: SplitDirection) {
      const session = this.activeSession;
      const tab = this.activeTab;
      if (!session || !tab || this.sessions.length >= MAX_TERMINAL_SESSIONS) return;
      const id = ulid();
      const tree = replacePane(tab.tree, session.id, { direction, first: session.id, second: id });
      if (!tree) return;
      tab.tree = tree;
      tab.broadcast = false;
      const target: SshTarget | LocalTarget =
        session.kind === 'ssh'
          ? { kind: 'ssh', connection: { ...session.connection } }
          : { kind: 'local', shell: session.shell };
      this.sessions.push({ ...target, id, tabId: tab.id, status: 'connecting' });
      this.activate(id);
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
      this.sessions = this.sessions.filter(entry => entry.id !== id);
      if (tab.focusedId === id) tab.focusedId = terminalPanes(tree)[0].id;
      if (this.activeId === id) this.activate(tab.focusedId);
    },
    reconnect(id: string, connection?: Connection, mode: 'manual' | 'retry' | 'plain' = 'manual') {
      const index = this.sessions.findIndex(session => session.id === id);
      const session = this.sessions[index];
      if (!session) return;
      const tab = this.tabs.find(entry => entry.id === session.tabId);
      if (!tab) return;
      const replacement = ulid();
      const tree = replacePane(tab.tree, id, replacement);
      if (!tree) return;
      const target: SshTarget | LocalTarget =
        session.kind === 'ssh'
          ? {
              kind: 'ssh',
              connection: { ...(connection ?? session.connection) },
              tmux: mode === 'plain' ? undefined : session.tmux,
              retried: mode === 'retry',
            }
          : { kind: 'local', shell: session.shell };
      this.sessions[index] = { ...target, id: replacement, tabId: tab.id, status: 'connecting' };
      tab.tree = tree;
      tab.broadcast = false;
      if (tab.focusedId === id) tab.focusedId = replacement;
      if (this.activeId === id) this.activate(replacement);
    },
    toggleBroadcast() {
      const tab = this.activeTab;
      if (!tab || typeof tab.tree === 'string') return;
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
    setRouteSkipped(id: string, skipped: boolean) {
      const session = this.sessions.find(entry => entry.id === id);
      if (session) session.routeSkipped = skipped;
    },
    update(id: string, status: SessionStatus, details?: { username?: string; error?: string }) {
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
      if (details?.username) session.username = details.username;
      session.error = details?.error;
      if (status === 'disconnected' || status === 'error') {
        const tab = this.tabs.find(entry => entry.id === session.tabId);
        if (tab) tab.broadcast = false;
      }
    },
  },
});
