import { invoke, isTauri } from '@tauri-apps/api/core';
import { computed, ref } from 'vue';

export type HostPlatform = 'ios' | 'android' | 'macos' | 'windows' | 'linux' | 'ohos' | 'unknown';

declare global {
  interface Window {
    __ANYTERM_OHOS__?: 'phone' | 'tablet' | '2in1';
  }
}

const device = typeof window !== 'undefined' && window.__ANYTERM_OHOS__;
export const isOhos =
  Boolean(device) ||
  (typeof navigator !== 'undefined' &&
    /\b(?:HarmonyOS|OpenHarmony|OHOS)\b/i.test(navigator.userAgent));

// iPadOS can request a desktop user agent. A touch screen alone also matches laptops.
export const isIPad =
  typeof navigator !== 'undefined' &&
  (/iPad/i.test(navigator.userAgent) ||
    (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1));

export const isIOS =
  isIPad || (typeof navigator !== 'undefined' && /iPhone|iPod/i.test(navigator.userAgent));
export const touchTerminal = isOhos
  ? device === 'phone' || device === 'tablet'
  : isIOS || (typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent));

export const isTablet = isIPad || device === 'tablet';
// HarmonyOS PCs use keyboard and pointer input inside the same app sandbox as handhelds.
export const sandboxed = isOhos || touchTerminal;
export const supportsSshAuth = (method: string) =>
  isOhos || !touchTerminal || (method !== 'agent' && method !== 'keyFile');
export const supportsLocalShell = isOhos || !touchTerminal;
export const supportsMcp = isOhos || !touchTerminal;
export const supportsRemoteDesktop = isOhos || !touchTerminal;
export const supportsSharedFolders = ref(!sandboxed || (isOhos && device === '2in1'));
if (isOhos && isTauri()) {
  void invoke<boolean>('ohos_folders_available')
    .then(available => {
      if (typeof available === 'boolean') supportsSharedFolders.value = available;
    })
    .catch(() => {});
}

const detectBrowserPlatform = (): HostPlatform => {
  if (isOhos) return 'ohos';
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
  if (normalized === 'ohos') return 'ohos';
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
    platformCache.value = sandboxed || resolved === 'unknown' ? detectBrowserPlatform() : resolved;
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
