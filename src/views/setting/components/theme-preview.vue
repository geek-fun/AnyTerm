<template>
  <span class="theme-preview" aria-hidden="true">
    <span
      v-for="palette in palettes"
      :key="palette"
      class="preview-window"
      :data-theme-preview="palette"
    >
      <span class="preview-sidebar">
        <Terminal :size="10" />
        <span v-for="item in 3" :key="item" class="preview-nav-item" />
      </span>
      <span class="preview-main">
        <span class="preview-header">
          <span class="preview-title" />
          <span class="preview-add"><Plus :size="8" /></span>
        </span>
        <span v-for="host in 3" :key="host" class="preview-row">
          <span class="preview-host" />
          <span class="preview-status" />
        </span>
      </span>
    </span>
  </span>
</template>

<script setup lang="ts">
import { Plus, Terminal } from 'lucide-vue-next';

const props = defineProps<{ mode: 'system' | 'light' | 'dark' }>();
const palettes = computed(() => (props.mode === 'system' ? ['dark', 'light'] : [props.mode]));
</script>

<style scoped>
.theme-preview {
  display: flex;
  width: 100%;
  min-height: 68px;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border: 1px solid hsl(var(--border));
  border-radius: 5px;
}

.preview-window {
  display: grid;
  min-width: 0;
  flex: 1;
  grid-template-columns: minmax(12px, 23%) minmax(0, 1fr);
  background: hsl(var(--background));
  color: hsl(var(--foreground));
}

.preview-sidebar {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  border-inline-end: 1px solid hsl(var(--border));
  background: hsl(var(--sidebar));
  padding-block: 7px;
}

.preview-nav-item {
  width: 7px;
  height: 4px;
  border-radius: 1px;
  background: hsl(var(--muted-foreground) / 0.4);
}

.preview-nav-item:first-of-type {
  background: hsl(var(--primary-text));
}

.preview-main {
  min-width: 0;
  padding-inline: 9%;
}

.preview-header,
.preview-row {
  display: flex;
  min-height: 13px;
  align-items: center;
  justify-content: space-between;
  gap: 3px;
}

.preview-header {
  min-height: 25px;
  border-block-end: 1px solid hsl(var(--border));
}

.preview-title,
.preview-host {
  width: 57%;
  height: 3px;
  border-radius: 1px;
  background: hsl(var(--muted-foreground) / 0.5);
}

.preview-title {
  width: 35%;
  height: 4px;
  background: hsl(var(--foreground));
}

.preview-add {
  display: grid;
  width: 12px;
  height: 11px;
  flex: 0 0 12px;
  place-items: center;
  border-radius: 2px;
  background: hsl(var(--primary));
  color: hsl(var(--primary-foreground));
}

.preview-row {
  border-block-end: 1px solid hsl(var(--border));
}

.preview-row:nth-child(3) .preview-host {
  width: 44%;
}

.preview-row:nth-child(4) .preview-host {
  width: 52%;
}

.preview-status {
  width: 4px;
  height: 4px;
  flex: 0 0 4px;
  border-radius: 50%;
  background: hsl(var(--muted-foreground) / 0.55);
}

.preview-row:nth-child(2) .preview-status {
  background: hsl(var(--status-success));
}
</style>
