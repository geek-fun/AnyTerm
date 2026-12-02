import { defineStore } from 'pinia';
export const useAppStore = defineStore('app', {
  state() {
    return {
      sidebarCollapsed: false,
      keychainsCollapsed: false,
      updateChecksEnabled: false,
      updateDiagnosticsEnabled: false,
      themeType: 0, // 0 auto, 1: dark, 2: light
      languageType: 'auto', // 0: auto, 1: zhCN, 2: enUS
      languageName: 'zhCN', // zhCN || enUS
    };
  },
  actions: {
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
      'keychainsCollapsed',
      'themeType',
      'languageType',
      'languageName',
      'updateChecksEnabled',
      'updateDiagnosticsEnabled',
    ],
    storage: localStorage,
  },
});
