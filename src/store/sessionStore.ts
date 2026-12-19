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

type SshTarget = { kind: 'ssh'; connection: Connection };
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
  }),
  getters: {
    sshSessions: state => state.sessions.filter(session => session.kind === 'ssh'),
    activeSession: state => state.sessions.find(session => session.id === state.activeId),
    activeTab(): TerminalTab | undefined {
      return this.tabs.find(tab => tab.id === this.activeSession?.tabId);
    },
  },
  actions: {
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
    reconnect(id: string, connection?: Connection) {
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
          ? { kind: 'ssh', connection: { ...(connection ?? session.connection) } }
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
    setRouteSkipped(id: string, skipped: boolean) {
      const session = this.sessions.find(entry => entry.id === id);
      if (session) session.routeSkipped = skipped;
    },
    update(id: string, status: SessionStatus, details?: { username?: string; error?: string }) {
      const session = this.sessions.find(entry => entry.id === id);
      if (!session) return;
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
