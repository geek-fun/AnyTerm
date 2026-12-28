import { createSharedComposable, useMediaQuery } from '@vueuse/core';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { isTauri } from '@tauri-apps/api/core';
import { computed, onBeforeUnmount, onMounted, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { touchTerminal } from './usePlatform';

export const usePhoneLayout = createSharedComposable(() => {
  const compact = useMediaQuery('(max-width: 790px), (max-height: 520px)');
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
  const android = /Android/i.test(navigator.userAgent) && isTauri();
  let listener: ReturnType<typeof onBackButtonPress> | undefined;
  const detach = () => {
    void listener?.then(handle => handle.unregister()).catch(() => {});
    listener = undefined;
  };
  const sync = () => {
    const open = document.querySelector(layers);
    if (!open && route.name !== 'Terminal') detach();
    else if (!listener) {
      const registration = onBackButtonPress(() => {
        if (listener !== registration) return;
        if (document.querySelector(layers)) back();
        else if (route.name === 'Terminal') void router.replace({ name: 'Home' });
      });
      listener = registration;
      void registration.catch(() => {
        if (listener === registration) listener = undefined;
      });
    }
  };
  // Back dismisses the top layer before leaving a live workspace. Never disconnect on Back.
  if (android) watch(() => route.name, sync, { flush: 'post' });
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
    if (android) {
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
