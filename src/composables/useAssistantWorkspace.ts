import { useMediaQuery, useStorage } from '@vueuse/core';
import { ulid } from 'ulidx';
import type { InjectionKey } from 'vue';
import type { LocationQuery } from 'vue-router';
import { supportsMcp } from './usePlatform';
import { useSessionStore } from '@/store/sessionStore';
import { useMonitoringStore } from '@/store/monitoringStore';
import { openSessionsForConnection } from '@/common/sessionLauncher';
import { useSecretStore } from '@/store/secretStore';
import { useConnectionStore } from '@/store/connectionStore';
import { useVaultStore } from '@/store/vaultStore';
import type { ShellRightPaneConfig } from './useShellRightPane';

export const agentView = (query: LocationQuery) => {
  if (query.request || query.view === 'activity') return 'activity';
  if (query.view === 'audit') return 'audit';
  if (query.view === 'access' && supportsMcp) return 'access';
  return 'chat';
};

const createAssistantWorkspace = () => {
  const route = useRoute();
  const vault = useVaultStore();
  const sessions = useSessionStore();
  const monitoring = useMonitoringStore();
  const hosts = useConnectionStore();
  const secrets = useSecretStore();
  const contextId = computed(() => {
    if (route.name === 'Terminal') {
      const current = sessions.activeSession;
      if (current?.kind === 'files') {
        return sessions.sshSessions.find(
          s => s.id === current.parentSshSessionId && s.connection.id === current.connectionId,
        )?.id;
      }
      // A remote desktop tunnel is transport, not the desktop's command target.
      return sessions.activeTerminalSession?.id;
    }
    if (route.name === 'Monitoring') {
      const watched = hosts.connections.filter(c => c.id && monitoring.watched.includes(c.id));
      const selected = watched.find(c => c.id === monitoring.selectedId) ?? watched[0];
      if (!selected?.id || selected.repairIssue) return;
      const saved = hosts.findConnectionById(selected.id);
      if (!saved || saved.connection.protocol !== 'ssh') return;
      const matches = openSessionsForConnection(saved.host, saved.connection, {
        allHosts: hosts.hostRecords,
        secrets: secrets.secrets,
      }).filter(s => s.status === 'connected');
      if (matches.length === 1) return matches[0].id;
    }
    return undefined;
  });
  const compactDock = useMediaQuery('(max-width: 820px)');
  const workspace = { kind: 'workspace', id: 'chat-' + ulid(), status: 'connected' } as const;
  const targetId = ref(workspace.id);
  const insertHandler = shallowRef<(sessionId: string, command: string) => Promise<void>>();
  const terminalPreference = useStorage('anyterm.terminalDock.open', false);
  const open = ref(false);
  const locked = computed(() => vault.workspaceLocked);
  const fullPage = computed(() => route.name === 'Agents' && agentView(route.query) === 'chat');
  const dockOpen = computed(() => route.name !== 'Agents' && open.value);
  const visible = computed(() => !locked.value && (fullPage.value || dockOpen.value));
  const overlay = computed(() => compactDock.value && dockOpen.value);
  const showAssistant = (id?: string) => {
    targetId.value = id ?? contextId.value ?? workspace.id;
    open.value = true;
    if (route.name === 'Terminal' && sessions.activeTerminalSession)
      terminalPreference.value = true;
  };
  const closeDock = () => {
    open.value = false;
    if (route.name === 'Terminal' && sessions.activeTerminalSession)
      terminalPreference.value = false;
  };
  const toggleDock = () => (dockOpen.value ? closeDock() : showAssistant());

  watch(
    [() => route.name, contextId, () => sessions.activeId],
    ([page, id], [prior]) => {
      if (page === 'Agents') {
        if (prior !== page) open.value = false;
        return;
      }
      if (page === 'Terminal') {
        if (id && (open.value || terminalPreference.value)) showAssistant(id);
        else if (!id) {
          open.value = false;
          targetId.value = workspace.id;
        }
      } else if (prior !== page || page === 'Monitoring') {
        if (compactDock.value && prior !== page) open.value = false;
        if (open.value) targetId.value = id ?? workspace.id;
      }
    },
    { flush: 'post' },
  );
  watch(
    () => sessions.terminalSessions.map(s => s.id),
    (ids, previous) => {
      if (previous.includes(targetId.value) && !ids.includes(targetId.value))
        targetId.value = workspace.id;
    },
  );
  watch(locked, value => {
    if (value) {
      open.value = false;
      targetId.value = workspace.id;
    }
  });

  const DOCK_WIDTH_KEY = 'anyterm.terminalDock.width';
  const DOCK_MIN_WIDTH = 280;
  const DOCK_MAX_WIDTH = 560;
  const DOCK_DEFAULT_WIDTH = 360;

  const readSavedDockWidth = () => {
    try {
      const raw = Number(localStorage.getItem(DOCK_WIDTH_KEY));
      if (Number.isFinite(raw) && raw >= DOCK_MIN_WIDTH && raw <= DOCK_MAX_WIDTH) {
        return Math.round(raw);
      }
    } catch {
      // Ignore storage errors.
    }
    return DOCK_DEFAULT_WIDTH;
  };

  const dockWidth = ref(readSavedDockWidth());
  const resizingDock = ref(false);

  const persistDockState = () => {
    try {
      localStorage.setItem(DOCK_WIDTH_KEY, String(dockWidth.value));
    } catch {
      // Ignore storage quota restrictions.
    }
  };

  const setDockWidth = (next: number) => {
    dockWidth.value = Math.max(DOCK_MIN_WIDTH, Math.min(DOCK_MAX_WIDTH, Math.round(next)));
    persistDockState();
  };

  const resetDockWidth = () => setDockWidth(DOCK_DEFAULT_WIDTH);

  let endDockResize: (() => void) | undefined;
  onScopeDispose(() => endDockResize?.());
  watch([compactDock, dockOpen, () => vault.workspaceLocked, () => route.name], () =>
    endDockResize?.(),
  );
  const startDockResize = (event: PointerEvent) => {
    if (event.button !== 0) return;
    event.preventDefault();
    endDockResize?.();
    const startX = event.clientX;
    const startWidth = dockWidth.value;
    resizingDock.value = true;
    const onMove = (moveEvent: PointerEvent) => {
      setDockWidth(startWidth + (startX - moveEvent.clientX));
    };
    const onUp = () => {
      resizingDock.value = false;
      endDockResize = undefined;
      window.removeEventListener('blur', onUp);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
    endDockResize = onUp;
    window.addEventListener('blur', onUp);
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  const handleDockResizeKeydown = (event: KeyboardEvent) => {
    const step = event.shiftKey ? 40 : 16;
    if (event.key === 'ArrowLeft') {
      event.preventDefault();
      setDockWidth(dockWidth.value + step);
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      setDockWidth(dockWidth.value - step);
    } else if (event.key === 'Home') {
      event.preventDefault();
      setDockWidth(DOCK_MIN_WIDTH);
    } else if (event.key === 'End') {
      event.preventDefault();
      setDockWidth(DOCK_MAX_WIDTH);
    }
  };

  const pane = computed<ShellRightPaneConfig | undefined>(() => {
    if (!dockOpen.value) return;
    return {
      owner: 'assistant',
      open: !compactDock.value,
      widthCss: 'min(' + dockWidth.value + 'px, max(280px, calc(100vw - 620px)))',
      gapPx: 4,
      trackClass: resizingDock.value
        ? 'terminal-dock-columns app-main-track--instant'
        : 'terminal-dock-columns',
    };
  });
  return {
    workspace,
    targetId,
    insertHandler,
    fullPage,
    dockOpen,
    visible,
    locked,
    overlay,
    showAssistant,
    closeDock,
    toggleDock,
    pane,
    compactDock,
    dockWidth,
    resizingDock,
    DOCK_MIN_WIDTH,
    DOCK_MAX_WIDTH,
    startDockResize,
    resetDockWidth,
    handleDockResizeKeydown,
  };
};
const workspaceKey: InjectionKey<ReturnType<typeof createAssistantWorkspace>> =
  Symbol('assistantWorkspace');

export const provideAssistantWorkspace = () => {
  const assistant = createAssistantWorkspace();
  provide(workspaceKey, assistant);
  return assistant;
};
export const useAssistantWorkspace = () => inject(workspaceKey)!;
