<script setup lang="ts">
import { touchTerminal, supportsLocalShell } from '@/composables/usePlatform';
import { useMediaQuery } from '@vueuse/core';
import { useAssistantWorkspace } from '@/composables/useAssistantWorkspace';
import { House, Command, SquareTerminal, Sparkles } from 'lucide-vue-next';
import WindowControls from './WindowControls.vue';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import TransferPopover from '@/views/ssh/components/transfer-popover.vue';
import LocalShellItems from '@/components/terminal/local-shell-items.vue';
import { refreshLocalShells, type LocalShell } from '@/common/localShells';
import { shortcutLabel } from '@/common/terminalShortcuts';
import { useAppStore, useSessionStore } from '@/store';

defineProps<{
  pageTitle?: string;
  desktopActive?: boolean;
  workspaceLocked?: boolean;
  showWindowControls: boolean;
}>();

const emit = defineEmits<{ palette: []; localShell: [shell: LocalShell] }>();
const narrow = useMediaQuery('(max-width: 359px)');
const app = useAppStore();
const { dockOpen, toggleDock } = useAssistantWorkspace();
const sessions = useSessionStore();
let selected: LocalShell | undefined;
const openPalette = (event: MouseEvent) => {
  if (event.currentTarget instanceof HTMLElement)
    event.currentTarget.focus({ preventScroll: true });
  emit('palette');
};
const launch = (event: Event) => {
  if (!selected) return;
  event.preventDefault();
  const shell = selected;
  selected = undefined;
  emit('localShell', shell);
};
</script>

<template>
  <header
    role="banner"
    class="app-main-bar grid shrink-0 h-10 items-center relative isolate"
    :class="{ 'app-main-bar--native-controls': showWindowControls }"
    data-tauri-drag-region
  >
    <div class="h-full" aria-hidden="true" data-tauri-drag-region />

    <div
      id="app-main-bar-title"
      class="app-main-bar-title flex h-full items-center shrink-0"
      data-tauri-drag-region
    >
      <slot name="title">
        <h1
          v-if="pageTitle && $route.name !== 'Terminal'"
          class="text-sm font-semibold tracking-[-0.015em] min-w-0 select-none truncate"
          :title="pageTitle"
          data-tauri-drag-region
        >
          {{ pageTitle }}
        </h1>
      </slot>
    </div>

    <RouterLink
      v-if="touchTerminal && $route.name === 'Terminal'"
      class="mobile-hosts"
      :to="{ name: 'Home' }"
      :aria-label="$t('sessions.browseHosts')"
      ><House :size="18"
    /></RouterLink>
    <div
      id="app-main-bar-leading"
      class="app-main-bar-leading flex h-full min-w-0 items-center"
      data-tauri-drag-region
    >
      <slot name="leading" />
    </div>

    <div id="app-main-bar-actions" class="app-main-bar-actions flex shrink-0 items-center gap-1.5">
      <div
        v-if="$route.name === 'Agents'"
        id="assistant-window-actions"
        class="flex items-center gap-1 empty:hidden"
      />
      <slot name="actions" />
    </div>

    <div
      v-if="!workspaceLocked"
      class="app-main-bar-shell-actions flex shrink-0 items-center gap-1"
      :class="{ 'pr-1.5': showWindowControls }"
    >
      <template v-if="!desktopActive">
        <TransferPopover />
        <DropdownMenu
          v-if="supportsLocalShell && !(touchTerminal && (narrow || $route.name === 'Agents'))"
          @update:open="open => open && refreshLocalShells()"
        >
          <DropdownMenuTrigger as-child>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              class="h-7 w-7 text-muted-foreground hover:text-foreground disabled:pointer-events-auto disabled:hover:bg-transparent disabled:hover:text-muted-foreground"
              :aria-label="$t('localTerminal.title')"
              :title="$t('localTerminal.title')"
              :disabled="!sessions.canOpenTerminal"
            >
              <SquareTerminal :size="15" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent
            class="max-h-72 w-56 overflow-auto"
            align="end"
            @close-auto-focus="launch"
          >
            <LocalShellItems @launch="shell => (selected = shell)" />
          </DropdownMenuContent>
        </DropdownMenu>
        <Tooltip
          v-if="
            !(
              touchTerminal &&
              narrow &&
              $route.name === 'Terminal' &&
              sessions.activeSession?.kind === 'ssh'
            )
          "
        >
          <TooltipTrigger as-child>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              class="h-7 w-7 text-muted-foreground hover:text-foreground"
              :aria-label="$t('terminalExperience.palette')"
              @click="openPalette"
            >
              <Command :size="15" aria-hidden="true" />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">
            {{
              [$t('terminalExperience.palette'), shortcutLabel(app.shortcutBindings.palette)]
                .filter(Boolean)
                .join(' · ')
            }}
          </TooltipContent>
        </Tooltip>
      </template>
      <Tooltip v-if="$route.name !== 'Agents'">
        <TooltipTrigger as-child>
          <Button
            id="terminal-assistant-toggle"
            type="button"
            variant="ghost"
            size="icon-sm"
            class="h-7 w-7 text-muted-foreground hover:text-foreground aria-pressed:bg-accent aria-pressed:text-primary"
            :aria-label="$t('assistant.toggleDock')"
            :aria-expanded="dockOpen"
            :aria-pressed="dockOpen"
            aria-controls="assistant-workspace"
            @click="toggleDock"
          >
            <Sparkles :size="16" aria-hidden="true" />
          </Button>
        </TooltipTrigger>
        <TooltipContent side="bottom">{{ $t('assistant.aiAssistant') }}</TooltipContent>
      </Tooltip>
    </div>

    <WindowControls v-if="showWindowControls" />
  </header>
</template>

<style scoped>
.app-main-bar {
  container: main-bar / inline-size;
  grid-template-columns:
    var(--app-bar-inset, 14px) auto minmax(0, 1fr)
    auto auto auto;
  min-height: var(--title-row-height, 40px);
  padding-inline-end: calc(10px + var(--bar-controls-width, 0px));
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

.app-main-bar:has(.session-tab[data-active='true']) {
  grid-template-rows: minmax(0, 1fr);
  background: hsl(var(--chrome));
}

.app-main-bar--native-controls {
  padding-inline-end: 0;
}

.app-main-bar-title {
  grid-column: 2;
}

.app-main-bar-title:not(:empty) {
  margin-inline-end: 8px;
}

.app-main-bar-leading {
  grid-column: 3;
}

.app-main-bar-actions {
  grid-column: 4;
  justify-self: end;
}

.app-main-bar-actions:not(:empty) {
  margin-inline-start: 8px;
}

.app-main-bar-actions:empty {
  display: none;
}

.app-main-bar-shell-actions {
  position: relative;
  grid-column: 5;
  justify-self: end;
  margin-inline-start: 6px;
}

.app-main-bar-actions:not(:empty) + .app-main-bar-shell-actions {
  margin-inline-start: 10px;
  padding-inline-start: 10px;
}

.app-main-bar-actions:not(:empty) + .app-main-bar-shell-actions::before {
  content: '';
  position: absolute;
  inset-inline-start: 0;
  top: 50%;
  width: 1px;
  height: 14px;
  transform: translateY(-50%);
  background: var(--workspace-divider);
  pointer-events: none;
}

.app-main-bar :deep(.window-controls) {
  grid-column: 6;
}

@container main-bar (max-width: 595px) {
  .app-main-bar-title:has(+ .app-main-bar-leading :deep(.session-tabs)) {
    display: none;
  }
}

@media (prefers-reduced-motion: no-preference) {
  .app-main-bar {
    transition: grid-template-columns var(--sidebar-duration, 150ms)
      var(--sidebar-easing, cubic-bezier(0.16, 1, 0.3, 1));
  }
}
</style>
