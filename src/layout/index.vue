<template>
  <div class="app-shell" :data-sidebar-collapsed="app.sidebarCollapsed">
    <AppSidebar />
    <main class="app-main">
      <RouterView v-slot="{ Component }">
        <KeepAlive :include="cachedViews">
          <component :is="Component" />
        </KeepAlive>
      </RouterView>
    </main>
  </div>
</template>

<script setup lang="ts">
import AppSidebar from './components/the-aside.vue';
import { useAppStore } from '@/store';

const app = useAppStore();
const cachedViews = ['TerminalView', 'MonitoringView'];
</script>

<style scoped>
.app-shell {
  display: grid;
  grid-template-columns: var(--sidebar-width, 154px) minmax(0, 1fr);
  height: 100%;
}

.app-shell[data-sidebar-collapsed='true'] {
  --sidebar-width: 52px;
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
