<template>
  <div class="app-shell" :data-sidebar-collapsed="app.sidebarCollapsed">
    <AppSidebar @palette="togglePalette" @local-shell="openLocalShell" />
    <div class="app-content">
      <div
        v-if="vault.status?.mode === 'hardened' && vault.status.locked && !viewingVault"
        class="vault-notice"
      >
        <span role="status">{{ $t('vault.locked') }}</span>
        <Button variant="link" as-child>
          <RouterLink :to="{ name: 'Settings', query: { section: 'vault' } }">
            {{ $t('vault.unlock') }}
          </RouterLink>
        </Button>
      </div>
      <main ref="viewport" class="app-main">
        <RouterView v-slot="{ Component }">
          <KeepAlive :include="cachedViews">
            <component :is="Component" />
          </KeepAlive>
        </RouterView>
      </main>
    </div>
    <CommandPalette ref="palette" :actions="actions" />
  </div>
</template>

<script setup lang="ts">
import { useMediaQuery } from '@vueuse/core';
import { isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { Button } from '@/components/ui/button';
import type { VaultStatus } from '@/common/vault';
import { useVaultStore } from '@/store/vaultStore';
import AppSidebar from './components/the-aside.vue';
import { useAppStore, useConnectionStore, useSessionStore } from '@/store';
import { useLang } from '@/lang';
import { toast } from 'vue-sonner';
import CommandPalette from '@/components/terminal/command-palette.vue';
import {
  beforeTerminalPaletteOpen,
  terminalPaletteActions,
  type PaletteAction,
} from '@/components/terminal/paletteActions';
import {
  defaultLocalShell,
  localShellName,
  localShells,
  refreshLocalShells,
  type LocalShell,
} from '@/common/localShells';
import { matchesTerminalShortcut } from '@/common/terminalPreferences';

const app = useAppStore();
const route = useRoute();
const router = useRouter();
const { t } = useLang();
const hostStore = useConnectionStore();
const sessions = useSessionStore();
const palette = useTemplateRef<InstanceType<typeof CommandPalette>>('palette');
const terminalActions = shallowRef<PaletteAction[]>([]);
provide(terminalPaletteActions, terminalActions);
const beforePaletteOpen = shallowRef<() => void>();
provide(beforeTerminalPaletteOpen, beforePaletteOpen);
const togglePalette = () => {
  if (!palette.value?.open) {
    beforePaletteOpen.value?.();
    if (isTauri()) void refreshLocalShells();
  }
  palette.value?.toggle();
};

const openHost = (host: (typeof hostStore.connections)[number]) => {
  if (sessions.open(host)) void router.push({ name: 'Terminal' });
  else toast.error(t('sessions.limit'));
};
const openLocalShell = (shell: LocalShell) => {
  if (sessions.openLocal(shell)) void router.push({ name: 'Terminal' });
  else toast.error(t('sessions.limit'));
};
const actions = computed<PaletteAction[]>(() => [
  {
    id: 'new-connection',
    label: t('terminalExperience.newConnection'),
    run: () => router.push({ name: 'Home', query: { addHost: '1' } }),
  },
  ...(['Home', 'Terminal', 'Monitoring', 'Agents', 'Settings'] as const).map(name => ({
    id: `view-${name}`,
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
  ...terminalActions.value,
  {
    id: 'new-local-terminal',
    label: t('localTerminal.openDefault'),
    run: () => openLocalShell(defaultLocalShell),
  },
  ...localShells.value.map(shell => ({
    id: `local-${shell.id}`,
    label: t('localTerminal.openShell', { name: localShellName(shell, t) }),
    run: () => openLocalShell(shell),
  })),
  ...hostStore.connections.map(host => ({
    id: `host-${host.id}`,
    label: t('terminalExperience.openHost', { name: host.name }),
    detail: host.host,
    run: () => openHost(host),
  })),
]);

const onShortcut = (event: KeyboardEvent) => {
  if (
    event.isComposing ||
    event.defaultPrevented ||
    (event.target instanceof HTMLElement && event.target.hasAttribute('data-shortcut-input'))
  )
    return;
  if (
    !palette.value?.open &&
    document.querySelector(
      '[role="dialog"][data-state="open"]:not([data-non-modal]), [role="alertdialog"][data-state="open"]',
    )
  )
    return;
  const palettePressed = matchesTerminalShortcut(event, app.terminalShortcuts.palette);
  const action =
    !palette.value?.open &&
    terminalActions.value.find(
      item => item.shortcut && matchesTerminalShortcut(event, app.terminalShortcuts[item.shortcut]),
    );
  if (!palettePressed && !action) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.repeat) return;
  if (palettePressed) togglePalette();
  else if (action) action.run();
};

onMounted(() => window.addEventListener('keydown', onShortcut, true));
const vault = useVaultStore();
const viewingVault = computed(() => route.name === 'Settings' && route.query.section === 'vault');
let unlistenVault: UnlistenFn | undefined;
let disposed = false;

onMounted(async () => {
  if (!isTauri()) return;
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
        : 0.82;
    routeFade?.cancel();
    routeFade = element.animate([{ opacity }, { opacity: 1 }], {
      duration: 150,
      easing: 'ease-out',
    });
  },
  { flush: 'post' },
);

onBeforeUnmount(() => {
  disposed = true;
  unlistenVault?.();
  routeFade?.cancel();
  window.removeEventListener('keydown', onShortcut, true);
});
</script>

<style scoped>
.app-shell {
  --sidebar-width: 154px;
  --sidebar-duration: 190ms;
  --sidebar-easing: cubic-bezier(0.32, 0.72, 0.35, 1);

  display: grid;
  grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  height: 100%;
}

.app-shell[data-sidebar-collapsed='true'] {
  --sidebar-width: 52px;
  --sidebar-duration: 150ms;
}

@media (prefers-reduced-motion: no-preference) {
  .app-shell {
    transition: grid-template-columns var(--sidebar-duration) var(--sidebar-easing);
  }
}

.app-content {
  display: flex;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
}

.vault-notice {
  display: flex;
  min-height: 38px;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-inline: 16px;
  border-block-end: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  font-size: 13px;
}

.app-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  min-height: 0;
  overflow: auto;
}

@media (max-width: 790px) {
  .app-shell {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
  }
}
</style>
