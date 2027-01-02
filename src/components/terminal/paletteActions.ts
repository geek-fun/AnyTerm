import type { InjectionKey, ShallowRef } from 'vue';

export type PaletteAction = {
  id: string;
  label: string;
  detail?: string;
  run: () => unknown;
};

export const terminalPaletteActions: InjectionKey<ShallowRef<PaletteAction[]>> = Symbol();

export const beforeTerminalPaletteOpen: InjectionKey<ShallowRef<(() => void) | undefined>> =
  Symbol();

export const openTerminalShortcuts: InjectionKey<() => void> = Symbol();

export const openCommandPalette: InjectionKey<() => void> = Symbol();
