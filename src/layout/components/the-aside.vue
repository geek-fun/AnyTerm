<template>
  <aside class="sidebar" :data-collapsed="app.sidebarCollapsed">
    <div class="sidebar-heading">
      <div v-if="!app.sidebarCollapsed" class="brand">
        <span><Terminal :size="15" aria-hidden="true" /></span>AnyTerm
      </div>
      <Tooltip>
        <TooltipTrigger as-child>
          <button
            type="button"
            class="sidebar-toggle"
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
    </div>
    <nav id="app-navigation" class="navigation" :aria-label="$t('navigation.main')">
      <Tooltip v-for="item in navigation" :key="item.name">
        <TooltipTrigger as-child>
          <RouterLink :to="{ name: item.name }" :aria-label="$t(item.label)">
            <component :is="item.icon" :size="16" aria-hidden="true" />
            <span v-if="!app.sidebarCollapsed">{{ $t(item.label) }}</span>
          </RouterLink>
        </TooltipTrigger>
        <TooltipContent v-if="app.sidebarCollapsed" side="right">
          {{ $t(item.label) }}
        </TooltipContent>
      </Tooltip>
    </nav>
    <div class="sidebar-footer">
      <Tooltip>
        <TooltipTrigger as-child>
          <RouterLink :to="{ name: 'Settings' }" :aria-label="$t('navigation.settings')">
            <Settings :size="16" aria-hidden="true" />
            <span v-if="!app.sidebarCollapsed">{{ $t('navigation.settings') }}</span>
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
  Settings,
  Terminal,
} from 'lucide-vue-next';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useAppStore } from '@/store';

const app = useAppStore();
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
  justify-content: space-between;
  gap: 6px;
  padding-inline-start: 6px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 15px;
  font-weight: 650;
  letter-spacing: -0.02em;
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
  gap: 3px;
}

.sidebar-footer {
  margin-block-start: auto;
}

.sidebar a,
.sidebar-toggle {
  position: relative;
  display: flex;
  min-height: 36px;
  align-items: center;
  gap: 8px;
  border-radius: 5px;
  padding: 5px 10px;
  color: hsl(var(--muted-foreground));
  text-align: start;
  white-space: nowrap;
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

.sidebar :is(a, button):hover,
.sidebar a[aria-current='page'] {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}

.sidebar a[aria-current='page'] {
  font-weight: 600;
}

.sidebar a[aria-current='page']::before {
  position: absolute;
  inset-block: 8px;
  inset-inline-start: 0;
  width: 2px;
  border-radius: 2px;
  background: hsl(var(--ring));
  content: '';
}

.sidebar[data-collapsed='true'] .sidebar-heading {
  justify-content: center;
  padding-inline-start: 0;
}

.sidebar[data-collapsed='true'] a {
  width: 36px;
  justify-content: center;
  margin-inline: auto;
  padding-inline: 0;
}

@media (max-width: 790px) {
  .sidebar {
    flex-flow: row wrap;
    align-items: center;
    gap: 4px 10px;
    border-inline-end: 0;
    border-block-end: 1px solid hsl(var(--border));
    padding: 6px 10px;
  }

  .sidebar-heading {
    padding-inline-start: 0;
  }

  .navigation,
  .sidebar-footer {
    display: flex;
    flex-wrap: wrap;
    gap: 1px;
  }

  .sidebar-footer {
    margin: 0 0 0 auto;
  }
}

@media (max-width: 560px) {
  .sidebar[data-collapsed='false'] .navigation {
    order: 1;
    width: 100%;
  }

  .sidebar[data-collapsed='false'] .navigation a {
    flex: 1 0 auto;
    justify-content: center;
    padding-inline: 5px;
  }
}
</style>
