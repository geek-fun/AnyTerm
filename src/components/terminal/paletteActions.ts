import type { InjectionKey, ShallowRef } from 'vue';

export type PaletteAction = {
  id: string;
  label: string;
  detail?: string;
  alias?: string;
  searchOnly?: boolean;
  requiresTerm?: string;
  disabled?: boolean;
  pending?: boolean;
  keepOpen?: boolean;
  run: () => unknown;
};

export const terminalPaletteActions: InjectionKey<ShallowRef<PaletteAction[]>> = Symbol();

export const beforeTerminalPaletteOpen: InjectionKey<ShallowRef<(() => void) | undefined>> =
  Symbol();
