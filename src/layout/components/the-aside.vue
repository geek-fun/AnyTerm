<template>
  <aside class="sidebar">
    <div class="brand">
      <span><Terminal :size="15" aria-hidden="true" /></span>AnyTerm
    </div>
    <nav class="navigation" :aria-label="$t('navigation.main')">
      <RouterLink v-for="item in navigation" :key="item.name" :to="{ name: item.name }">
        <component :is="item.icon" :size="16" aria-hidden="true" />
        {{ $t(item.label) }}
      </RouterLink>
    </nav>
    <div class="sidebar-footer">
      <RouterLink :to="{ name: 'Settings' }">
        <Settings :size="16" aria-hidden="true" />
        {{ $t('navigation.settings') }}
      </RouterLink>
      <button type="button" @click="toggleTheme">
        <SunMoon :size="16" aria-hidden="true" />
        {{ $t(isDark ? 'appearance.useLight' : 'appearance.useDark') }}
      </button>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { Activity, Bot, House, Settings, SunMoon, Terminal } from 'lucide-vue-next';
import { useAppStore } from '../../store';

const app = useAppStore();
const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
const systemIsDark = ref(systemTheme.matches);
const isDark = computed(() => (app.themeType === 0 ? systemIsDark.value : app.themeType === 1));
const updateSystemTheme = (event: MediaQueryListEvent) => (systemIsDark.value = event.matches);
onMounted(() => systemTheme.addEventListener('change', updateSystemTheme));
onUnmounted(() => systemTheme.removeEventListener('change', updateSystemTheme));

const navigation = [
  { name: 'Home', icon: House, label: 'navigation.home' },
  { name: 'Terminal', icon: Terminal, label: 'navigation.terminal' },
  { name: 'Monitoring', icon: Activity, label: 'navigation.monitoring' },
  { name: 'Agents', icon: Bot, label: 'navigation.agents' },
];

const toggleTheme = () => app.setThemeType(isDark.value ? 2 : 1);
</script>

<style scoped>
.sidebar {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 18px;
  border-inline-end: 1px solid hsl(var(--border));
  background: hsl(var(--sidebar));
  padding: 17px 6px 10px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 9px;
  margin-inline: 6px;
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
.sidebar button {
  position: relative;
  display: flex;
  min-height: 34px;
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

@media (max-width: 790px) {
  .sidebar {
    flex-flow: row wrap;
    align-items: center;
    gap: 4px 10px;
    border-inline-end: 0;
    border-block-end: 1px solid hsl(var(--border));
    padding: 8px 10px;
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
  .navigation {
    order: 1;
    width: 100%;
  }

  .navigation a {
    flex: 1 0 auto;
    justify-content: center;
    padding-inline: 5px;
  }
}
</style>
