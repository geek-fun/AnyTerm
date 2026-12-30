import { invoke, isTauri } from '@tauri-apps/api/core';
import { isOhos } from '@/composables/usePlatform';

export const copyText = (text: string) =>
  isOhos && isTauri()
    ? invoke<void>('write_terminal_clipboard', { text })
    : navigator.clipboard.writeText(text);
