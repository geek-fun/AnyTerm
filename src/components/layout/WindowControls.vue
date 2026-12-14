<script setup lang="ts">
import { usePlatform, useWindowControls } from '@/composables';

const { isMaximized, minimize, toggleMaximize, close } = useWindowControls();
const { isMac, platformReady } = usePlatform();
</script>

<template>
  <div v-if="platformReady && !isMac" class="window-controls flex items-stretch shrink-0">
    <button
      type="button"
      class="window-control ui-pressable inline-flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-foreground/10 hover:text-foreground transition-colors duration-150 motion-reduce:transition-none"
      :aria-label="$t('window.minimize')"
      :title="$t('window.minimize')"
      @click="minimize"
    >
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <rect x="2" y="5.5" width="8" height="1" fill="currentColor" />
      </svg>
    </button>
    <button
      type="button"
      class="window-control ui-pressable inline-flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-foreground/10 hover:text-foreground transition-colors duration-150 motion-reduce:transition-none"
      :aria-label="$t(isMaximized ? 'window.restore' : 'window.maximize')"
      :title="$t(isMaximized ? 'window.restore' : 'window.maximize')"
      @click="toggleMaximize"
    >
      <svg v-if="isMaximized" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <rect
          x="1.5"
          y="3.5"
          width="7"
          height="7"
          rx="0.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1"
        />
        <rect
          x="3.5"
          y="1.5"
          width="7"
          height="7"
          rx="0.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1"
        />
      </svg>
      <svg v-else width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <rect
          x="1.5"
          y="1.5"
          width="9"
          height="9"
          rx="1"
          fill="none"
          stroke="currentColor"
          stroke-width="1"
        />
      </svg>
    </button>
    <button
      type="button"
      class="window-control window-control--close ui-pressable inline-flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-red-500 hover:text-white transition-colors duration-150 motion-reduce:transition-none"
      :aria-label="$t('common.close')"
      :title="$t('common.close')"
      @click="close"
    >
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <line x1="2" y1="2" x2="10" y2="10" stroke="currentColor" stroke-width="1.2" />
        <line x1="10" y1="2" x2="2" y2="10" stroke="currentColor" stroke-width="1.2" />
      </svg>
    </button>
  </div>
</template>
