import { touchTerminal } from '@/composables/usePlatform';
import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { onBeforeUnmount, onMounted, ref } from 'vue';

export const shouldReserveMacTrafficLightInset = (
  isMac: boolean,
  isFullscreen: boolean,
  isDesktop = true,
): boolean => isDesktop && isMac && !isFullscreen;

export const useWindowControls = () => {
  const isMaximized = ref(false);
  const isFullscreen = ref(false);
  let unlistenResize: (() => void) | null = null;

  const refreshState = async () => {
    if (!isTauri() || touchTerminal) return;
    try {
      const appWindow = getCurrentWindow();
      const [maximized, fullscreen] = await Promise.all([
        appWindow.isMaximized(),
        appWindow.isFullscreen(),
      ]);
      isMaximized.value = maximized;
      isFullscreen.value = fullscreen;
    } catch {
      // Browser preview / fixture without window plugin
    }
  };

  const minimize = () => {
    if (!isTauri() || touchTerminal) return;
    return getCurrentWindow().minimize();
  };

  const toggleMaximize = () => {
    if (!isTauri() || touchTerminal) return;
    return getCurrentWindow().toggleMaximize();
  };

  const close = () => {
    if (!isTauri() || touchTerminal) return;
    return getCurrentWindow().close();
  };

  onMounted(async () => {
    await refreshState();
    if (!isTauri() || touchTerminal) return;
    try {
      unlistenResize = await getCurrentWindow().onResized(() => {
        void refreshState();
      });
    } catch {
      // Browser preview / fixture without resize listener
    }
  });

  onBeforeUnmount(() => {
    unlistenResize?.();
  });

  return {
    isMaximized,
    isFullscreen,
    minimize,
    toggleMaximize,
    close,
  };
};
