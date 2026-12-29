<script setup lang="ts">
import { Folder, ScreenShare, SquareTerminal, Terminal } from 'lucide-vue-next';
import type { WorkspaceSession } from '@/store';
defineProps<{ kind: WorkspaceSession['kind']; size?: number }>();
</script>
<template>
  <Folder v-if="kind === 'files'" :size="13" aria-hidden="true" />
  <svg
    v-else-if="kind === 'rdp'"
    :width="size ?? 13"
    :height="size ?? 13"
    viewBox="0 0 13 13"
    fill="currentColor"
    aria-hidden="true"
  >
    <path d="M0 0h6v6H0zM7 0h6v6H7zM0 7h6v6H0zM7 7h6v6H7z" />
  </svg>
  <ScreenShare v-else-if="kind === 'vnc'" :size="size ?? 14" aria-hidden="true" />
  <SquareTerminal v-else-if="kind === 'ssh'" :size="size ?? 14" aria-hidden="true" />
  <Terminal v-else :size="14" aria-hidden="true" />
</template>
