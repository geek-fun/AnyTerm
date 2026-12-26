import {
  computed,
  inject,
  nextTick,
  provide,
  reactive,
  ref,
  shallowRef,
  watch,
  type InjectionKey,
} from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { storeToRefs } from 'pinia';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { toast } from 'vue-sonner';
import { useLang } from '@/lang';
import { mcpState } from '@/common/mcp';
import { sftpError } from '@/common/sftp';
import { localShellName } from '@/common/localShells';
import { formatEndpoint, buildTargetSummary } from '@/common/hosts';
import { touchTerminal } from '@/composables/usePlatform';
import { blank as blankDesktopProfile } from '@/views/ssh/components/desktop/profiles';
import {
  useSessionStore,
  useConnectionStore,
  useSecretStore,
  isDesktopSession,
  terminalPanes,
  type WorkspaceSession,
  type DesktopSession,
} from '@/store';

const createWorkspaceTabs = () => {
  const sessionStore = useSessionStore();
  const hostStore = useConnectionStore();
  const secretStore = useSecretStore();
  const { tabs, sessions, activeTab, activeId } = storeToRefs(sessionStore);
  const byId = computed(() => new Map(sessions.value.map(session => [session.id, session])));
  const route = useRoute();
  const router = useRouter();
  const { t, te } = useLang();
  const filesError = ref('');
  const focusWorkspace = shallowRef<(id: string) => void>();

  const showWorkspace = async () => {
    if (!tabs.value.length) return;
    if (route.name !== 'Terminal') await router.push({ name: 'Terminal' });
    await nextTick();
    if (route.name === 'Terminal') focusWorkspace.value?.(activeId.value);
  };
  const selectPane = async (id: string) => {
    if (!byId.value.has(id)) return;
    sessionStore.activate(id);
    await showWorkspace();
  };
  watch(
    () => tabs.value.length,
    async (count, previous) => {
      if (count || !previous) return;
      if (route.name !== 'Home') await router.replace({ name: 'Home' });
      await nextTick();
      if (!tabs.value.length && route.name === 'Home')
        document.getElementById('home-add-item')?.focus();
    },
  );
  const sessionName = (session?: WorkspaceSession) => {
    if (!session) return '';
    if (session.kind === 'local') return localShellName(session.shell, t);
    if (session.kind === 'ssh') {
      const base = session.connection.name;
      return session.tmux ? base + ' · tmux ' + session.tmux.name : base;
    }
    if (session.kind === 'files') return session.hostName;
    return session.hostName || session.effectiveEndpoint || t('desktop.open');
  };

  const desktopAddress = (session: DesktopSession) => {
    if (session.quickConnect) return session.effectiveEndpoint;
    const address = formatEndpoint(session.profile.host, session.profile.port);
    return session.profile.sshHostId ? address + ' · SSH' : address;
  };

  const tabViews = computed(() =>
    tabs.value.map(tab => {
      const paneList = terminalPanes(tab.tree)
        .map(p => byId.value.get(p.id))
        .filter((s): s is WorkspaceSession => Boolean(s));
      const single = paneList.length === 1 ? paneList[0] : undefined;
      if (single?.kind === 'files') {
        const name = single.hostName;
        return {
          id: tab.id,
          focusedId: tab.focusedId,
          name,
          icon: 'files' as const,
          buttonId: `files-tab-${single.id}`,
          ariaLabel: t('files.forHost', { name }),
          closeLabel: t('files.closeTab', { name }),
        };
      }
      if (single && isDesktopSession(single)) {
        const name = single.hostName || t('desktop.open');
        return {
          id: tab.id,
          focusedId: tab.focusedId,
          name,
          icon: single.kind,
          desktop: single,
          address: desktopAddress(single),
          buttonId: `desktop-tab-${single.id}`,
          ariaLabel: t('desktop.forHost', { name }),
          closeLabel: t('desktop.closeTab', { name }),
        };
      }
      const focused = byId.value.get(tab.focusedId) ?? paneList[0];
      const distinctParts = Array.from(
        new Set(
          paneList
            .map(s =>
              s.kind === 'files'
                ? 'Files'
                : isDesktopSession(s)
                  ? s.kind.toUpperCase()
                  : sessionName(s),
            )
            .filter(Boolean),
        ),
      );
      const name =
        distinctParts.length > 1
          ? distinctParts.slice(0, 3).join(' + ')
          : (distinctParts[0] ?? sessionName(focused));
      return {
        id: tab.id,
        focusedId: tab.focusedId,
        name,
        icon: focused.kind,
        buttonId: `session-tab-${tab.id}`,
        ariaLabel: undefined,
        closeLabel: t('sessions.closeTab', { name }),
      };
    }),
  );

  // Saved connections list for New Session (+) menu and Split With menu

  const allSavedEntries = computed(() =>
    hostStore.hostRecords.flatMap(host =>
      host.connections
        .filter(conn => !touchTerminal || conn.protocol === 'ssh')
        .map(conn => {
          const summary = buildTargetSummary(
            host,
            conn,
            hostStore.hostRecords,
            secretStore.secrets,
          );
          const suffix = conn.label.trim() || summary.account;
          return {
            host,
            conn,
            title: suffix ? `${host.name} · ${suffix}` : host.name,
            searchText: [
              host.name,
              host.address,
              host.environment ?? '',
              conn.label,
              conn.protocol,
              summary.account,
              summary.effectiveEndpoint,
              summary.routeSummary,
            ]
              .join(' ')
              .toLowerCase(),
          };
        }),
    ),
  );
  const openQuickDesktop = (splitAnchorId?: string) => {
    const active = sessionStore.activeSession;
    const ssh = route.name === 'Terminal' && active?.kind === 'ssh' ? active : undefined;
    const profile = blankDesktopProfile();
    const target = {
      kind: 'vnc' as const,
      hostName: t('desktop.open'),
      account: '',
      effectiveEndpoint: '',
      routeSummary: ssh?.status === 'connected' ? `SSH · ${ssh.connection.name}` : 'Direct',
      profile,
      parentSshSessionId: ssh?.status === 'connected' ? ssh.id : undefined,
      viewOnly: false,
      windowMode: 'embedded' as const,
      detachedWindowLabel: null,
      displayWindows: [],
      autoConnect: false,
      quickConnect: true,
    };
    const openedId = splitAnchorId
      ? sessionStore.splitWithTarget(splitAnchorId, 'side', target)
      : sessionStore.openTabWithMeta(target);
    if (!openedId) {
      toast.error(t('sessions.limit'));
      return;
    }
    if (!splitAnchorId) void showWorkspace();
    void nextTick(() => {
      const btn = document.getElementById(`desktop-tab-${openedId}`);
      btn?.focus();
    });
  };

  // Dependency-aware close / disconnect for shared SSH transports
  type DisconnectConfirmState = {
    kind: 'pane' | 'tab';
    id: string;
    targetLabel: string;
    desktops: number;
    forwards: number;
    files: number;
    mcpShared: boolean;
  };
  const disconnectConfirm = ref<DisconnectConfirmState | null>(null);

  const inspectSshDependents = async (sshSessionsToClose: WorkspaceSession[]) => {
    let desktops = 0;
    let forwards = 0;
    let files = 0;
    let mcpShared = false;
    const closingIds = new Set(sshSessionsToClose.map(s => s.id));
    for (const s of sshSessionsToClose) {
      if (s.kind !== 'ssh' || s.status !== 'connected') continue;
      files += sessionStore.filesSessions.filter(
        f => f.parentSshSessionId === s.id && !closingIds.has(f.id),
      ).length;
      const visibleDesktops = sessionStore.desktopSessions.filter(
        d => d.parentSshSessionId === s.id && d.status === 'connected' && !closingIds.has(d.id),
      ).length;
      if (mcpState.value.shared.includes(s.id)) mcpShared = true;
      const nativeDeps = isTauri()
        ? await invoke<{
            tunneledDesktops: string[];
            runningForwards: number;
            sharedMcp: boolean;
          }>('ssh_session_dependents', { sessionId: s.id }).catch(() => null)
        : null;
      desktops += Math.max(visibleDesktops, nativeDeps?.tunneledDesktops.length ?? 0);
      forwards += nativeDeps?.runningForwards ?? 0;
      if (nativeDeps?.sharedMcp) mcpShared = true;
    }
    return { desktops, forwards, files, mcpShared };
  };

  const closing = reactive(new Set<string>());
  const executeClose = async (kind: 'tab' | 'pane', id: string, origin = route.fullPath) => {
    const wasActive = (kind === 'tab' ? activeTab.value?.id : activeId.value) === id;
    const files = sessionStore.filesSessions.filter(s => (kind === 'tab' ? s.tabId : s.id) === id);
    if (kind === 'tab') sessionStore.closeTab(id);
    else sessionStore.close(id);
    for (const file of files) {
      void invoke('sftp_detach', { tab: file.id }).catch(error => {
        const message = sftpError(error, key => (te(key) ? t(key) : key));
        if (route.name === 'Terminal' && tabs.value.length) filesError.value = message;
        else toast.error(message);
      });
    }
    await nextTick();
    if (!activeId.value || origin !== route.fullPath) return;
    if (wasActive && route.name === 'Terminal') focusWorkspace.value?.(activeId.value);
    else {
      const view = tabViews.value.find(v => v.id === activeTab.value?.id);
      if (view) {
        const button = document.getElementById(view.buttonId);
        (button?.offsetWidth ? button : document.getElementById('workspace-switcher'))?.focus();
      }
    }
  };

  const requestClose = async (kind: 'tab' | 'pane', id: string) => {
    if (closing.has(id) || disconnectConfirm.value) return;
    const targets = sessions.value.filter(s => (kind === 'tab' ? s.tabId : s.id) === id);
    if (!targets.length) return;
    const origin = route.fullPath;
    closing.add(id);
    try {
      const ssh = targets.filter(s => s.kind === 'ssh' && s.status === 'connected');
      if (ssh.length) {
        const deps = await inspectSshDependents(ssh);
        if (disconnectConfirm.value || !ssh.some(s => byId.value.has(s.id))) return;
        if (deps.desktops || deps.forwards || deps.files || deps.mcpShared) {
          disconnectConfirm.value = {
            kind,
            id,
            targetLabel: ssh
              .map(s =>
                kind === 'pane' && s.kind === 'ssh'
                  ? s.effectiveEndpoint || sessionName(s)
                  : sessionName(s),
              )
              .join(', '),
            ...deps,
          };
          return;
        }
      }
      await executeClose(kind, id, origin);
    } finally {
      closing.delete(id);
    }
  };

  const confirmDisconnect = async () => {
    const req = disconnectConfirm.value;
    disconnectConfirm.value = null;
    if (req) await executeClose(req.kind, req.id);
  };

  return {
    sessionName,
    tabViews,
    desktopAddress,
    allSavedEntries,
    filesError,
    openQuickDesktop,
    focusWorkspace,
    showWorkspace,
    selectPane,
    closing,
    disconnectConfirm,
    confirmDisconnect,
    requestClosePane: (id: string) => requestClose('pane', id),
    requestCloseTab: (id: string) => requestClose('tab', id),
  };
};

const key: InjectionKey<ReturnType<typeof createWorkspaceTabs>> = Symbol('workspaceTabs');
export const provideWorkspaceTabs = () => {
  const workspace = createWorkspaceTabs();
  provide(key, workspace);
  return workspace;
};

export const useWorkspaceTabs = () => {
  const workspace = inject(key);
  if (!workspace) throw new Error('Workspace tabs require the app shell');
  return workspace;
};
