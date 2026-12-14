<script setup lang="ts">
import WindowControls from './WindowControls.vue';

defineProps<{
  pageTitle?: string;
  showWindowControls: boolean;
}>();
</script>

<template>
  <header
    role="banner"
    class="app-main-bar flex shrink-0 h-10 items-center relative isolate"
    :class="{ 'app-main-bar--native-controls': showWindowControls }"
    data-tauri-drag-region
  >
    <div
      id="app-main-bar-title"
      class="app-main-bar-title flex h-full items-center shrink-0"
      data-tauri-drag-region
    >
      <slot name="title">
        <h1
          v-if="pageTitle"
          class="text-sm font-semibold tracking-[-0.015em] min-w-0 select-none truncate"
          :title="pageTitle"
          data-tauri-drag-region
        >
          {{ pageTitle }}
        </h1>
      </slot>
    </div>

    <div
      id="app-main-bar-leading"
      class="app-main-bar-leading flex h-full min-w-0 items-center"
      data-tauri-drag-region
    >
      <slot name="leading" />
    </div>

    <div class="flex-1 shrink-0 h-full min-w-2" data-tauri-drag-region />

    <div
      id="app-main-bar-actions"
      class="app-main-bar-actions flex shrink-0 items-center gap-2"
      :class="{ 'pr-1.5': showWindowControls }"
    >
      <slot name="actions" />
    </div>

    <WindowControls v-if="showWindowControls" />
  </header>
</template>

<style scoped>
.app-main-bar {
  padding-inline-start: max(14px, var(--app-traffic-light-clearance, 0px));
  padding-inline-end: 10px;
  gap: 8px;
}

.app-main-bar::after {
  content: '';
  position: absolute;
  inset-inline: 0;
  bottom: 0;
  z-index: -1;
  border-bottom: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  pointer-events: none;
}

.app-main-bar--native-controls {
  padding-inline-end: 0;
}

.app-main-bar-leading:empty,
.app-main-bar-actions:empty {
  display: none;
}

@media (prefers-reduced-motion: no-preference) {
  .app-main-bar {
    transition: padding-inline-start var(--sidebar-duration, 150ms) var(--sidebar-easing, ease-out);
  }
}
</style>
