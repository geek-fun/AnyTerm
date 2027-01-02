<template>
  <section class="settings-view" aria-labelledby="settings-section-heading">
    <aside class="settings-sidebar">
      <nav
        ref="settingsNavRef"
        class="relative isolate"
        :class="{ 'settings-nav--liquid-ready': settingsIndicatorVisible }"
        :aria-label="$t('setting.sections')"
      >
        <span
          v-show="settingsIndicatorVisible"
          aria-hidden="true"
          class="settings-liquid-pill pointer-events-none absolute left-0 top-0 z-0 rounded-[6px]"
          :class="{ 'settings-liquid-pill--moving': settingsIndicatorMoving }"
          :style="settingsIndicatorStyle"
        />
        <RouterLink
          v-for="section in sections"
          :key="section.id"
          v-slot="{ href, navigate }"
          :to="{ name: 'Settings', query: section.id === 'general' ? {} : { section: section.id } }"
          custom
        >
          <a
            :href="href"
            class="ui-pressable relative z-10"
            :aria-label="$t(section.title)"
            :aria-current="activeSection.id === section.id ? 'page' : undefined"
            @click="navigate"
          >
            <component :is="section.icon" :size="16" aria-hidden="true" />
            <span :class="{ 'settings-full-label': section.shortTitle }">{{
              $t(section.title)
            }}</span>
            <span v-if="section.shortTitle" class="settings-short-label">{{
              $t(section.shortTitle)
            }}</span>
          </a>
        </RouterLink>
      </nav>
    </aside>

    <section
      class="settings-panel"
      :class="{ 'settings-panel--wide': activeSection.id === 'assistant' }"
      aria-labelledby="settings-section-heading"
    >
      <header class="settings-panel-header">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 id="settings-section-heading">{{ $t(activeSection.title) }}</h2>
          <RouterLink
            v-if="activeSection.id === 'assistant' && route.query.from === 'chat'"
            class="text-sm underline"
            :to="{ name: 'Agents' }"
            >{{ $t('assistant.returnToChat') }}</RouterLink
          >
        </div>
        <p v-if="activeSection.showDescription">{{ $t(activeSection.description) }}</p>
      </header>

      <template v-if="activeSection.id === 'general'">
        <div class="setting-row">
          <div class="setting-label">
            <Label for="settings-language">{{ $t('setting.language') }}</Label>
            <p id="settings-language-help" class="sr-only">{{ $t('setting.languageHelp') }}</p>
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

        <div class="setting-row theme-setting">
          <div class="setting-label">
            <h3 id="settings-theme-label">{{ $t('setting.theme') }}</h3>
            <p id="settings-theme-help" class="sr-only">{{ $t('setting.themeHelp') }}</p>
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
      </template>
      <TerminalSettings v-else-if="activeSection.id === 'terminal'" />
      <AssistantProvider v-else-if="activeSection.id === 'assistant'" />
      <VaultSettings v-else-if="activeSection.id === 'vault'" />
      <AccountSettings v-else-if="PLATFORM_ACCOUNT_ENABLED && activeSection.id === 'account'" />

      <template v-else>
        <div class="setting-row">
          <h3>{{ $t('setting.version') }}</h3>
          <span class="setting-value">{{ appVersion }}</span>
        </div>
        <AppUpdates v-if="!sandboxed" />
        <div class="setting-row">
          <h3>{{ $t('setting.license') }}</h3>
          <span class="setting-value">Apache 2.0</span>
        </div>
        <div class="setting-row">
          <h3>{{ $t('setting.repository') }}</h3>
          <Button
            variant="outline"
            class="gap-1.5"
            :aria-disabled="!!openingLink"
            :pending="openingLink === 'repository'"
            @click="openLink('repository')"
          >
            {{ $t('aside.github') }}
            <Spinner v-if="openingLink === 'repository'" size="sm" />
            <ArrowUpRight v-else :size="16" aria-hidden="true" />
          </Button>
        </div>
        <div class="setting-row">
          <h3>{{ $t('setting.legal') }}</h3>
          <div class="setting-actions">
            <Button
              v-for="target in legalLinks"
              :key="target"
              variant="outline"
              class="gap-1.5"
              :aria-disabled="!!openingLink"
              :pending="openingLink === target"
              @click="openLink(target)"
            >
              {{ $t('mobileAccount.' + target) }}
              <Spinner v-if="openingLink === target" size="sm" />
              <ArrowUpRight v-else :size="16" aria-hidden="true" />
            </Button>
          </div>
        </div>
        <p v-if="linkFailed" class="page-notice" role="alert">{{ $t('setting.linkFailed') }}</p>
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
  Terminal,
  UserRound,
} from 'lucide-vue-next';
import { getVersion } from '@tauri-apps/api/app';
import { isOhos, touchTerminal, sandboxed } from '@/composables/usePlatform';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';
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
import { PLATFORM_ACCOUNT_ENABLED } from '@/common/account';
import { useLiquidIndicator } from '@/composables';
import { lang } from '@/lang';
import { useAppStore } from '@/store';
import { version as buildVersion } from '../../../package.json';

const app = useAppStore();
const route = useRoute();
const appVersion = ref(buildVersion);
const settingsNavRef = ref<HTMLElement | null>(null);

onMounted(async () => {
  if (isTauri()) appVersion.value = await getVersion().catch(() => buildVersion);
});

const sections: readonly {
  id: string;
  title: string;
  shortTitle?: string;
  description: string;
  showDescription?: boolean;
  icon: unknown;
}[] = [
  {
    id: 'general',
    title: 'setting.general',
    description: 'setting.generalDescription',
    icon: SlidersHorizontal,
  },
  {
    id: 'terminal',
    title: 'terminalExperience.settings',
    shortTitle: 'setting.terminalShort',
    description: 'terminalExperience.settingsDescription',
    icon: Terminal,
  },
  {
    id: 'assistant',
    title: 'agents.assistant',
    description: 'assistant.providerDescription',
    showDescription: true,
    icon: MessageSquare,
  },
  {
    id: 'vault',
    title: 'vault.title',
    shortTitle: 'setting.vaultShort',
    description: 'vault.description',
    showDescription: true,
    icon: ShieldCheck,
  },
  ...(PLATFORM_ACCOUNT_ENABLED
    ? [
        {
          id: 'account',
          title: 'account.title',
          showDescription: true,
          description:
            touchTerminal && !isOhos ? 'account.mobileDescription' : 'account.description',
          icon: UserRound,
        },
      ]
    : []),
  { id: 'about', title: 'setting.about', description: 'setting.aboutDescription', icon: Info },
];
const activeSection = computed(
  () => sections.find(section => section.id === route.query.section) ?? sections[0],
);

const {
  visible: settingsIndicatorVisible,
  isMoving: settingsIndicatorMoving,
  indicatorStyle: settingsIndicatorStyle,
} = useLiquidIndicator({
  containerRef: settingsNavRef,
  getActiveElement: () =>
    settingsNavRef.value?.querySelector<HTMLElement>('a[aria-current="page"]') ?? null,
  watchSources: [() => activeSection.value.id],
});

watch(
  [settingsNavRef, activeSection],
  () => {
    const nav = settingsNavRef.value;
    const current = nav?.querySelector<HTMLElement>('a[aria-current="page"]');
    if (!nav || !current || nav.scrollWidth <= nav.clientWidth) return;
    nav.scrollLeft = current.offsetLeft - (nav.clientWidth - current.offsetWidth) / 2;
  },
  { flush: 'post' },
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

const legalLinks = ['privacy', 'terms'] as const;
type AboutLink = 'repository' | (typeof legalLinks)[number];
const aboutUrls: Record<AboutLink, string> = {
  repository: 'https://github.com/geek-fun/AnyTerm',
  privacy: 'https://console.geekfun.club/legal/privacy',
  terms: 'https://console.geekfun.club/legal/terms',
};
const openingLink = ref<AboutLink>();
const linkFailed = ref(false);
const openLink = async (target: AboutLink) => {
  if (openingLink.value) return;
  openingLink.value = target;
  linkFailed.value = false;
  try {
    if (isOhos) await invoke('open_ohos_link', { target });
    else await openUrl(aboutUrls[target]);
  } catch {
    linkFailed.value = true;
  } finally {
    openingLink.value = undefined;
  }
};
</script>

<style scoped>
.settings-view {
  display: grid;
  min-height: 100%;
  grid-template-columns: 184px minmax(0, 1fr);
}

.settings-sidebar {
  border-inline-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--chrome));
  padding: 14px 10px;
}

.settings-sidebar nav {
  display: grid;
  gap: 3px;
}

.settings-sidebar a {
  display: flex;
  min-height: 34px;
  align-items: center;
  gap: 8px;
  border-radius: 6px;
  padding: 5px 10px;
  color: hsl(var(--muted-foreground));
  font-size: 13px;
  font-weight: 500;
}

.settings-liquid-pill {
  background: var(--list-active-bg);
}

.settings-liquid-pill--moving {
  box-shadow: var(--liquid-sheen);
}

.settings-short-label {
  display: none;
}

.settings-sidebar a:hover:not([aria-current='page']) {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.settings-sidebar a[aria-current='page'] {
  background: var(--list-active-bg);
  color: hsl(var(--foreground));
}

.settings-nav--liquid-ready a[aria-current='page'] {
  background: transparent;
}

@media (prefers-reduced-motion: no-preference) {
  .settings-sidebar a {
    transition:
      background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out),
      color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
  }
}

.settings-panel {
  width: 100%;
  max-width: 720px;
  min-width: 0;
  justify-self: center;
  padding: clamp(18px, 3vw, 28px) clamp(16px, 3vw, 32px);
}

.settings-panel--wide {
  max-width: 840px;
}

.settings-panel-header {
  display: grid;
  gap: 4px;
  margin-block-end: 18px;
}

.settings-panel-header h2 {
  font-size: 18px;
  font-weight: 640;
  letter-spacing: -0.02em;
  line-height: 1.3;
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

.setting-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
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
    padding-block: 4px;
    min-width: 0;
  }

  .settings-sidebar nav {
    display: flex;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    padding-block: 3px;
    scrollbar-width: thin;
  }

  .settings-sidebar a {
    flex-shrink: 0;
    white-space: nowrap;
    flex-grow: 1;
    justify-content: center;
    padding-inline: 5px;
  }

  .settings-short-label {
    display: inline;
  }
  .settings-full-label {
    display: none;
  }

  .setting-label:has(label[for='settings-language']) {
    flex: 1 1 auto;
  }
}
@media (max-width: 460px) {
  .settings-sidebar a :deep(svg) {
    display: none;
  }
  .settings-sidebar {
    padding-inline: 4px;
  }
  .settings-sidebar nav {
    gap: 1px;
  }
  .settings-sidebar a {
    font-size: 12px;
  }
}
</style>
