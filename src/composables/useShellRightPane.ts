import { computed, inject, provide, ref, type InjectionKey, type Ref } from 'vue';

export type ShellRightPaneOwner = 'home' | 'terminal' | 'assistant';

export type ShellRightPaneConfig = {
  owner?: ShellRightPaneOwner;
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
  resetConfig: (owner?: ShellRightPaneOwner) => void;
};

export const defaultRightPaneConfig = (): ShellRightPaneConfig => ({
  owner: undefined,
  open: false,
  widthCss: '0px',
  gapPx: 0,
  trackClass: undefined,
  keychainsCollapsed: undefined,
});

const SHELL_RIGHT_PANE_KEY: InjectionKey<ShellRightPaneContext> = Symbol('shellRightPane');

export const provideShellRightPane = (
  showWindowControlsInPane: Ref<boolean>,
  override?: Ref<ShellRightPaneConfig | undefined>,
) => {
  const config = ref<ShellRightPaneConfig>(defaultRightPaneConfig());
  const rendered = ref(false);

  const setConfig = (next: ShellRightPaneConfig) => {
    config.value = next;
  };

  const resetConfig = (owner?: ShellRightPaneOwner) => {
    if (owner && config.value.owner !== owner) return;
    config.value = defaultRightPaneConfig();
  };

  const context: ShellRightPaneContext = {
    config: computed(() => override?.value ?? config.value),
    rendered,
    showWindowControlsInPane,
    setConfig,
    resetConfig,
  };

  provide(SHELL_RIGHT_PANE_KEY, context);
  return context;
};

export const useShellRightPane = () => inject(SHELL_RIGHT_PANE_KEY, null);
