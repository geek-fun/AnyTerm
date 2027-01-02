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
import { launchSavedConnection, type LaunchResult } from '@/common/sessionLauncher';
import {
  formatEndpoint,
  buildTargetSummary,
  savedSshTarget,
  matchesSshTarget,
  type HostRecord,
  type ConnectionRecord,
} from '@/common/hosts';
import { blank as blankDesktopProfile } from '@/views/ssh/components/desktop/profiles';
import {
  MAX_WORKSPACE_SESSIONS,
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
  const { tabs, sessions, activeId } = storeToRefs(sessionStore);
  const byId = computed(() => new Map(sessions.value.map(session => [session.id, session])));
  const route = useRoute();
  const router = useRouter();
  const { t, te } = useLang();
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

  const tabDetails = computed(() =>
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

  const tabViews = computed(() => {
    const counts = new Map<string, number>();
    for (const tab of tabDetails.value) {
      const label = tab.ariaLabel ?? tab.name;
      counts.set(label, (counts.get(label) ?? 0) + 1);
    }
    return tabDetails.value.map((tab, index) => {
      const number = counts.get(tab.ariaLabel ?? tab.name) === 1 ? '' : '#' + (index + 1);
      const suffix = number ? ' ' + number : '';
      return {
        ...tab,
        number,
        ariaLabel: tab.ariaLabel ? tab.ariaLabel + suffix : undefined,
        closeLabel: tab.closeLabel + suffix,
      };
    });
  });

  const allSavedEntries = computed(() =>
    hostStore.hostRecords.flatMap(host =>
      host.connections.map(conn => {
        const summary = buildTargetSummary(host, conn, hostStore.hostRecords, secretStore.secrets);
        const suffix = conn.label.trim() || summary.account;
        return {
          host,
          conn,
          title: suffix ? `${host.name} · ${suffix}` : host.name,
        };
      }),
    ),
  );
  const tunnelPrompt = shallowRef<
    (Extract<LaunchResult, { kind: 'ssh_tunnel_required' }> & { sshLabel: string }) | null
  >(null);
  const editConnection = (host: HostRecord, conn: ConnectionRecord) =>
    router.push({ name: 'Home', query: { editHost: host.id, conn: conn.id } });
  const editTunnel = () => {
    const req = tunnelPrompt.value;
    tunnelPrompt.value = null;
    if (req) void editConnection(req.host, req.connection);
  };
  const openSavedConnection = (host: HostRecord, conn: ConnectionRecord, newSession = false) => {
    const allHosts = hostStore.hostRecords;
    const secrets = secretStore.secrets;
    const result = launchSavedConnection(host, conn, { newSession, allHosts, secrets });
    if (result.kind === 'repair_required') void editConnection(host, conn);
    else if (result.kind === 'limit_reached') toast.error(t('sessions.limit'));
    else if (result.kind === 'ssh_tunnel_required') {
      const { sshHost, sshConnection } = result;
      const sshLabel =
        sshHost && sshConnection
          ? [
              sshHost.name,
              buildTargetSummary(sshHost, sshConnection, allHosts, secrets).effectiveEndpoint,
            ].join(' · ')
          : t('home.needsRepair');
      tunnelPrompt.value = { ...result, sshLabel };
    } else void showWorkspace();
  };
  const connectRequiredSshTunnel = async () => {
    const req = tunnelPrompt.value;
    if (!req?.sshHost || !req.sshConnection) return;
    tunnelPrompt.value = null;
    const via = savedSshTarget(
      req.sshHost,
      req.sshConnection,
      hostStore.hostRecords,
      secretStore.secrets,
    );
    const active = sessionStore.sshSessions.find(
      s => matchesSshTarget(s, via) && (s.status === 'connected' || s.status === 'connecting'),
    );
    if (sessionStore.sessions.length + (active ? 1 : 2) > MAX_WORKSPACE_SESSIONS) {
      toast.error(t('sessions.limit'));
      return;
    }
    const sshLaunch = active
      ? { kind: 'focused' as const, sessionId: active.id }
      : launchSavedConnection(req.sshHost, req.sshConnection, {
          allHosts: hostStore.hostRecords,
          secrets: secretStore.secrets,
          newSession: true,
        });
    if (sshLaunch.kind === 'repair_required')
      return toast.error(t('home.repairHelp', { issue: sshLaunch.issue }));
    if (sshLaunch.kind !== 'opened' && sshLaunch.kind !== 'focused')
      return toast.error(t('sessions.limit'));
    const desktop = launchSavedConnection(req.host, req.connection, {
      allHosts: hostStore.hostRecords,
      secrets: secretStore.secrets,
      sshSessionId: sshLaunch.sessionId,
      splitFrom: { paneId: sshLaunch.sessionId, direction: 'side' },
      allowPendingTunnel: true,
    });
    if (desktop.kind === 'limit_reached') toast.error(t('sessions.limit'));
    else if (desktop.kind === 'ssh_tunnel_required') toast.error(t('desktop.errors.VNC_SSH'));
    await showWorkspace();
  };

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
  type CloseRequest = {
    kind: 'pane' | 'tab';
    id: string;
    tabId: string;
    paneIds: string[];
    origin: string;
    focusedId: string;
  };
  type DisconnectConfirmState = CloseRequest & {
    targetLabel: string;
    desktops: number;
    forwards: number;
    files: number;
    mcpShared: boolean;
  };
  const disconnectConfirm = ref<DisconnectConfirmState | null>(null);
  const closing = reactive(new Set<string>());

  const closeTargets = (kind: CloseRequest['kind'], id: string) =>
    sessions.value.filter(s => (kind === 'tab' ? s.tabId : s.id) === id);

  // Tab IDs outlive the original pane. Never apply a delayed decision to a
  // replacement, a moved pane or a split that wasn't part of the request.
  const stillCurrent = (req: CloseRequest) => {
    const targets = closeTargets(req.kind, req.id);
    return (
      targets.length === req.paneIds.length &&
      targets.every(s => s.tabId === req.tabId && req.paneIds.includes(s.id))
    );
  };

  const inspectSshDependents = async (ssh: WorkspaceSession[]) => {
    const native = await Promise.all(
      ssh.map(s =>
        isTauri()
          ? invoke<{
              tunneledDesktops: string[];
              runningForwards: number;
              sharedMcp: boolean;
            }>('ssh_session_dependents', { sessionId: s.id })
          : undefined,
      ),
    );
    let desktops = 0;
    let forwards = 0;
    let files = 0;
    let mcpShared = false;
    for (const [index, s] of ssh.entries()) {
      const deps = native[index];
      files += sessionStore.filesSessions.filter(f => f.parentSshSessionId === s.id).length;
      const visibleDesktops = sessionStore.desktopSessions.filter(
        d =>
          d.parentSshSessionId === s.id && (d.status === 'connected' || d.status === 'connecting'),
      ).length;
      desktops += Math.max(visibleDesktops, deps?.tunneledDesktops.length ?? 0);
      forwards += deps?.runningForwards ?? 0;
      if (mcpState.value.shared.includes(s.id) || deps?.sharedMcp) mcpShared = true;
    }
    return { desktops, forwards, files, mcpShared };
  };

  const executeClose = async (req: CloseRequest) => {
    if (!stillCurrent(req)) {
      toast.info(t('sessions.closeChanged'));
      return;
    }
    const files = sessionStore.filesSessions.filter(s => req.paneIds.includes(s.id));
    const restore = req.focusedId === activeId.value && req.origin === route.fullPath;
    if (req.kind === 'tab') sessionStore.closeTab(req.id);
    else sessionStore.close(req.id);
    for (const file of files) {
      void invoke('sftp_detach', { tab: file.id }).catch(error => {
        const message = sftpError(error, key => (te(key) ? t(key) : key));
        toast.error(sessionName(file) + ' · ' + message);
      });
    }
    const nextId = activeId.value;
    await nextTick();
    if (!restore || !nextId || activeId.value !== nextId || req.origin !== route.fullPath) return;
    if (route.name === 'Terminal') {
      focusWorkspace.value?.(nextId);
      return;
    }
    document.getElementById('command-palette-trigger')?.focus();
  };

  const requestClose = async (kind: CloseRequest['kind'], id: string) => {
    const targets = closeTargets(kind, id);
    const tabId = targets[0]?.tabId;
    if (!tabId || closing.has(tabId) || disconnectConfirm.value) return;
    const req = {
      kind,
      id,
      tabId,
      paneIds: targets.map(s => s.id),
      origin: route.fullPath,
      focusedId: activeId.value,
    };
    const ssh = targets.filter(s => s.kind === 'ssh' && s.status === 'connected');
    closing.add(tabId);
    try {
      if (ssh.length) {
        const deps = await inspectSshDependents(ssh).catch(() => null);
        if (!deps) {
          toast.error(t('sessions.closeCheckFailed', { name: ssh.map(sessionName).join(', ') }));
          return;
        }
        if (disconnectConfirm.value || !stillCurrent(req)) {
          toast.info(t('sessions.closeChanged'));
          return;
        }
        if (deps.desktops || deps.forwards || deps.files || deps.mcpShared) {
          disconnectConfirm.value = {
            ...req,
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
      await executeClose(req);
    } finally {
      closing.delete(tabId);
    }
  };

  const confirmDisconnect = async () => {
    const req = disconnectConfirm.value;
    disconnectConfirm.value = null;
    if (req) await executeClose(req);
  };

  return {
    sessionName,
    tabViews,
    desktopAddress,
    allSavedEntries,
    openQuickDesktop,
    openSavedConnection,
    tunnelPrompt,
    connectRequiredSshTunnel,
    editTunnel,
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
