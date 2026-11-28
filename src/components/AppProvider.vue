<template>
  <TooltipProvider :delay-duration="400">
    <slot></slot>
    <Toaster :theme="toasterTheme" rich-colors position="top-center" />
  </TooltipProvider>
</template>

<script lang="ts" setup>
import { Toaster } from 'vue-sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useAppStore } from '../store';

const appStore = useAppStore();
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

const toasterTheme = computed(() => (isDark.value ? 'dark' : 'light'));
</script>
