<template>
  <div class="app-shell" :data-sidebar-collapsed="app.sidebarCollapsed">
    <AppSidebar />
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
import { useAppStore } from '@/store';

const app = useAppStore();
const route = useRoute();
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
