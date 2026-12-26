import { invoke, isTauri } from '@tauri-apps/api/core';
import { computed, ref } from 'vue';

export type HostPlatform = 'ios' | 'android' | 'macos' | 'windows' | 'linux' | 'unknown';

// iPadOS can request a desktop user agent. A touch screen alone also matches laptops.
export const isIPad =
  typeof navigator !== 'undefined' &&
  (/iPad/i.test(navigator.userAgent) ||
    (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1));

export const isIOS =
  isIPad || (typeof navigator !== 'undefined' && /iPhone|iPod/i.test(navigator.userAgent));
export const touchTerminal =
  isIOS || (typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent));

const detectBrowserPlatform = (): HostPlatform => {
  if (typeof navigator === 'undefined') return 'unknown';
  const source = `${navigator.platform ?? ''} ${navigator.userAgent ?? ''}`.toLowerCase();
  if (touchTerminal) return source.includes('android') ? 'android' : 'ios';
  if (source.includes('mac')) return 'macos';
  if (source.includes('win')) return 'windows';
  if (source.includes('linux')) return 'linux';
  return 'unknown';
};

const normalizeHostPlatform = (value: string | null | undefined): HostPlatform => {
  if (!value) return 'unknown';
  const normalized = value.toLowerCase();
  if (normalized === 'ios' || normalized === 'android') return normalized;
  if (normalized === 'macos' || normalized === 'darwin') return 'macos';
  if (normalized === 'windows' || normalized === 'win32') return 'windows';
  if (normalized === 'linux') return 'linux';
  return 'unknown';
};

const platformCache = ref<HostPlatform>(detectBrowserPlatform());
const platformReady = ref(!isTauri());

const resolvePlatform = async (): Promise<HostPlatform> => {
  if (!isTauri()) {
    platformCache.value = detectBrowserPlatform();
    platformReady.value = true;
    return platformCache.value;
  }
  try {
    const resolved = normalizeHostPlatform(await invoke<string>('host_platform'));
    platformCache.value =
      touchTerminal || resolved === 'unknown' ? detectBrowserPlatform() : resolved;
  } catch {
    platformCache.value = detectBrowserPlatform();
  }
  platformReady.value = true;
  return platformCache.value;
};

void resolvePlatform();

export const usePlatform = () => {
  const isMac = computed(() => platformCache.value === 'macos');
  const isWindows = computed(() => platformCache.value === 'windows');
  const isLinux = computed(() => platformCache.value === 'linux');

  return {
    isMac,
    isWindows,
    isLinux,
    platform: platformCache,
    platformReady,
    resolvePlatform,
  };
};
