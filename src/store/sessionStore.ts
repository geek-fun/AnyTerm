import { defineStore } from 'pinia';
import { ulid } from 'ulidx';
import type { Connection } from './connectionStore';

export const MAX_TERMINAL_SESSIONS = 10;

type SessionStatus = 'connecting' | 'connected' | 'disconnected' | 'error';

export const sessionStatusTone = (status?: SessionStatus) => {
  if (status === 'connected') return 'success';
  if (status === 'error') return 'error';
  return undefined;
};

export type TerminalSession = {
  id: string;
  connection: Connection;
  status: SessionStatus;
  username?: string;
  error?: string;
  routeSkipped?: boolean;
};

export const useSessionStore = defineStore('terminalSessions', {
  state: () => ({
    sessions: [] as TerminalSession[],
    activeId: '',
  }),
  getters: {
    activeSession: state => state.sessions.find(session => session.id === state.activeId),
  },
  actions: {
    open(connection: Connection, newSession = false, requestedSessionId?: string) {
      const existing =
        !newSession &&
        this.sessions.find(
          session => session.connection.id === connection.id && session.status === 'connected',
        );
      const reusable =
        existing ||
        (!newSession && this.sessions.find(session => session.connection.id === connection.id));
      if (reusable) {
        this.activeId = reusable.id;
        return true;
      }
      if (this.sessions.length >= MAX_TERMINAL_SESSIONS) return false;
      const session: TerminalSession = {
        id: requestedSessionId ?? ulid(),
        connection: { ...connection },
        status: 'connecting',
      };
      this.sessions.push(session);
      this.activeId = session.id;
      return true;
    },
    close(id: string) {
      const index = this.sessions.findIndex(session => session.id === id);
      if (index < 0) return;
      this.sessions.splice(index, 1);
      if (this.activeId === id) {
        this.activeId = this.sessions[Math.min(index, this.sessions.length - 1)]?.id ?? '';
      }
    },
    reconnect(id: string, connection: Connection) {
      const index = this.sessions.findIndex(session => session.id === id);
      if (index < 0) return;
      const replacement: TerminalSession = {
        id: ulid(),
        connection: { ...connection },
        status: 'connecting',
      };
      this.sessions[index] = replacement;
      if (this.activeId === id) this.activeId = replacement.id;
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
    },
  },
});
