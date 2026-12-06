<template>
  <section class="settings-view" aria-labelledby="settings-title">
    <aside class="settings-sidebar">
      <h1 id="settings-title">{{ $t('navigation.settings') }}</h1>
      <nav :aria-label="$t('setting.sections')">
        <RouterLink
          v-for="section in sections"
          :key="section.id"
          v-slot="{ href, navigate }"
          :to="{ name: 'Settings', query: section.id === 'general' ? {} : { section: section.id } }"
          custom
        >
          <a
            :href="href"
            :aria-current="activeSection.id === section.id ? 'page' : undefined"
            @click="navigate"
          >
            <component :is="section.icon" :size="16" aria-hidden="true" />
            {{ $t(section.title) }}
          </a>
        </RouterLink>
      </nav>
    </aside>

    <section class="settings-panel" aria-labelledby="settings-section-heading">
      <header class="settings-panel-header">
        <h2 id="settings-section-heading">{{ $t(activeSection.title) }}</h2>
        <p>{{ $t(activeSection.description) }}</p>
      </header>

      <div v-if="activeSection.id === 'general'" class="setting-row">
        <div class="setting-label">
          <Label for="settings-language">{{ $t('setting.language') }}</Label>
          <p id="settings-language-help">{{ $t('setting.languageHelp') }}</p>
        </div>
        <Select :model-value="app.languageType" @update:model-value="setLanguage">
          <SelectTrigger
            id="settings-language"
            class="language-select"
            aria-describedby="settings-language-help"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="auto">{{ $t('setting.auto') }}</SelectItem>
            <SelectItem value="enUS">English</SelectItem>
            <SelectItem value="zhCN">简体中文</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div v-else-if="activeSection.id === 'appearance'" class="setting-row theme-setting">
        <div class="setting-label">
          <h3 id="settings-theme-label">{{ $t('setting.theme') }}</h3>
          <p id="settings-theme-help">{{ $t('setting.themeHelp') }}</p>
        </div>
        <RadioGroup
          :model-value="String(app.themeType)"
          class="theme-options"
          orientation="horizontal"
          aria-labelledby="settings-theme-label"
          aria-describedby="settings-theme-help"
          @update:model-value="setTheme"
        >
          <RadioGroupItem
            v-for="theme in themes"
            :key="theme.value"
            :value="theme.value"
            class="theme-option ui-pressable"
          >
            <ThemePreview :mode="theme.preview" />
            <span class="theme-caption">
              {{ $t(theme.label) }}
              <RadioGroupIndicator as-child
                ><Check :size="15" aria-hidden="true"
              /></RadioGroupIndicator>
            </span>
          </RadioGroupItem>
        </RadioGroup>
      </div>

      <TerminalSettings v-else-if="activeSection.id === 'terminal'" />
      <AssistantProvider v-else-if="activeSection.id === 'assistant'" />
      <VaultSettings v-else-if="activeSection.id === 'vault'" />
      <AccountSettings v-else-if="activeSection.id === 'account'" />

      <template v-else>
        <div class="setting-row">
          <h3>{{ $t('setting.version') }}</h3>
          <span class="setting-value">{{ appVersion }}</span>
        </div>
        <AppUpdates />
        <div class="setting-row">
          <h3>{{ $t('setting.license') }}</h3>
          <span class="setting-value">Apache 2.0</span>
        </div>
        <div class="setting-row">
          <h3>{{ $t('setting.repository') }}</h3>
          <Button variant="outline" class="gap-1.5" @click="openRepository">
            {{ $t('aside.github') }} <ArrowUpRight :size="14" aria-hidden="true" />
          </Button>
        </div>
      </template>
    </section>
  </section>
</template>

<script setup lang="ts">
import {
  ArrowUpRight,
  Check,
  Info,
  MessageSquare,
  ShieldCheck,
  SlidersHorizontal,
  SunMoon,
  Terminal,
  UserRound,
} from 'lucide-vue-next';
import { getVersion } from '@tauri-apps/api/app';
import { isTauri } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { RadioGroup } from '@/components/ui/radio-group';
import { RadioGroupIndicator, RadioGroupItem } from 'radix-vue';
import AppUpdates from './components/app-updates.vue';
import ThemePreview from './components/theme-preview.vue';
import TerminalSettings from './components/terminal-settings.vue';
import AssistantProvider from './components/assistant-provider.vue';
import AccountSettings from './components/account-settings.vue';
import VaultSettings from './components/vault-settings.vue';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { lang } from '@/lang';
import { useAppStore } from '@/store';
import { version as buildVersion } from '../../../package.json';

const app = useAppStore();
const route = useRoute();
const appVersion = ref(buildVersion);

onMounted(async () => {
  if (isTauri()) appVersion.value = await getVersion().catch(() => buildVersion);
});

const sections = [
  {
    id: 'general',
    title: 'setting.general',
    description: 'setting.generalDescription',
    icon: SlidersHorizontal,
  },
  {
    id: 'appearance',
    title: 'setting.appearance',
    description: 'setting.appearanceDescription',
    icon: SunMoon,
  },
  {
    id: 'terminal',
    title: 'terminalExperience.settings',
    description: 'terminalExperience.settingsDescription',
    icon: Terminal,
  },
  {
    id: 'assistant',
    title: 'agents.assistant',
    description: 'assistant.providerDescription',
    icon: MessageSquare,
  },
  { id: 'vault', title: 'vault.title', description: 'vault.description', icon: ShieldCheck },
  { id: 'account', title: 'account.title', description: 'account.description', icon: UserRound },
  { id: 'about', title: 'setting.about', description: 'setting.aboutDescription', icon: Info },
] as const;
const activeSection = computed(
  () => sections.find(section => section.id === route.query.section) ?? sections[0],
);

const themes = [
  { value: '0', label: 'setting.auto', preview: 'system' },
  { value: '2', label: 'setting.light', preview: 'light' },
  { value: '1', label: 'setting.dark', preview: 'dark' },
] as const;

function setTheme(value: unknown) {
  const theme = themes.find(option => option.value === value);
  if (theme) app.setThemeType(Number(theme.value));
}

function setLanguage(value: unknown) {
  if (value !== 'auto' && value !== 'zhCN' && value !== 'enUS') return;
  app.setLanguageType(value);
  lang.global.locale.value = app.languageName;
}

const openRepository = () => openUrl('https://github.com/geek-fun/AnyTerm');
</script>

<style scoped>
.settings-view {
  display: grid;
  min-height: 100%;
  grid-template-columns: 184px minmax(0, 1fr);
}

.settings-sidebar {
  border-inline-end: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding: 20px 12px;
}

.settings-sidebar h1 {
  margin: 0 8px 16px;
  font-size: 18px;
  font-weight: 640;
  letter-spacing: -0.02em;
}

.settings-sidebar nav {
  display: grid;
  gap: 4px;
}

.settings-sidebar a {
  display: flex;
  min-height: 36px;
  align-items: center;
  gap: 8px;
  border-radius: 5px;
  padding: 5px 8px;
  color: hsl(var(--muted-foreground));
}

.settings-sidebar a[aria-current='page'],
.settings-sidebar a:hover {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}

.settings-sidebar a[aria-current='page'] {
  font-weight: 600;
}

.settings-panel {
  width: 100%;
  max-width: 720px;
  min-width: 0;
  justify-self: center;
  padding: clamp(24px, 4vw, 48px) clamp(16px, 3vw, 32px);
}

.settings-panel-header {
  display: grid;
  gap: 6px;
  margin-block-end: 28px;
}

.settings-panel-header h2 {
  font-size: 25px;
  font-weight: 640;
  letter-spacing: -0.025em;
  line-height: 1.2;
}

.settings-panel-header p,
.setting-row p,
.setting-value {
  color: hsl(var(--muted-foreground));
}

.setting-row {
  display: flex;
  min-height: 64px;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px 20px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 14px;
}

.setting-label {
  display: grid;
  flex: 1 1 180px;
  gap: 4px;
}

.setting-row h3 {
  font-weight: 600;
}

.setting-row p {
  font-size: 13px;
}

.language-select {
  width: auto;
  min-width: 132px;
  max-width: 100%;
}

.theme-setting {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 14px;
}

.theme-options {
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.theme-option {
  display: grid;
  min-width: 0;
  gap: 9px;
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
  background: hsl(var(--surface));
  padding: 8px;
  text-align: start;
}

.theme-option:hover {
  background: hsl(var(--accent));
}

.theme-option[data-state='checked'] {
  background: hsl(var(--accent));
}

.theme-option[data-state='checked']:not(:focus-visible) {
  border-color: hsl(var(--muted-foreground));
}

.theme-caption {
  display: flex;
  min-height: 23px;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 2px 5px;
  padding-inline: 2px;
  font-size: 13px;
  font-weight: 550;
}

@media (max-width: 620px) {
  .settings-view {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto 1fr;
  }

  .settings-sidebar {
    border-inline-end: 0;
    border-block-end: 1px solid hsl(var(--border));
    padding-block: 12px 8px;
  }

  .settings-sidebar h1 {
    margin-block-end: 8px;
  }

  .settings-sidebar nav {
    display: flex;
    flex-wrap: wrap;
  }
}
</style>
