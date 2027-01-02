import { displayDefaults, normalizeDisplay } from '@/common/terminalDisplay';
import { defineStore } from 'pinia';
import { DEFAULT_SCROLLBACK, MAX_SCROLLBACK, type SchemeMode } from '@/common/terminalPreferences';
import {
  defaultTerminalShortcuts,
  restoreTerminalShortcuts,
  type Shortcut,
  type TerminalShortcut,
  type TerminalShortcuts,
} from '@/common/terminalShortcuts';
export type ShellSettings = {
  mode: 'auto' | 'passive' | 'off' | 'bash' | 'zsh' | 'fish' | 'pwsh';
  highlight?: boolean;
  follow: boolean;
  discover: boolean;
};
export const defaultShellSettings: ShellSettings = { mode: 'auto', follow: true, discover: true };
export const useAppStore = defineStore('app', {
  state() {
    return {
      sidebarCollapsed: false,
      terminalDisplay: { ...displayDefaults },
      terminalScrollback: DEFAULT_SCROLLBACK,
      terminalHistoryEnabled: true,
      shellSettings: {} as Record<string, ShellSettings>,
      desktopNotifications: false,
      rememberLayout: true,
      terminalSchemes: { light: 'default', dark: 'default' } as Record<SchemeMode, string>,
      terminalShortcuts: {} as Partial<TerminalShortcuts>,
      keychainsCollapsed: false,
      updateChecksEnabled: false,
      updateDiagnosticsEnabled: false,
      themeType: 0, // 0 auto, 1: dark, 2: light
      languageType: 'auto', // 0: auto, 1: zhCN, 2: enUS
      languageName: 'zhCN', // zhCN || enUS
    };
  },
  getters: {
    shortcutBindings: state => restoreTerminalShortcuts(state.terminalShortcuts),
  },
  actions: {
    setTerminalShortcut(id: TerminalShortcut, key: Shortcut | null) {
      this.terminalShortcuts = { ...this.shortcutBindings, [id]: key };
    },
    resetTerminalShortcuts() {
      this.terminalShortcuts = { ...defaultTerminalShortcuts };
    },
    setTerminalScrollback(lines: number) {
      if (Number.isInteger(lines) && lines >= 0 && lines <= MAX_SCROLLBACK) {
        this.terminalScrollback = lines;
      }
    },
    setUpdateChecksEnabled(enabled: boolean) {
      this.updateChecksEnabled = enabled;
    },
    setUpdateDiagnosticsEnabled(enabled: boolean) {
      this.updateDiagnosticsEnabled = enabled;
    },
    setThemeType(args: number) {
      this.themeType = args;
      localStorage.setItem('theme-type', String(args));
    },
    setLanguageType(args: string) {
      this.languageType = args;
      localStorage.setItem('lang', String(args));
      if (args === 'auto') {
        this.languageName = navigator.language === 'zh-CN' ? 'zhCN' : 'enUS';
      } else {
        this.languageName = args;
      }
    },
  },
  persist: {
    // 设置为 true 表示在页面刷新时，Pinia 状态仍然会被保存。
    pick: [
      'sidebarCollapsed',
      'terminalDisplay',
      'terminalScrollback',
      'terminalHistoryEnabled',
      'shellSettings',
      'rememberLayout',
      'desktopNotifications',
      'terminalSchemes',
      'terminalShortcuts',
      'keychainsCollapsed',
      'themeType',
      'languageType',
      'languageName',
      'updateChecksEnabled',
      'updateDiagnosticsEnabled',
    ],
    storage: localStorage,
    afterHydrate: ({ store }) => {
      store.$state.terminalDisplay = normalizeDisplay(store.$state.terminalDisplay);
      store.$state.terminalShortcuts = restoreTerminalShortcuts(store.$state.terminalShortcuts);
    },
  },
});
