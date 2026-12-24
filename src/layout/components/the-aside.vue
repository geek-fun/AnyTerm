<template>
  <div class="sidebar-heading" data-tauri-drag-region>
    <Tooltip>
      <TooltipTrigger as-child>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          class="sidebar-toggle text-muted-foreground hover:text-foreground"
          :aria-label="$t(toggleLabel)"
          :aria-expanded="!app.sidebarCollapsed"
          aria-controls="app-navigation"
          @click="app.sidebarCollapsed = !app.sidebarCollapsed"
        >
          <component :is="toggleIcon" :size="18" aria-hidden="true" />
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom">{{ $t(toggleLabel) }}</TooltipContent>
    </Tooltip>
  </div>
  <aside
    ref="asideRef"
    class="sidebar"
    :class="{ 'sidebar--liquid-ready': asideWashVisible }"
    :data-collapsed="collapsed"
    :data-tauri-drag-region="compact || undefined"
  >
    <span
      v-show="asideWashVisible"
      aria-hidden="true"
      class="aside-liquid-wash"
      :class="{ 'aside-liquid-wash--moving': asideWashMoving }"
      :style="asideWashStyle"
    />
    <span
      v-show="asideBarVisible"
      aria-hidden="true"
      class="aside-liquid-bar"
      :class="{
        'aside-liquid-bar--moving': asideBarMoving,
        'aside-liquid-bar--compact': compact,
      }"
      :style="asideBarStyle"
    />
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
        <TooltipContent v-if="collapsed" :side="compact ? 'bottom' : 'right'">
          {{ $t(item.label) }}
        </TooltipContent>
      </Tooltip>
    </nav>
    <div class="sidebar-footer">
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
        <TooltipContent v-if="collapsed" :side="compact ? 'bottom' : 'right'">
          {{ $t('navigation.settings') }}
        </TooltipContent>
      </Tooltip>
      <WindowControls v-if="showCompactWindowControls" class="sidebar-window-controls" />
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
  PanelTopClose,
  PanelTopOpen,
  Settings,
  Terminal,
} from 'lucide-vue-next';
import { useMediaQuery } from '@vueuse/core';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { mcpState } from '@/common/mcp';
import { useAppStore } from '@/store';
import WindowControls from '@/components/layout/WindowControls.vue';
import { useLiquidIndicator } from '@/composables';
import { touchTerminal } from '@/composables/usePlatform';

defineProps<{
  showCompactWindowControls?: boolean;
}>();
const route = useRoute();
const app = useAppStore();
const compact = useMediaQuery('(max-width: 790px)');
const collapsed = computed(() => app.sidebarCollapsed && !(touchTerminal && compact.value));
const asideRef = ref<HTMLElement | null>(null);
const getActiveLink = () =>
  asideRef.value?.querySelector<HTMLElement>('a[aria-current="page"]') ?? null;

const {
  visible: asideWashVisible,
  isMoving: asideWashMoving,
  indicatorStyle: asideWashStyle,
} = useLiquidIndicator({
  containerRef: asideRef,
  getActiveElement: getActiveLink,
  watchSources: [() => route.path, collapsed, compact],
  copyBorderRadius: true,
});

const {
  visible: asideBarVisible,
  isMoving: asideBarMoving,
  indicatorStyle: asideBarStyle,
} = useLiquidIndicator({
  containerRef: asideRef,
  getActiveElement: getActiveLink,
  watchSources: [() => route.path, collapsed, compact],
  jellyIntensity: 0,
  mapRect: rect =>
    compact.value
      ? {
          left: rect.left + 8,
          top: rect.top + rect.height - 2,
          width: Math.max(8, rect.width - 16),
          height: 2,
        }
      : {
          left: rect.left,
          top: rect.top + 8,
          width: 2,
          height: Math.max(8, rect.height - 16),
        },
});
const pendingRequests = computed(() => mcpState.value.requests.length);
const toggleIcon = computed(() => {
  if (compact.value) return app.sidebarCollapsed ? PanelTopOpen : PanelTopClose;
  return app.sidebarCollapsed ? PanelLeftOpen : PanelLeftClose;
});
const toggleLabel = computed(() => {
  if (compact.value) {
    return app.sidebarCollapsed ? 'navigation.showLabels' : 'navigation.hideLabels';
  }
  return app.sidebarCollapsed ? 'navigation.expandSidebar' : 'navigation.collapseSidebar';
});
const navigation = [
  { name: 'Home', icon: House, label: 'navigation.home' },
  { name: 'Terminal', icon: Terminal, label: 'navigation.terminal' },
  { name: 'Monitoring', icon: Activity, label: 'navigation.monitoring' },
  { name: 'Agents', icon: Bot, label: 'navigation.agents' },
];
</script>

<style scoped>
/* Share the rail's grid cell without clipping the window controls when it narrows. */
.sidebar-heading {
  grid-area: 1 / 1;
  align-self: start;
  z-index: 1;
  display: flex;
  align-items: center;
  height: 40px;
  min-width: var(--sidebar-controls-end);
  padding-inline-start: var(--sidebar-toggle-start);
  background: hsl(var(--background));
  box-shadow: inset 0 -1px var(--workspace-divider);
}

.sidebar-toggle {
  width: var(--sidebar-toggle-size);
  height: var(--sidebar-toggle-size);
}

.sidebar {
  grid-area: 1 / 1;
  position: relative;
  isolation: isolate;
  display: flex;
  min-width: 0;
  overflow: hidden;
  flex-direction: column;
  gap: 8px;
  border-inline-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--chrome));
  padding: 48px 8px 10px;
}

.aside-liquid-wash {
  position: absolute;
  left: 0;
  top: 0;
  z-index: 0;
  border-radius: 5px;
  background: var(--tabs-pill-bg);
  box-shadow: var(--tabs-pill-shadow);
  pointer-events: none;
}

.aside-liquid-wash--moving {
  box-shadow: var(--tabs-pill-shadow), var(--liquid-sheen);
}

.aside-liquid-bar {
  position: absolute;
  left: 0;
  top: 0;
  z-index: 2;
  border-radius: 2px;
  background: hsl(var(--ring));
  pointer-events: none;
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

.sidebar a {
  position: relative;
  z-index: 1;
  display: flex;
  min-width: 0;
  min-height: 36px;
  font-weight: 500;
  align-items: center;
  gap: 8px;
  border-radius: 5px;
  padding: 5px 10px;
  color: hsl(var(--muted-foreground));
  text-align: start;
  white-space: nowrap;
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

.sidebar a:hover {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.sidebar a[aria-current='page'] {
  background: var(--tabs-pill-bg);
  color: hsl(var(--primary-text));
  box-shadow: var(--tabs-pill-shadow);
}

.sidebar--liquid-ready a[aria-current='page'],
.sidebar--liquid-ready a[aria-current='page']:hover {
  background: transparent;
  box-shadow: none;
}

.sidebar-label {
  min-width: 0;
  overflow: hidden;
}

.sidebar[data-collapsed='true'] .sidebar-label {
  opacity: 0;
}

@media (prefers-reduced-motion: no-preference) {
  .sidebar a {
    transition:
      background-color 150ms ease-out,
      color 150ms ease-out;
  }

  .sidebar .sidebar-label {
    transition: opacity var(--sidebar-duration) var(--sidebar-easing);
  }
}

@media (max-width: 790px) {
  .sidebar {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px 10px;
    border-inline-end: 0;
    border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
    padding: 4px 10px;
    padding-inline-start: calc(var(--sidebar-controls-end) + 10px);
  }

  .sidebar-heading {
    justify-self: start;
    height: 44px;
    background: transparent;
    box-shadow: none;
  }

  .sidebar[data-collapsed='true'] .sidebar-label {
    display: none;
  }

  .sidebar[data-collapsed='true'] .pending-dot {
    inset-inline-start: calc(50% + 5px);
  }

  .sidebar-window-controls {
    margin-inline-end: -10px;
  }

  .sidebar-window-controls :deep(.window-control) {
    height: 36px;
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
    padding-inline-start: 10px;
  }

  .sidebar-footer {
    grid-column: 2;
    grid-row: 1;
  }

  .navigation {
    grid-column: 1 / -1;
    grid-row: 2;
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
