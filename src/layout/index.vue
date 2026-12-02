<template>
  <div class="app-shell" :data-sidebar-collapsed="app.sidebarCollapsed">
    <AppSidebar />
    <main ref="viewport" class="app-main">
      <RouterView v-slot="{ Component }">
        <KeepAlive :include="cachedViews">
          <component :is="Component" />
        </KeepAlive>
      </RouterView>
    </main>
  </div>
</template>

<script setup lang="ts">
import { useMediaQuery } from '@vueuse/core';
import AppSidebar from './components/the-aside.vue';
import { useAppStore } from '@/store';

const app = useAppStore();
const route = useRoute();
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

onBeforeUnmount(() => routeFade?.cancel());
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

.app-main {
  min-width: 0;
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
