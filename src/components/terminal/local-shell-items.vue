<template>
  <DropdownMenuLabel class="px-2 py-1.5 text-xs font-medium text-muted-foreground">{{
    $t('localTerminal.title')
  }}</DropdownMenuLabel>
  <DropdownMenuItem @select="$emit('launch', defaultLocalShell)">
    {{ $t('localTerminal.defaultShell') }}
  </DropdownMenuItem>
  <DropdownMenuItem v-for="shell in localShells" :key="shell.id" @select="$emit('launch', shell)">
    <span class="truncate" :title="localShellName(shell, t)">{{ localShellName(shell, t) }}</span>
  </DropdownMenuItem>
  <DropdownMenuItem
    :aria-busy="localShellsPending"
    class="min-h-8"
    @select.prevent="refreshLocalShells"
  >
    <RefreshCw :size="14" aria-hidden="true" />
    <span aria-live="polite">
      {{ $t(localShellsPending ? 'localTerminal.refreshing' : 'localTerminal.refresh') }}
    </span>
  </DropdownMenuItem>
  <p v-if="localShellsFailed" class="px-2 py-1.5 text-xs text-destructive-text" role="alert">
    {{ $t('localTerminal.discoveryFailed') }}
  </p>
</template>

<script setup lang="ts">
import { RefreshCw } from 'lucide-vue-next';
import { DropdownMenuItem, DropdownMenuLabel } from '@/components/ui/dropdown-menu';
import {
  defaultLocalShell,
  localShellName,
  localShells,
  localShellsFailed,
  localShellsPending,
  refreshLocalShells,
  type LocalShell,
} from '@/common/localShells';
import { useLang } from '@/lang';

defineEmits<{ launch: [shell: LocalShell] }>();
const { t } = useLang();
</script>
