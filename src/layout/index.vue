<template>
  <div
    ref="shellElement"
    :data-page="route.name"
    :data-session="(route.name === 'Terminal' && !!sessions.tabs.length) || undefined"
    :data-touch="touchTerminal || undefined"
    :data-ohos-pc="(isOhos && !touchTerminal) || undefined"
    class="app-shell"
    :class="{ 'app-shell--ready': shellReady }"
    :data-traffic-lights="reserveTrafficLights || undefined"
    :data-sidebar-collapsed="sidebarCollapsed"
    :data-pane-open="rightPane.config.value.open || undefined"
    :style="{
      '--right-pane-gap': rightPane.config.value.open ? `${rightPane.config.value.gapPx}px` : '0px',
      '--right-pane-track': rightPane.config.value.open ? rightPane.config.value.widthCss : '0px',
      '--right-pane-surface-width': rightPane.config.value.open
        ? rightPane.config.value.widthCss
        : lastRightPaneWidthCss,
    }"
  >
    <AppSidebar
      v-model:collapsed="sidebarCollapsed"
      :show-compact-window-controls="compactShell && showWindowControls"
    />
    <div
      ref="mainTrack"
      class="app-main-track"
      :class="[
        rightPane.config.value.trackClass,
        {
          'app-main-track--pane-open': rightPane.config.value.open,
          'app-main-track--pane-rendered': rightPane.rendered.value,
          'app-main-track--instant': suppressPaneTransition,
        },
      ]"
      :data-keychains-collapsed="rightPane.config.value.keychainsCollapsed"
      @transitionend="handleRightPaneTransitionEnd"
    >
      <main class="app-main">
        <AppMainBar
          :workspace-locked="showWorkspaceLock"
          :inert="showWorkspaceLock"
          :page-title="pageTitle"
          :desktop-active="desktopActive"
          :show-window-controls="
            !compactShell && showWindowControls && !rightPane.config.value.open
          "
          @palette="togglePalette"
        >
          <template #leading><WorkspaceBar v-if="!showWorkspaceLock" /></template>
        </AppMainBar>
        <LockedWorkspace v-if="showWorkspaceLock" />
        <div
          v-else-if="vault.status?.locked && !vault.status.needsSetup && !viewingVault"
          class="vault-notice"
        >
          <span role="status">{{ $t('vault.locked') }}</span>
          <Button variant="link" as-child>
            <RouterLink :to="{ name: 'Settings', query: { section: 'vault' } }">
              {{ $t('vault.unlock') }}
            </RouterLink>
          </Button>
        </div>
        <div
          v-show="!showWorkspaceLock"
          ref="viewport"
          class="app-main-body"
          :class="{ 'app-main-body--chat': assistant.fullPage.value }"
          :inert="showWorkspaceLock || assistant.overlay.value"
        >
          <RouterView v-slot="{ Component }">
            <KeepAlive :include="cachedViews">
              <component :is="Component" />
            </KeepAlive>
          </RouterView>
        </div>
        <AssistantWorkspace @connect="openSavedConnection" />
      </main>
      <aside
        v-show="rightPane.rendered.value"
        class="app-right-pane"
        :data-open="rightPane.config.value.open || undefined"
        :aria-hidden="!rightPane.config.value.open"
        :inert="!rightPane.config.value.open"
      >
        <div
          v-show="!assistant.dockOpen.value"
          id="app-right-pane"
          class="app-right-pane-surface"
        />
        <div v-show="assistant.dockOpen.value" id="assistant-pane" class="app-right-pane-surface" />
      </aside>
    </div>
    <LinuxResizeHandles v-if="!sandboxed" />
    <VaultSetup />
    <CommandPalette v-if="!showWorkspaceLock" ref="palette" :actions="actions" />
    <QuickSshDialog
      v-if="!showWorkspaceLock"
      ref="quickSsh"
      @connect="host => openSavedConnection(host, host.connections[0], true)"
    />
    <ShortcutsDialog
      v-if="!showWorkspaceLock"
      v-model:open="shortcutsOpen"
      @restore-focus="restoreShortcutFocus"
      @edit="editShortcuts"
    />
  </div>
</template>

<script setup lang="ts">
import { PLATFORM_ACCOUNT_ENABLED, refreshAccount } from '@/common/account';
import { touchTerminal, sandboxed, supportsLocalShell, isOhos } from '@/composables/usePlatform';
import { useMediaQuery, usePreferredReducedMotion } from '@vueuse/core';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { Button } from '@/components/ui/button';
import { AppMainBar, LinuxResizeHandles } from '@/components/layout';
import type { VaultStatus } from '@/common/vault';
import VaultSetup from '@/views/setting/components/vault-setup.vue';
import { useMonitoringStore } from '@/store/monitoringStore';
import { useVaultStore } from '@/store/vaultStore';
import {
  provideShellRightPane,
  shouldReserveMacTrafficLightInset,
  usePlatform,
  useWindowControls,
} from '@/composables';
import LockedWorkspace from './components/locked-workspace.vue';
import AssistantWorkspace from '@/components/assistant/AssistantWorkspace.vue';
import { provideAssistantWorkspace } from '@/composables/useAssistantWorkspace';
import AppSidebar from './components/the-aside.vue';
import {
  isDesktopSession,
  MAX_WORKSPACE_SESSIONS,
  terminalPanes,
  useAppStore,
  useConnectionStore,
  useSecretStore,
  useSessionStore,
} from '@/store';
import {
  buildTargetSummary,
  type ConnectionRecord,
  type HostRecord,
  type HostSystemUpdate,
} from '@/common/hosts';
import { openSessionsForConnection, launchSavedConnection } from '@/common/sessionLauncher';
import { useJobEvents } from '@/common/terminalJobs';
import { useLang } from '@/lang';
import { toast } from 'vue-sonner';
import WorkspaceBar from '@/components/terminal/workspace-bar.vue';
import { provideWorkspaceTabs } from '@/components/terminal/workspaceTabs';
import QuickSshDialog from '@/components/terminal/quick-ssh-dialog.vue';
import CommandPalette from '@/components/terminal/command-palette.vue';
import ShortcutsDialog from '@/components/terminal/shortcuts-dialog.vue';
import {
  beforeTerminalPaletteOpen,
  terminalPaletteActions,
  type PaletteAction,
} from '@/components/terminal/paletteActions';
import {
  defaultLocalShell,
  localShellName,
  localShells,
  localShellsPending,
  refreshLocalShells,
  type LocalShell,
} from '@/common/localShells';
import {
  ignoreShortcutEvent,
  assignedShortcut,
  defaultTerminalShortcuts,
  isMac as isMacShortcuts,
  readTerminalShortcut,
  sameShortcut,
} from '@/common/terminalShortcuts';

const RIGHT_PANE_CLOSE_FALLBACK_MS = 300;

const app = useAppStore();
const route = useRoute();
const router = useRouter();
const { t } = useLang();
const hostStore = useConnectionStore();
const secretStore = useSecretStore();
const sessions = useSessionStore();
const workspace = provideWorkspaceTabs();
useJobEvents();
watch(
  () => [
    sessions.tabs.map(t => [t.tree, t.focusedId]),
    sessions.sessions.map(s => [
      s.id,
      s.kind,
      isDesktopSession(s) ? s.viewOnly : undefined,
      s.termination?.reason,
      s.kind === 'ssh' ? s.lastVerifiedCwd : undefined,
    ]),
    sessions.activeId,
    app.rememberLayout,
  ],
  () => sessions.saveLayout(app.rememberLayout),
  { deep: true, immediate: true },
);
const compactShell = useMediaQuery('(max-width: 790px)');
const desktopActive = computed(
  () => route.name === 'Terminal' && isDesktopSession(sessions.activeSession),
);
const desktopRail = ref(true);
const sidebarCollapsed = computed({
  get: () => (desktopActive.value && !sandboxed ? desktopRail.value : app.sidebarCollapsed),
  set: (collapsed: boolean) => {
    if (desktopActive.value && !sandboxed) desktopRail.value = collapsed;
    else app.sidebarCollapsed = collapsed;
  },
});
const reducedMotion = usePreferredReducedMotion();
const shellElement = ref<HTMLElement>();
const mobileViewport = window.visualViewport;
if (touchTerminal && mobileViewport) {
  // WKWebView shrinks and may pan the visual viewport when the software keyboard opens.
  const fitViewport = () => {
    if (!shellElement.value || mobileViewport.scale !== 1) return;
    // After dismissing the keyboard during rotation WebKit can still report
    // the portrait visual height in a landscape window.
    const height = Math.min(window.innerHeight, mobileViewport.height);
    const top = Math.max(0, Math.min(mobileViewport.offsetTop, window.innerHeight - height));
    document.documentElement.style.setProperty('--visual-height', height + 'px');
    document.documentElement.style.setProperty('--visual-top', top + 'px');
    shellElement.value.toggleAttribute('data-keyboard-compact', height < 430);
    shellElement.value.toggleAttribute('data-short', height < 245);
    shellElement.value.style.top = top + 'px';
  };
  onMounted(() => {
    fitViewport();
    window.addEventListener('resize', fitViewport);
    mobileViewport.addEventListener('resize', fitViewport);
    mobileViewport.addEventListener('scroll', fitViewport);
  });
  onUnmounted(() => {
    window.removeEventListener('resize', fitViewport);
    mobileViewport.removeEventListener('resize', fitViewport);
    mobileViewport.removeEventListener('scroll', fitViewport);
  });
}

const { isMac, platformReady } = usePlatform();
const { isFullscreen } = useWindowControls();

const reserveTrafficLights = computed(() =>
  shouldReserveMacTrafficLightInset(isMac.value, isFullscreen.value),
);
const showWindowControls = computed(() => !sandboxed && platformReady.value && !isMac.value);
const pageTitle = computed(() =>
  typeof route.meta.titleKey === 'string' ? t(route.meta.titleKey) : 'AnyTerm',
);

const showWindowControlsInPane = computed(
  () => !compactShell.value && showWindowControls.value && rightPane.config.value.open,
);
const assistant = provideAssistantWorkspace();
const rightPane = provideShellRightPane(showWindowControlsInPane, assistant.pane);
const mainTrack = ref<HTMLElement>();
const shellReady = ref(false);
const suppressPaneTransition = ref(false);
const lastRightPaneWidthCss = ref('320px');
let closePaneTimer: ReturnType<typeof setTimeout> | undefined;
let resetTransitionFrame: number | undefined;

const clearClosePaneTimer = () => {
  if (closePaneTimer !== undefined) {
    clearTimeout(closePaneTimer);
    closePaneTimer = undefined;
  }
};

watch(
  () => route.name,
  (next, previous) => {
    if (!previous || next === previous) return;
    suppressPaneTransition.value = true;
    if (resetTransitionFrame !== undefined) cancelAnimationFrame(resetTransitionFrame);
    resetTransitionFrame = requestAnimationFrame(() => {
      resetTransitionFrame = requestAnimationFrame(() => {
        suppressPaneTransition.value = false;
        resetTransitionFrame = undefined;
      });
    });
  },
  { flush: 'sync' },
);

watch(
  () => [rightPane.config.value.open, rightPane.config.value.widthCss] as const,
  ([open, widthCss]) => {
    if (open && widthCss) lastRightPaneWidthCss.value = widthCss;
  },
  { immediate: true, flush: 'sync' },
);

watch(
  () => rightPane.config.value.open,
  open => {
    clearClosePaneTimer();
    if (open) {
      rightPane.rendered.value = true;
      return;
    }
    if (suppressPaneTransition.value || reducedMotion.value === 'reduce') {
      rightPane.rendered.value = false;
      return;
    }
    closePaneTimer = setTimeout(() => {
      closePaneTimer = undefined;
      if (!rightPane.config.value.open) rightPane.rendered.value = false;
    }, RIGHT_PANE_CLOSE_FALLBACK_MS);
  },
  { immediate: true, flush: 'sync' },
);

const handleRightPaneTransitionEnd = (event: TransitionEvent) => {
  if (event.target !== mainTrack.value || event.propertyName !== 'grid-template-columns') return;
  if (!rightPane.config.value.open) {
    clearClosePaneTimer();
    rightPane.rendered.value = false;
  }
};

const palette = useTemplateRef<InstanceType<typeof CommandPalette>>('palette');
const terminalActions = shallowRef<PaletteAction[]>([]);
provide(terminalPaletteActions, terminalActions);
const beforePaletteOpen = shallowRef<() => void>();
provide(beforeTerminalPaletteOpen, beforePaletteOpen);
const togglePalette = () => {
  if (showWorkspaceLock.value || palette.value?.closing) return;
  if (!palette.value?.open) {
    beforePaletteOpen.value?.();
    void refreshLocalShells();
  }
  palette.value?.toggle();
};

const quickSsh = useTemplateRef<InstanceType<typeof QuickSshDialog>>('quickSsh');
const shortcutsOpen = ref(false);
let shortcutsOpener: HTMLElement | null = null;
let editOnClose = false;
const showShortcuts = () => {
  if (showWorkspaceLock.value) return;
  shortcutsOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  shortcutsOpen.value = true;
};
const editShortcuts = () => {
  editOnClose = true;
};
const restoreShortcutFocus = async (event: Event) => {
  event.preventDefault();
  const opener = shortcutsOpener;
  shortcutsOpener = null;
  if (editOnClose) {
    editOnClose = false;
    await router.push({
      name: 'Settings',
      query: { section: 'terminal' },
      hash: '#terminal-shortcuts',
    });
    await nextTick();
    document.getElementById('terminal-shortcuts')?.focus();
  } else opener?.focus();
};

const openHost = (host: (typeof hostStore.connections)[number]) => {
  if (sessions.open(host, true)) void workspace.showWorkspace();
  else toast.error(t('sessions.limit'));
};
const openSavedConnection = (host: HostRecord, conn: ConnectionRecord, newSession = false) => {
  const result = launchSavedConnection(host, conn, {
    newSession,
    allHosts: hostStore.hostRecords,
    secrets: secretStore.secrets,
  });
  if (result.kind === 'opened' || result.kind === 'focused' || result.kind === 'duplicate') {
    void workspace.showWorkspace();
  } else if (result.kind === 'limit_reached') {
    toast.error(t('sessions.limit'));
  } else if (result.kind === 'repair_required') {
    toast.error(t('home.repairHelp', { issue: result.issue }));
  } else if (result.kind === 'ssh_tunnel_required') {
    toast.error(t('desktop.errors.VNC_SSH'));
  }
};
const openLocalShell = (shell: LocalShell) => {
  if (showWorkspaceLock.value) return;
  if (sessions.openLocal(shell)) void workspace.showWorkspace();
  else toast.error(t('sessions.limit'));
};
const hostPalette = computed(() => {
  const aliases = new Map<string, string>();
  const openIds = new Set([
    ...sessions.sshSessions.map(session => session.connection.id),
    ...sessions.desktopSessions.map(session => session.connectionId),
  ]);
  const launchLabel = (isOpen: boolean, name: string) =>
    t(isOpen ? 'terminalExperience.anotherSession' : 'terminalExperience.openHost', {
      name,
    });
  if (hostStore.hostRecords.length) {
    const actions = hostStore.hostRecords.flatMap(host =>
      host.connections.map(conn => {
        const matches = openIds.has(conn.id)
          ? openSessionsForConnection(host, conn, {
              allHosts: hostStore.hostRecords,
              secrets: secretStore.secrets,
            })
          : [];
        const summary = buildTargetSummary(host, conn, hostStore.hostRecords, secretStore.secrets);
        const labelSuffix = conn.label.trim() ? ` · ${conn.label.trim()}` : '';
        const name = `${host.name}${labelSuffix} (${conn.protocol.toUpperCase()})`;
        for (const session of matches) aliases.set(session.id, launchLabel(false, name));
        return {
          id: `host-${conn.id}`,
          label: launchLabel(matches.length > 0, name),
          disabled:
            conn.protocol === 'ssh'
              ? !sessions.canOpenTerminal
              : sessions.sessions.length >= MAX_WORKSPACE_SESSIONS,
          detail: [host.environment, summary.effectiveEndpoint, summary.routeSummary]
            .filter(Boolean)
            .join(' · '),
          run: () => openSavedConnection(host, conn, matches.length > 0),
        };
      }),
    );
    return { actions, aliases };
  }
  const actions = hostStore.connections.map(host => ({
    id: `host-${host.id}`,
    label: launchLabel(openIds.has(host.id ?? ''), host.name),
    disabled: !sessions.canOpenTerminal,
    detail: host.host,
    run: () => openHost(host),
  }));
  for (const session of sessions.sshSessions)
    aliases.set(session.id, launchLabel(false, workspace.sessionName(session)));
  return { actions, aliases };
});
const tabActions = computed<PaletteAction[]>(() =>
  workspace.tabViews.value.flatMap((tab, index) => {
    const source = sessions.tabs[index];
    const panes = terminalPanes(source.tree);
    const protocol =
      tab.icon === 'local'
        ? t('localTerminal.title')
        : tab.icon === 'files'
          ? 'SFTP'
          : tab.icon.toUpperCase();
    const tabNumber = '#' + (index + 1);
    // The focused pane and its tab are the same destination.
    return panes.flatMap<PaletteAction>((pane, i) => {
      const alias = hostPalette.value.aliases.get(pane.id);
      const focused = pane.id === tab.focusedId;
      if (!focused && !alias) return [];
      const session = sessions.sessions.find(s => s.id === pane.id);
      const detail = [
        focused ? protocol : session?.kind.toUpperCase(),
        tabNumber,
        panes.length > 1 ? t('terminalExperience.pane', { number: i + 1 }) : tab.address,
      ]
        .filter(Boolean)
        .join(' · ');
      return [
        {
          id: focused ? 'tab-' + tab.id : 'pane-' + pane.id,
          label: focused ? t('sessions.switchTo', { name: tab.name }) : alias!,
          alias: focused ? alias : undefined,
          detail,
          searchOnly: !focused || route.name === 'Terminal',
          run: () => workspace.selectPane(pane.id),
        },
      ];
    });
  }),
);
const actions = computed<PaletteAction[]>(() => [
  ...tabActions.value,
  {
    id: 'quick-ssh',
    label: t('sessions.quickConnect') + ' · SSH',
    disabled: !sessions.canOpenTerminal,
    run: () => quickSsh.value?.open(),
  },
  {
    id: 'desktop',
    label: t('desktop.open'),
    disabled: sessions.sessions.length >= MAX_WORKSPACE_SESSIONS,
    run: () => workspace.openQuickDesktop(),
  },
  ...(!supportsLocalShell
    ? []
    : [
        {
          id: 'new-local-terminal',
          label: t('localTerminal.openDefault'),
          disabled: !sessions.canOpenTerminal,
          run: () => openLocalShell(defaultLocalShell),
        },
        ...localShells.value.map(shell => ({
          id: `local-${shell.id}`,
          label: t('localTerminal.openShell', { name: localShellName(shell, t) }),
          disabled: !sessions.canOpenTerminal,
          run: () => openLocalShell(shell),
        })),
        {
          id: 'refresh-shells',
          label: t(localShellsPending.value ? 'localTerminal.refreshing' : 'localTerminal.refresh'),
          pending: localShellsPending.value,
          keepOpen: true,
          run: refreshLocalShells,
        },
      ]),
  ...terminalActions.value.map(action => ({
    ...action,
    searchOnly: action.id !== 'session-activity' && action.id !== 'ask-ai-selection',
  })),
  {
    id: 'add-host',
    searchOnly: true,
    label: t('home.addHost'),
    alias: t('terminalExperience.newConnection'),
    run: () => router.push({ name: 'Home', query: { addHost: '1' } }),
  },
  ...(['Home', 'Monitoring', 'Agents', 'Settings'] as const)
    .filter(name => name !== route.name)
    .map(name => ({
      id: `view-${name}`,
      searchOnly: true,
      label: t(`navigation.${name.toLowerCase()}`),
      run: () => router.push({ name }),
    })),
  {
    id: 'theme',
    label: t('terminalExperience.toggleTheme'),
    run: () => app.setThemeType(document.documentElement.classList.contains('dark') ? 2 : 1),
  },
  {
    id: 'terminal-settings',
    label: t('terminalExperience.settings'),
    run: () => router.push({ name: 'Settings', query: { section: 'terminal' } }),
  },
  { id: 'keyboard-shortcuts', label: t('terminalExperience.shortcuts'), run: showShortcuts },
  ...hostPalette.value.actions,
  ...(route.name === 'Terminal'
    ? []
    : workspace.tabViews.value.map(tab => ({
        id: 'close-' + tab.id,
        requiresTerm: t('common.close'),
        label: tab.closeLabel,
        disabled: workspace.closing.has(tab.id),
        run: () => workspace.requestCloseTab(tab.id),
      }))),
]);

const onShortcut = (event: KeyboardEvent) => {
  if (
    palette.value?.closing ||
    showWorkspaceLock.value ||
    event.defaultPrevented ||
    ignoreShortcutEvent(event)
  )
    return;
  const target = event.target instanceof HTMLElement ? event.target : null;
  if (target?.closest('[data-shortcut-input]')) return;
  if (
    document.querySelector('[role="menu"][data-state="open"], [role="listbox"][data-state="open"]')
  )
    return;

  const key = readTerminalShortcut(event);
  if (!key || (!key.ctrl && !key.meta)) return;
  const insidePalette = palette.value?.open;
  if (
    !insidePalette &&
    document.querySelector(
      '[data-mobile-surface="page"], [role="dialog"][data-state="open"]:not([data-non-modal]), [role="alertdialog"][data-state="open"]',
    )
  )
    return;

  const inTerminal = Boolean(target?.closest('[data-terminal-input]'));
  const id = assignedShortcut(app.shortcutBindings, key);
  if (!id) {
    if (
      inTerminal &&
      (sameShortcut(key, defaultTerminalShortcuts['copy-terminal']) ||
        sameShortcut(key, defaultTerminalShortcuts['paste-terminal']))
    )
      event.preventDefault();
    return;
  }
  const palettePressed = id === 'palette';
  const inEditor =
    !inTerminal &&
    Boolean(target?.closest('input, textarea, select, [contenteditable="true"], [role="textbox"]'));
  const inCommandLibrary = target?.closest('[data-non-modal]');
  const action =
    !insidePalette &&
    actions.value.find(item => {
      if (item.id !== id) return false;
      if (item.id === 'copy-terminal' || item.id === 'paste-terminal') return inTerminal;
      if (inCommandLibrary)
        return item.id === 'history' || item.id === 'snippets' || item.id === 'find';
      return (
        !inEditor ||
        (id === 'new-local-terminal' && sameShortcut(key, defaultTerminalShortcuts[id]))
      );
    });
  if (!palettePressed && !action) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.repeat) return;
  if (palettePressed) togglePalette();
  else if (action) action.run();
};

let webviewClipboard = false;
const syncClipboardAccelerators = () => {
  const enabled = Boolean(
    document.activeElement?.closest(
      '[data-terminal-input], [data-shortcut-recorder], [data-desktop-input]',
    ),
  );
  if (enabled === webviewClipboard) return;
  webviewClipboard = enabled;
  void invoke('use_webview_clipboard_shortcuts', { enabled }).catch(() => {});
};
const syncAfterFocus = () => queueMicrotask(syncClipboardAccelerators);

onMounted(() => {
  requestAnimationFrame(() => {
    shellReady.value = true;
  });
  window.addEventListener('keydown', onShortcut, true);
  if (!sandboxed && isMacShortcuts && isTauri()) {
    document.addEventListener('focusin', syncAfterFocus);
    document.addEventListener('focusout', syncAfterFocus);
  }
});
const vault = useVaultStore();
const monitoring = useMonitoringStore();
// The layout outlives routed views, including deactivated KeepAlive pages.
const dashboardTargets = computed(() => {
  if (vault.workspaceLocked || vault.status?.locked) return [];
  const saved = new Set(
    hostStore.connections.filter(host => !host.repairIssue).map(host => host.id),
  );
  const watched = new Set(monitoring.watched);
  return monitoring.runningIds
    .filter(id => saved.has(id) && watched.has(id))
    .map(connectionId => ({ connectionId, interval: monitoring.dashboardInterval }));
});
watch(dashboardTargets, targets => monitoring.setTargets('dashboard', targets), {
  immediate: true,
  flush: 'sync',
});
onScopeDispose(() => monitoring.setTargets('dashboard', []));
const showWorkspaceLock = computed(
  () => vault.workspaceLocked && route.name === 'Terminal' && sessions.tabs.length > 0,
);
watch(
  showWorkspaceLock,
  locked => {
    if (!locked) return;
    shortcutsOpen.value = false;
    shortcutsOpener = null;
    editOnClose = false;
  },
  { flush: 'sync' },
);
const onVisibility = () => {
  document.documentElement.toggleAttribute('data-private', document.hidden);
  if (!isTauri()) return;
  if (document.hidden) return vault.suspend();
  void vault.refresh();
  if (PLATFORM_ACCOUNT_ENABLED && route.name === 'Settings' && route.query.section === 'account')
    void refreshAccount(true).catch(() => {});
};
if (sandboxed) {
  onMounted(() => document.addEventListener('visibilitychange', onVisibility));
  onUnmounted(() => document.removeEventListener('visibilitychange', onVisibility));
}
const viewingVault = computed(() => route.name === 'Settings' && route.query.section === 'vault');
let unlistenVault: UnlistenFn | undefined;
let unlistenSystem: UnlistenFn | undefined;
let disposed = false;
const lifecycle: UnlistenFn[] = [];
if (isOhos && !touchTerminal) {
  onMounted(async () => {
    type Area = [number, number];
    const apply = ([width, height]: Area) => {
      shellElement.value?.style.setProperty('--ohos-controls-width', width + 'px');
      shellElement.value?.style.setProperty('--ohos-controls-height', height + 'px');
    };
    let received = false;
    const stop = await listen<Area>('ohos-title-buttons', ({ payload }) => {
      received = true;
      apply(payload);
    }).catch(() => undefined);
    if (disposed) return stop?.();
    if (stop) lifecycle.push(stop);
    const initial = await invoke<Area | null>('ohos_title_button_area').catch(() => null);
    if (!disposed && !received && initial) apply(initial);
  });
}
if (isOhos) {
  onMounted(async () => {
    const stops = await Promise.all([
      listen('ohos-background', () => vault.suspend()),
      listen('ohos-foreground', () => void vault.refresh()),
    ]);
    if (disposed) stops.forEach(stop => stop());
    else lifecycle.push(...stops);
  });
}

onMounted(async () => {
  if (!isTauri()) return;
  const system = await listen<HostSystemUpdate>('host-system-detected', ({ payload }) =>
    hostStore.applyHostSystem(payload),
  ).catch(() => undefined);
  if (disposed) {
    system?.();
    return;
  }
  unlistenSystem = system;
  const stop = await listen<VaultStatus>('credential-vault-status', ({ payload }) =>
    vault.apply(payload),
  ).catch(() => undefined);
  if (disposed) {
    stop?.();
    return;
  }
  unlistenVault = stop;
  await vault.refresh();
});
const viewport = ref<HTMLElement>();
const motionAllowed = useMediaQuery('(prefers-reduced-motion: no-preference)');
const cachedViews = ['TerminalView', 'MonitoringView'];
let routeFade: Animation | undefined;

watch(
  [() => route.name, motionAllowed],
  ([name, allowed], [previousName]) => {
    if (!allowed) {
      routeFade?.cancel();
      return;
    }
    const element = viewport.value;
    if (!element || name === previousName) return;

    const opacity =
      routeFade?.pending || routeFade?.playState === 'running'
        ? getComputedStyle(element).opacity
        : 0.84;
    routeFade?.cancel();
    routeFade = element.animate([{ opacity }, { opacity: 1 }], {
      duration: 150,
      easing: 'cubic-bezier(0.16, 1, 0.3, 1)',
    });
  },
  { flush: 'post' },
);

onBeforeUnmount(() => {
  disposed = true;
  clearClosePaneTimer();
  if (resetTransitionFrame !== undefined) cancelAnimationFrame(resetTransitionFrame);
  lifecycle.forEach(stop => stop());
  unlistenVault?.();
  unlistenSystem?.();
  routeFade?.cancel();
  window.removeEventListener('keydown', onShortcut, true);
  document.removeEventListener('focusin', syncAfterFocus);
  document.removeEventListener('focusout', syncAfterFocus);
});
</script>

<style scoped>
.app-shell {
  --sidebar-width: 178px;
  --sidebar-toggle-start: 10px;
  --sidebar-toggle-size: 32px;
  --sidebar-controls-end: calc(var(--sidebar-toggle-start) + var(--sidebar-toggle-size));
  --sidebar-duration: 200ms;
  --sidebar-easing: cubic-bezier(0.22, 1, 0.36, 1);
  --right-pane-duration: 220ms;

  display: grid;
  grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  height: 100%;
  background: hsl(var(--chrome));
}

/* Only the top row at the right edge shares space with the native buttons. */
@media (min-width: 791px) {
  .app-shell[data-ohos-pc] {
    --title-row-height: max(40px, var(--ohos-controls-height, 0px));
  }

  .app-shell[data-ohos-pc]:not([data-pane-open]) .app-main {
    --bar-controls-width: var(--ohos-controls-width, 140px);
  }

  .app-shell[data-ohos-pc][data-pane-open] .app-main-track {
    --pane-controls-width: var(--ohos-controls-width, 140px);
    --pane-min-width: calc(150px + var(--pane-controls-width));
  }

  .app-shell[data-ohos-pc][data-pane-open][data-page='Terminal'] .app-main-track {
    --pane-min-width: calc(212px + var(--pane-controls-width));
  }
}

@media (max-width: 790px) {
  .app-shell[data-ohos-pc] {
    --nav-controls-width: var(--ohos-controls-width, 140px);
    --nav-controls-height: var(--ohos-controls-height, 0px);
  }
}

.app-shell[data-traffic-lights] {
  --sidebar-toggle-start: 84px;
}

.app-shell[data-touch] {
  position: fixed;
  inset-inline: 0;
  padding-bottom: env(safe-area-inset-bottom);
}
.app-shell[data-sidebar-collapsed='true'] {
  --sidebar-width: 52px;
  --sidebar-duration: 150ms;
}

@media (min-width: 791px) {
  .app-shell[data-traffic-lights] {
    /* The fixed window controls extend past the narrow icon rail. */
    --app-bar-inset: max(14px, calc(var(--sidebar-controls-end) + 8px - var(--sidebar-width)));
  }
}

.app-main-track {
  display: grid;
  grid-template-columns: minmax(0, 1fr) var(--right-pane-gap, 0px) max(
      var(--pane-min-width, 0px),
      var(--right-pane-track, 0px)
    );
  grid-template-rows: minmax(0, 1fr);
  min-width: 0;
  min-height: 0;
  background: hsl(var(--chrome));
}

.app-main {
  position: relative;
  grid-column: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  background: hsl(var(--background));
}

.app-main::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  border-inline-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  pointer-events: none;
  opacity: 0;
}

.app-main-track--pane-open .app-main,
.app-main-track--pane-rendered .app-main {
  border-start-end-radius: var(--radius);
  border-end-end-radius: var(--radius);
}

.app-main-track--pane-open .app-main::after {
  opacity: 1;
}

.vault-notice {
  display: flex;
  min-height: 36px;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-inline: 14px;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--surface));
  font-size: 13px;
}

.app-main-body {
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: auto;
}

.app-main-body--chat {
  flex: none;
}
.app-right-pane {
  grid-column: 3;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  border-start-start-radius: var(--radius);
  border-end-start-radius: var(--radius);
  opacity: 0;
}

.app-right-pane-surface {
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  flex: none;
  width: max(var(--pane-min-width, 0px), var(--right-pane-surface-width, 320px));
  max-width: none;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  border-start-start-radius: var(--radius);
  border-end-start-radius: var(--radius);
  border-inline-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
}

.app-right-pane[data-open='true'] {
  opacity: 1;
}

@media (prefers-reduced-motion: no-preference) {
  .app-shell--ready {
    transition: grid-template-columns var(--sidebar-duration) var(--sidebar-easing);
  }

  .app-shell--ready .app-main-track {
    transition: grid-template-columns var(--right-pane-duration) cubic-bezier(0.22, 1, 0.36, 1);
  }

  .app-shell--ready .app-main::after {
    transition: opacity var(--right-pane-duration) cubic-bezier(0.22, 1, 0.36, 1);
  }

  .app-shell--ready .app-right-pane {
    transition: opacity 150ms cubic-bezier(0.4, 0, 1, 1);
  }

  .app-shell--ready .app-right-pane[data-open='true'] {
    transition: opacity var(--right-pane-duration) cubic-bezier(0.22, 1, 0.36, 1);
  }
}

.app-main-track--instant,
.app-main-track--instant .app-right-pane {
  transition-duration: 0s !important;
}

@media (prefers-reduced-motion: reduce) {
  .app-main-track {
    --right-pane-duration: 0s;
    transition-duration: 0s;
  }
}

@media (max-width: 790px) {
  .app-shell {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
  }
}
</style>
