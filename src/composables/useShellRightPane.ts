import { inject, provide, ref, type InjectionKey, type Ref } from 'vue';

export type ShellRightPaneConfig = {
  open: boolean;
  widthCss: string;
  gapPx: number;
  trackClass?: string;
  keychainsCollapsed?: boolean;
};

export type ShellRightPaneContext = {
  config: Ref<ShellRightPaneConfig>;
  rendered: Ref<boolean>;
  showWindowControlsInPane: Ref<boolean>;
  setConfig: (next: ShellRightPaneConfig) => void;
  resetConfig: () => void;
};

export const defaultRightPaneConfig = (): ShellRightPaneConfig => ({
  open: false,
  widthCss: '0px',
  gapPx: 0,
  trackClass: undefined,
  keychainsCollapsed: undefined,
});

const SHELL_RIGHT_PANE_KEY: InjectionKey<ShellRightPaneContext> = Symbol('shellRightPane');

export const provideShellRightPane = (showWindowControlsInPane: Ref<boolean>) => {
  const config = ref<ShellRightPaneConfig>(defaultRightPaneConfig());
  const rendered = ref(false);

  const setConfig = (next: ShellRightPaneConfig) => {
    config.value = next;
  };

  const resetConfig = () => {
    config.value = defaultRightPaneConfig();
  };

  const context: ShellRightPaneContext = {
    config,
    rendered,
    showWindowControlsInPane,
    setConfig,
    resetConfig,
  };

  provide(SHELL_RIGHT_PANE_KEY, context);
  return context;
};

export const useShellRightPane = () => inject(SHELL_RIGHT_PANE_KEY, null);
