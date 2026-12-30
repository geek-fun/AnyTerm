import { createSharedComposable, useMediaQuery } from '@vueuse/core';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { listen } from '@tauri-apps/api/event';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { computed, onBeforeUnmount, onMounted, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { isOhos, isTablet, touchTerminal } from './usePlatform';

export const usePhoneLayout = createSharedComposable(() => {
  // ArkWeb shrinks a landscape tablet below 520px when the IME opens.
  // Switching from a dialog to a page would unmount the focused input.
  const compact = useMediaQuery(
    isOhos && isTablet ? '(max-width: 790px)' : '(max-width: 790px), (max-height: 520px)',
  );
  return computed(() => touchTerminal && compact.value);
});

// Radix owns the dismissal order, including nested selects, alerts and busy guards.
// Send Back to the same layer as Escape, never to xterm or a focused password field.
const back = () =>
  document.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
  );

export const useMobileNavigation = () => {
  if (!touchTerminal) return;
  const route = useRoute();
  const router = useRouter();
  const layers = '[data-mobile-surface], .app-dialog, .app-popover, .command-library';
  const nativeBack = (isOhos || /Android/i.test(navigator.userAgent)) && isTauri();
  const subscribe = async (handle: () => void) => {
    if (!isOhos) return onBackButtonPress(handle);
    const unlisten = await listen('ohos-back', handle);
    return { unregister: async () => unlisten() };
  };
  let listener: ReturnType<typeof subscribe> | undefined;
  const detach = () => {
    if (isOhos && listener) void invoke('set_ohos_back_enabled', { enabled: false });
    void listener?.then(handle => handle.unregister()).catch(() => {});
    listener = undefined;
  };
  const sync = () => {
    const open = document.querySelector(layers);
    if (!open && route.name !== 'Terminal') detach();
    else if (!listener) {
      const registration = subscribe(() => {
        if (listener !== registration) return;
        if (document.querySelector(layers)) return void back();
        const exit = document.querySelector<HTMLButtonElement>('[data-exit-fullscreen]');
        if (exit) return exit.click();
        if (route.name === 'Terminal') void router.replace({ name: 'Home' });
      });
      listener = registration;
      if (isOhos) {
        void registration
          .then(() => {
            if (listener === registration)
              return invoke('set_ohos_back_enabled', { enabled: true });
          })
          .catch(() => {});
      }
      void registration.catch(() => {
        if (listener === registration) listener = undefined;
      });
    }
  };
  // Back dismisses the top layer before leaving a live workspace. Never disconnect on Back.
  if (nativeBack) watch(() => route.name, sync, { flush: 'post' });
  const observer = new MutationObserver(sync);
  let start: Touch | undefined;
  const begin = (event: TouchEvent) => {
    const finger = event.touches[0];
    start =
      event.touches.length === 1 &&
      finger.clientX <= 24 &&
      event.target instanceof Element &&
      event.target.closest('[data-mobile-surface="page"]')
        ? finger
        : undefined;
  };
  const cancel = () => {
    start = undefined;
  };
  const finish = (event: TouchEvent) => {
    const origin = start;
    start = undefined;
    const end = event.changedTouches[0];
    if (!origin || !end || origin.identifier !== end.identifier) return;
    const distance = end.clientX - origin.clientX;
    if (distance >= 72 && distance > 2 * Math.abs(end.clientY - origin.clientY)) back();
  };
  onMounted(() => {
    if (nativeBack) {
      observer.observe(document.body, { childList: true });
      sync();
    }
    document.addEventListener('touchstart', begin, { passive: true });
    document.addEventListener('touchend', finish, { passive: true });
    document.addEventListener('touchcancel', cancel);
  });
  onBeforeUnmount(() => {
    observer.disconnect();
    detach();
    document.removeEventListener('touchstart', begin);
    document.removeEventListener('touchend', finish);
    document.removeEventListener('touchcancel', cancel);
  });
};
