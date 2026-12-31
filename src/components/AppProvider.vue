<template>
  <TooltipProvider :delay-duration="400" :disabled="phone">
    <slot></slot>
    <Toaster :theme="toasterTheme" rich-colors position="top-center" />
  </TooltipProvider>
</template>

<script lang="ts" setup>
import { Toaster } from 'vue-sonner';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { TooltipProvider } from '@/components/ui/tooltip';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { touchTerminal, usePlatform } from '@/composables/usePlatform';
import { accountRequest } from '@/mobile/account';
import { PLATFORM_ACCOUNT_ENABLED, refreshAccount } from '@/common/account';
import { refreshMcp } from '@/common/mcp';
import { useAppStore } from '../store';

const phone = usePhoneLayout();
const appStore = useAppStore();
let stopMcp: UnlistenFn | undefined;
let stopAccount: UnlistenFn | undefined;
let disposed = false;
onMounted(async () => {
  if (!isTauri()) return;
  try {
    stopMcp = await listen('mcp-state-changed', () => void refreshMcp().catch(() => {}));
    if (disposed) stopMcp();
    else await refreshMcp();
  } catch {
    // Agents can reload bridge state when opened.
  }
});
onMounted(async () => {
  if (!isTauri() || !PLATFORM_ACCOUNT_ENABLED) return;
  try {
    stopAccount = await listen('anyterm-account-changed', () => {
      void refreshAccount().catch(() => {});
    });
    if (disposed) stopAccount();
  } catch {
    // Account Settings can retry.
  }
});
onUnmounted(() => {
  disposed = true;
  stopMcp?.();
  stopAccount?.();
});
// system theme preference
const themeMedia = window.matchMedia('(prefers-color-scheme: light)');
const systemTheme = ref(themeMedia.matches);
themeMedia.addListener(e => {
  systemTheme.value = e.matches;
});

// restore the persisted choice (older versions stored the raw number)
onMounted(() => {
  const themeType: number = Number(localStorage.getItem('theme-type')) || 0;
  if (themeType !== appStore.themeType) {
    appStore.setThemeType(themeType);
  }
});

// resolve "auto" against the system preference, then reflect it on <html>
const isDark = computed(() =>
  appStore.themeType === 0 ? !systemTheme.value : appStore.themeType === 1,
);
watchEffect(() => {
  document.documentElement.classList.toggle('dark', isDark.value);
});

const { platform } = usePlatform();
watchEffect(() => {
  if (isTauri() && platform.value === 'ohos' && !touchTerminal)
    void invoke('set_ohos_window_theme', { dark: isDark.value }).catch(() => {});
  if (isTauri() && platform.value === 'android')
    void accountRequest('appearance', { dark: isDark.value }).catch(() => {});
});

const toasterTheme = computed(() => (isDark.value ? 'dark' : 'light'));
</script>
