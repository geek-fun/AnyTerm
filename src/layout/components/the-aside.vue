<template>
  <aside class="sidebar" :data-collapsed="app.sidebarCollapsed">
    <div class="sidebar-heading">
      <Tooltip>
        <TooltipTrigger as-child>
          <button
            type="button"
            class="sidebar-toggle ui-pressable"
            :aria-label="$t(toggleLabel)"
            :aria-expanded="!app.sidebarCollapsed"
            aria-controls="app-navigation"
            @click="app.sidebarCollapsed = !app.sidebarCollapsed"
          >
            <component
              :is="app.sidebarCollapsed ? PanelLeftOpen : PanelLeftClose"
              :size="17"
              aria-hidden="true"
            />
          </button>
        </TooltipTrigger>
        <TooltipContent side="right">{{ $t(toggleLabel) }}</TooltipContent>
      </Tooltip>
      <div class="brand" :aria-hidden="app.sidebarCollapsed">
        <span><Terminal :size="15" aria-hidden="true" /></span>AnyTerm
      </div>
    </div>
    <nav id="app-navigation" class="navigation" :aria-label="$t('navigation.main')">
      <Tooltip v-for="item in navigation" :key="item.name">
        <TooltipTrigger as-child>
          <RouterLink
            class="ui-pressable"
            :to="{ name: item.name }"
            :aria-label="$t(item.label)"
            :aria-description="
              item.name === 'Agents' && pendingRequests
                ? $t('mcp.pendingRequests', { count: pendingRequests })
                : undefined
            "
          >
            <component :is="item.icon" :size="16" aria-hidden="true" />
            <span class="sidebar-label" aria-hidden="true">{{ $t(item.label) }}</span>
            <span
              v-if="item.name === 'Agents' && pendingRequests"
              class="pending-dot"
              aria-hidden="true"
            />
          </RouterLink>
        </TooltipTrigger>
        <TooltipContent v-if="app.sidebarCollapsed" side="right">
          {{ $t(item.label) }}
        </TooltipContent>
      </Tooltip>
    </nav>
    <div class="sidebar-footer">
      <DropdownMenu @update:open="open => open && refreshLocalShells()">
        <DropdownMenuTrigger as-child>
          <button
            type="button"
            class="sidebar-action ui-pressable"
            :aria-label="$t('localTerminal.title')"
            :title="app.sidebarCollapsed || compact ? $t('localTerminal.title') : undefined"
            :disabled="sessions.sessions.length >= MAX_TERMINAL_SESSIONS"
          >
            <SquareTerminal :size="16" aria-hidden="true" />
            <span class="sidebar-label" aria-hidden="true">{{ $t('localTerminal.title') }}</span>
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          class="max-h-72 w-56 overflow-auto"
          align="start"
          @close-auto-focus="launch"
        >
          <LocalShellItems @launch="shell => (selected = shell)" />
        </DropdownMenuContent>
      </DropdownMenu>
      <Tooltip>
        <TooltipTrigger as-child>
          <button
            type="button"
            class="sidebar-action ui-pressable"
            :aria-label="$t('terminalExperience.palette')"
            @click="$emit('palette')"
          >
            <Search :size="16" aria-hidden="true" />
            <span class="sidebar-label" aria-hidden="true">{{
              $t('terminalExperience.palette')
            }}</span>
          </button>
        </TooltipTrigger>
        <TooltipContent side="right">
          {{
            [$t('terminalExperience.palette'), shortcutLabel(app.shortcutBindings.palette)]
              .filter(Boolean)
              .join(' · ')
          }}
        </TooltipContent>
      </Tooltip>
      <Tooltip>
        <TooltipTrigger as-child>
          <RouterLink
            class="ui-pressable"
            :to="{ name: 'Settings' }"
            :aria-label="$t('navigation.settings')"
          >
            <Settings :size="16" aria-hidden="true" />
            <span class="sidebar-label" aria-hidden="true">{{ $t('navigation.settings') }}</span>
          </RouterLink>
        </TooltipTrigger>
        <TooltipContent v-if="app.sidebarCollapsed" side="right">
          {{ $t('navigation.settings') }}
        </TooltipContent>
      </Tooltip>
    </div>
  </aside>
</template>

<script setup lang="ts">
import {
  Activity,
  Bot,
  House,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  Settings,
  SquareTerminal,
  Terminal,
} from 'lucide-vue-next';
import { useMediaQuery } from '@vueuse/core';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { mcpState } from '@/common/mcp';
import { MAX_TERMINAL_SESSIONS, useAppStore, useSessionStore } from '@/store';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import LocalShellItems from '@/components/terminal/local-shell-items.vue';
import { refreshLocalShells, type LocalShell } from '@/common/localShells';
import { shortcutLabel } from '@/common/terminalShortcuts';

const emit = defineEmits<{ palette: []; localShell: [shell: LocalShell] }>();
const sessions = useSessionStore();
let selected: LocalShell | undefined;
const launch = (event: Event) => {
  if (!selected) return;
  event.preventDefault();
  const shell = selected;
  selected = undefined;
  emit('localShell', shell);
};
const app = useAppStore();
const compact = useMediaQuery('(max-width: 790px)');
const pendingRequests = computed(() => mcpState.value.requests.length);
const toggleLabel = computed(() =>
  app.sidebarCollapsed ? 'navigation.expandSidebar' : 'navigation.collapseSidebar',
);
const navigation = [
  { name: 'Home', icon: House, label: 'navigation.home' },
  { name: 'Terminal', icon: Terminal, label: 'navigation.terminal' },
  { name: 'Monitoring', icon: Activity, label: 'navigation.monitoring' },
  { name: 'Agents', icon: Bot, label: 'navigation.agents' },
];
</script>

<style scoped>
.sidebar {
  display: flex;
  min-width: 0;
  overflow: hidden;
  flex-direction: column;
  gap: 16px;
  border-inline-end: 1px solid hsl(var(--border));
  background: hsl(var(--sidebar));
  padding: 12px 6px 10px;
}

.sidebar-heading {
  display: flex;
  min-height: 36px;
  align-items: center;
  gap: 5px;
}

.brand {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  gap: 7px;
  font-size: 15px;
  font-weight: 650;
  letter-spacing: -0.02em;
  white-space: nowrap;
}

.brand span {
  display: grid;
  width: 27px;
  height: 27px;
  place-items: center;
  border-radius: 6px;
  background: hsl(var(--primary));
  color: hsl(var(--primary-foreground));
}

.navigation,
.sidebar-footer {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 3px;
}

.sidebar-footer {
  margin-block-start: auto;
}

.sidebar a,
.sidebar-action,
.sidebar-toggle {
  position: relative;
  display: flex;
  min-width: 0;
  min-height: 36px;
  align-items: center;
  gap: 8px;
  border-radius: 5px;
  padding: 5px 11px;
  color: hsl(var(--muted-foreground));
  text-align: start;
  white-space: nowrap;
}

.sidebar-action {
  overflow: hidden;
}
.sidebar-action:disabled {
  opacity: 0.5;
}
.sidebar-action .sidebar-label {
  text-overflow: ellipsis;
}
@media (max-width: 790px) {
  .sidebar-action .sidebar-label {
    display: none;
  }
}
.sidebar-toggle {
  width: 36px;
  flex: 0 0 36px;
  justify-content: center;
  padding: 0;
}

.sidebar svg {
  flex-shrink: 0;
}

.pending-dot {
  position: absolute;
  inset-block-start: 6px;
  inset-inline-start: 23px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: hsl(var(--primary));
}

.sidebar :is(a, button:not(:disabled)):hover,
.sidebar a[aria-current='page'] {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}

.sidebar a::before {
  position: absolute;
  inset-block: 8px;
  inset-inline-start: 0;
  width: 2px;
  border-radius: 2px;
  background: hsl(var(--ring));
  content: '';
  opacity: 0;
  pointer-events: none;
  transform: scaleY(0.4);
}

.sidebar a[aria-current='page']::before {
  opacity: 1;
  transform: scaleY(1);
}

.sidebar-label {
  min-width: 0;
  overflow: hidden;
}

.sidebar[data-collapsed='true'] :is(.brand, .sidebar-label) {
  opacity: 0;
}

@media (prefers-reduced-motion: no-preference) {
  .sidebar a {
    transition:
      background-color 150ms ease-out,
      color 150ms ease-out;
  }

  .sidebar a::before {
    transition: transform 150ms ease-out;
  }

  .sidebar :is(.brand, .sidebar-label) {
    transition: opacity var(--sidebar-duration) var(--sidebar-easing);
  }
}

@media (max-width: 790px) {
  .sidebar {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px 10px;
    border-inline-end: 0;
    border-block-end: 1px solid hsl(var(--border));
    padding: 6px 10px;
  }

  .navigation,
  .sidebar-footer {
    display: flex;
    gap: 1px;
  }

  .sidebar-footer {
    margin: 0;
  }

  .sidebar-label {
    text-overflow: ellipsis;
  }
}

@media (max-width: 700px) {
  .sidebar {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .sidebar-footer {
    grid-column: 2;
    grid-row: 1;
  }

  .navigation {
    grid-column: 1 / -1;
  }

  .navigation a {
    flex: 1 1 auto;
    justify-content: center;
    padding-inline: 5px;
  }
}

@media (max-width: 360px) {
  .navigation a {
    gap: 4px;
    padding-inline: 2px;
    font-size: 13px;
  }
}
</style>
