<template>
  <div class="app-shell">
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
const cachedViews = ['TerminalView', 'MonitoringView'];
</script>

<style scoped>
.app-shell {
  display: grid;
  grid-template-columns: 154px minmax(0, 1fr);
  height: 100%;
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
