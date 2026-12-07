import type { InjectionKey, ShallowRef } from 'vue';
import type { TerminalShortcut } from '@/common/terminalPreferences';

export type PaletteAction = {
  id: string;
  label: string;
  detail?: string;
  shortcut?: TerminalShortcut;
  run: () => unknown;
};

export const terminalPaletteActions: InjectionKey<ShallowRef<PaletteAction[]>> = Symbol();

export const beforeTerminalPaletteOpen: InjectionKey<ShallowRef<(() => void) | undefined>> =
  Symbol();
