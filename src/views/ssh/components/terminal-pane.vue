<template>
  <div class="terminal-pane-root" @focusout="clearModifier">
    <div
      v-if="showReturnToCwd"
      class="return-cwd-bar"
      role="region"
      :aria-label="$t('sessions.returnToCwd', { cwd: restoredCwd })"
    >
      <span class="truncate">{{ $t('sessions.returnToCwd', { cwd: restoredCwd }) }}</span>
      <div class="flex items-center gap-1 shrink-0">
        <Button type="button" size="sm" variant="outline" @click="returnToSavedCwd">
          {{ $t('sessions.returnToCwd', { cwd: restoredCwd }) }}
        </Button>
        <Button type="button" size="sm" variant="ghost" @click="dismissReturnCwd">
          {{ $t('common.close') }}
        </Button>
      </div>
    </div>
    <div
      ref="container"
      class="terminal-container"
      data-terminal-input
      :style="{ backgroundColor: theme.background }"
      @contextmenu="handleContextMenu"
      @click="focusDraft"
      @focusin="emit('focus')"
      @pointerdown.capture="handlePointerDown"
      @paste.capture.stop.prevent="pasteFromMenu"
      @copy.capture.stop.prevent="copyFromMenu"
    >
      <div ref="mountPoint" class="h-full w-full"></div>
    </div>
    <Teleport :to="keySlot ?? 'body'" :disabled="!keySlot" defer>
      <div
        v-show="commandMode || touchTerminal"
        class="input-bar"
        :class="{ 'input-bar--live': !commandMode }"
      >
        <Button
          v-if="touchTerminal"
          class="mode-switch"
          type="button"
          size="sm"
          variant="outline"
          :disabled="!canSwitchMode"
          :aria-label="$t(commandMode ? 'terminalInput.terminal' : 'terminalInput.command')"
          :title="$t(commandMode ? 'terminalInput.terminal' : 'terminalInput.command')"
          @pointerdown.prevent
          @click="toggleMode"
        >
          <component
            :is="commandMode ? TerminalIcon : TextCursorInput"
            :size="18"
            aria-hidden="true"
          />
          <span>{{ $t(commandMode ? 'terminalInput.terminal' : 'terminalInput.command') }}</span>
        </Button>
        <CommandInput
          v-show="commandMode"
          ref="editor"
          :target="draftTarget"
          :touch="touchTerminal"
          :connected="connected"
          :active="active && focused && commandMode"
          :can-run="canRun"
          :bracketed="bracketed"
          :history="app.terminalHistoryEnabled && !store.activeTab?.broadcast ? history : []"
          :write="writeDraft"
          @focus="emit('focus')"
          @inserted="setMode(false)"
        />
        <div
          v-if="touchTerminal && !commandMode"
          role="group"
          class="terminal-keys"
          :aria-label="$t('terminalInput.keys')"
        >
          <Button
            v-for="key in keys"
            :key="key"
            type="button"
            size="sm"
            variant="secondary"
            :aria-pressed="
              key === 'Ctrl' || key === 'Alt' ? modifier === key.toLowerCase() : undefined
            "
            :aria-label="keyLabels[key] || key"
            :disabled="!connected && !(transferProtocol && key === 'Ctrl+C')"
            @pointerdown.prevent
            @click="press(key)"
            >{{ key }}</Button
          >
          <Button
            v-if="bracketed"
            type="button"
            variant="secondary"
            size="sm"
            :aria-label="$t('terminalDisplay.newline')"
            :title="$t('terminalDisplay.newline')"
            :disabled="!connected"
            @pointerdown.prevent
            @click="press('newline')"
            >⇧↵</Button
          >
        </div>
      </div>
    </Teleport>
    <Button
      v-if="!commandMode && completion && focused && active"
      type="button"
      size="sm"
      variant="secondary"
      class="history-completion"
      :aria-label="
        $t('continuity.insertSuffix', { suffix: completion, shortcut: completionShortcut })
      "
      :title="$t('continuity.complete', { shortcut: completionShortcut })"
      @pointerdown.prevent
      @click="acceptCompletion"
    >
      <code class="truncate">{{ completion }}</code><kbd>{{ completionShortcut }}</kbd>
    </Button>
    <div
      v-if="contextMenu"
      class="terminal-context-menu"
      role="menu"
      :style="{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
      @keydown.esc.stop.prevent="closeContextMenu"
    >
      <button
        type="button"
        role="menuitem"
        class="terminal-context-item ui-pressable"
        @click="copyFromContextMenu"
      >
        {{ $t('assistant.copy') }}
      </button>
      <button
        type="button"
        role="menuitem"
        class="terminal-context-item ui-pressable"
        @click="askAiAboutSelection"
      >
        {{ $t('assistant.askAboutSelection') }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { useOnline } from '@vueuse/core';
import { Terminal } from '@xterm/xterm';
import { SearchAddon } from '@xterm/addon-search';
import { toast } from 'vue-sonner';
import { UnicodeGraphemesAddon } from '@xterm/addon-unicode-graphemes';
import { terminalOptions, defaultAnsi } from '@/common/terminalDisplay';
import { FitAddon } from '@xterm/addon-fit';
import { Terminal as TerminalIcon, TextCursorInput } from 'lucide-vue-next';
import { useVaultStore } from '@/store/vaultStore';
import { isTablet, touchTerminal } from '@/composables/usePlatform';
import { commandHighlight } from './command-highlight';
import CommandInput from './command-input.vue';
import { bindTouchSelection } from './touch-selection';
import { bindTouchKeyboard } from './touch-keyboard';
import {
  draftPayload,
  modifiedText,
  terminalKey,
  type TerminalKey,
  type Modifier,
} from './terminal-input';
import '@xterm/xterm/css/xterm.css';
import { useLang } from '@/lang';
import { sftpError } from '@/common/sftp';
import { terminalTransfers } from '@/common/terminal-transfer';
import { cancelled, decode, encode } from '@/common/terminal-transfer/io';
import {
  useAppStore,
  useSessionStore,
  defaultShellSettings,
  type Multiplexer,
  useConnectionStore,
} from '@/store';
import { Button } from '@/components/ui/button';
import { completionShortcut } from '@/common/terminalShortcuts';
import { integrateShell, historyCompletion } from './shell-integration';
import { evaluateShellTargetContext } from '@/common/hosts';
import { notifyCompletion } from '@/common/terminalJobs';
import { importedSchemes, terminalSchemeOptions } from '@/common/terminalPreferences';
import {
  bracketedPaste,
  broadcastableInput,
  captureCommands,
  insertableCommand,
} from './command-capture';
import type { TerminalSession } from '@/store';
import { createSshAuthentication, sshErrorText } from '@/common';

const props = defineProps<{
  session: TerminalSession;
  keyTarget?: string;
  target: string;
  active: boolean;
  focused: boolean;
}>();
const emit = defineEmits<{
  focus: [];
  paste: [text: string];
  broadcast: [data: string];
  askAi: [text: string];
  openFile: [path: string];
}>();
const { t, te } = useLang();
const store = useSessionStore();
const app = useAppStore();
const vault = useVaultStore();
const container = ref<HTMLElement>();
const mountPoint = ref<HTMLElement>();
const editor = ref<InstanceType<typeof CommandInput>>();
const commandMode = ref(touchTerminal && !isTablet);
const keySlot = computed(() => (commandMode.value ? undefined : props.keyTarget));
const draftTarget = computed(() => {
  const session = props.session;
  if (session.kind === 'local') return props.target;
  const user = session.username || session.connection.username;
  return [props.target, (user ? user + '@' : '') + session.connection.host].join(' · ');
});
const canRun = ref(false);
const bracketed = ref(false);
let disposeSelection: (() => void) | undefined;
let keyboard: ReturnType<typeof bindTouchKeyboard> | undefined;
const modifier = ref<Modifier>();
const clearModifier = () => (modifier.value = undefined);
const keys: (TerminalKey | 'Ctrl' | 'Alt')[] = [
  'Esc',
  'Tab',
  'Ctrl',
  'Alt',
  'Ctrl+C',
  '←',
  '↑',
  '↓',
  '→',
];
const keyLabels = computed<Record<string, string>>(() => ({
  '←': t('terminalInput.left'),
  '↑': t('terminalInput.up'),
  '↓': t('terminalInput.down'),
  '→': t('terminalInput.right'),
}));
const sessionId = props.session.id;
const local = props.session.kind === 'local';
const backend = local ? 'local' : 'ssh';
let disposed = false;
let opened = false;
let started = false;
let disconnected = false;
let unlisten: UnlistenFn | undefined;
let unlistenRecording: UnlistenFn | undefined;
let observer: ResizeObserver | undefined;
let fitTimeout: ReturnType<typeof setTimeout> | undefined;
let themeObserver: MutationObserver | undefined;
let queue: Promise<unknown> = Promise.resolve();
let connectRequest: Promise<unknown> | undefined;
let authentication: ReturnType<typeof createSshAuthentication> | undefined;

const terminalTheme = () => {
  const root = document.documentElement;
  const mode = root.classList.contains('dark') ? 'dark' : 'light';
  const scheme = terminalSchemeOptions(mode).find(entry => entry.id === app.terminalSchemes[mode]);
  const style = getComputedStyle(root);
  const readToken = (name: string) => `hsl(${style.getPropertyValue(name).trim()})`;
  const foreground = readToken('--terminal-foreground');
  return {
    foreground,
    cursor: foreground,
    background: readToken('--terminal-background'),
    selectionBackground: readToken('--terminal-selection'),
    ...defaultAnsi,
    ...scheme?.colors,
    ...(scheme && { cursor: scheme.colors.cursor ?? scheme.colors.foreground }),
  };
};
const theme = shallowRef(terminalTheme());
const cursorMotion = matchMedia('(prefers-reduced-motion: no-preference)');
const terminal = new Terminal({
  cursorBlink: cursorMotion.matches,
  ...terminalOptions(app.terminalDisplay),
  theme: theme.value,
  scrollback: app.terminalScrollback,
  allowProposedApi: true,
});
// Width changes apply to new panes only. Changing cell geometry in a populated
// buffer would invalidate cursor positions, markers and wrapped lines.
terminal.loadAddon(new UnicodeGraphemesAddon());
terminal.unicode.activeVersion = app.terminalDisplay.width;
const updateCursorMotion = () => (terminal.options.cursorBlink = cursorMotion.matches);
const fitAddon = new FitAddon();
terminal.loadAddon(fitAddon);
const searchAddon = new SearchAddon();
terminal.loadAddon(searchAddon);
const searchResults = ref({ resultIndex: -1, resultCount: 0 });
searchAddon.onDidChangeResults(results => {
  searchResults.value = results;
});
const search = (query: string, previous: boolean, incremental: boolean) => {
  if (!query) {
    searchAddon.clearDecorations();
    terminal.clearSelection();
    searchResults.value = { resultIndex: -1, resultCount: 0 };
    return;
  }
  const options = {
    incremental,
    decorations: {
      matchBackground: '#a9773860',
      matchOverviewRuler: '#bc8a4b',
      activeMatchBackground: '#edb74c99',
      activeMatchBorder: '#d58a19',
      activeMatchColorOverviewRuler: '#d58a19',
    },
  };
  const found = previous
    ? searchAddon.findPrevious(query, options)
    : searchAddon.findNext(query, options);
  if (!found) searchResults.value = { resultIndex: -1, resultCount: 0 };
};

const hostId = props.session.kind === 'ssh' ? (props.session.connection.id ?? '') : '';
const restoredCwd = ref(
  props.session.kind === 'ssh' && props.session.restoreKind === 'fresh'
    ? (props.session.lastVerifiedCwd ?? '')
    : '',
);
const showReturnToCwd = computed(
  () =>
    props.session.kind === 'ssh' &&
    props.session.status === 'connected' &&
    Boolean(restoredCwd.value),
);
const dismissReturnCwd = () => {
  restoredCwd.value = '';
};
const returnToSavedCwd = () => {
  const dir = restoredCwd.value;
  if (!dir || !canPaste()) return;
  const escaped = `'${dir.replace(/'/g, "'\\''")}'`;
  if (pasteIntoPane(`cd -- ${escaped}`)) restoredCwd.value = '';
};
const settings = computed(() => app.shellSettings[hostId] ?? defaultShellSettings);
const enabled = () => !local && settings.value.mode !== 'off' && !disposed && !disconnected;
const hosts = useConnectionStore();
const tmux = ref<Multiplexer[]>([]);
const discovering = ref(false);
const discoveryError = ref('');
const attach = (target: Multiplexer) => {
  if (props.session.kind !== 'ssh' || disposed || props.session.status !== 'connected')
    return false;
  if (store.openTab({ kind: 'ssh', connection: { ...props.session.connection }, tmux: target }))
    return true;
  discoveryError.value = t('sessions.limit');
  return false;
};
const discover = async (create = false) => {
  if (discovering.value || !hostId || props.session.status !== 'connected') return;
  if (create && !store.canOpenTerminal) {
    discoveryError.value = t('sessions.limit');
    return;
  }
  discovering.value = true;
  discoveryError.value = '';
  try {
    const found = await invoke<Multiplexer[]>('ssh_tmux_sessions', { sessionId, create });
    if (disposed || disconnected) return;
    if (create && found?.length) {
      tmux.value = [found[0], ...tmux.value];
      attach(found[0]);
    } else {
      tmux.value = found ?? [];
      store.refreshMultiplexer(sessionId, tmux.value);
    }
  } catch {
    discoveryError.value = t('continuity.noTmux');
  } finally {
    discovering.value = false;
  }
};
let focusedAtPointerDown = false;
// Custom webview schemes do not always expose randomUUID.
const identityNonce = Array.from(crypto.getRandomValues(new Uint8Array(16)), byte =>
  byte.toString(16).padStart(2, '0'),
).join('');
const shell = integrateShell(
  terminal,
  enabled,
  () => capture.check(),
  block => {
    if ((block.duration ?? 0) >= 10000 && !disconnected && block.exit !== undefined)
      notifyCompletion(t('continuity.finished'), t('continuity.exit', { code: block.exit }));
  },
  path => {
    if (focusedAtPointerDown && canPaste()) emit('openFile', path);
  },
  identityNonce,
);
const updateInput = () => {
  bracketed.value = terminal.modes.bracketedPasteMode;
  canRun.value = enabled() && shell.canRun();
};
terminal.onWriteParsed(updateInput);
terminal.buffer.onBufferChange(() => {
  shell.markInput();
  capture.clear();
  highlight.clear();
  completion.value = '';
  updateInput();
});
const history = shallowRef<string[]>([]);
const completion = ref('');
let dismissed = '';
const highlight = commandHighlight(terminal);
const suggest = () => {
  const prefix = capture.prefix();
  const atPrompt =
    terminal.buffer.active.type === 'normal' &&
    enabled() &&
    shell.prompt.value &&
    !commandMode.value &&
    !store.activeTab?.broadcast;
  if (atPrompt && settings.value.highlight) highlight.draw(prefix, theme.value);
  else highlight.clear();
  if (prefix !== dismissed) dismissed = '';
  completion.value =
    atPrompt && app.terminalHistoryEnabled && prefix !== dismissed
      ? historyCompletion(prefix, history.value)
      : '';
};
let revision = 0;
const refreshHistory = async () => {
  const request = ++revision;
  if (!hostId || !enabled() || !app.terminalHistoryEnabled) {
    history.value = [];
    return;
  }
  const all = await invoke<{ hostId?: string; command: string }[]>('list_terminal_history').catch(
    () => [],
  );
  if (request === revision && !disposed) {
    history.value = (all ?? [])
      .filter(entry => entry.hostId === hostId)
      .map(entry => entry.command);
    suggest();
  }
};
watch(
  [() => store.activeTab?.broadcast, () => settings.value.highlight, commandMode, theme],
  suggest,
);
const acceptCompletion = () => {
  suggest();
  if (!completion.value || !canPaste()) return;
  pasteIntoPane(completion.value);
  completion.value = '';
};
// A bare CR can submit a prompt or approve a dialog. Insert one bracketed line
// break only when the focused application negotiated paste, even in broadcast mode.
const insertNewline = () => {
  if (!canPaste() || commandMode.value || !terminal.modes.bracketedPasteMode) return;
  clearModifier();
  terminal.focus();
  send('\x1b[200~\n\x1b[201~', false);
};
terminal.attachCustomKeyEventHandler(event => {
  if (
    event.key === 'Enter' &&
    event.shiftKey &&
    !event.altKey &&
    !event.ctrlKey &&
    !event.metaKey &&
    !event.isComposing &&
    terminal.modes.bracketedPasteMode
  ) {
    event.preventDefault();
    if (event.type === 'keydown' && !event.repeat) insertNewline();
    return false;
  }
  if (commandMode.value) return false;
  if (!completion.value || event.type !== 'keydown' || event.isComposing) return true;
  if (
    event.key === 'ArrowRight' &&
    event.altKey &&
    !event.ctrlKey &&
    !event.metaKey &&
    !event.shiftKey
  ) {
    event.preventDefault();
    acceptCompletion();
    return false;
  }
  if (event.key === 'Escape') {
    dismissed = capture.prefix();
    completion.value = '';
    return false;
  }
  return true;
});
let historyError = false;
const capture = captureCommands(terminal, command => {
  shell.submitted(command);
  shell.observeCommand(command);
  if (!app.terminalHistoryEnabled || props.session.kind !== 'ssh') return;
  const connectionId = props.session.connection.id;
  if (!connectionId) return;
  void invoke('remember_terminal_command', { connectionId, command })
    .then(refreshHistory)
    .catch(() => {
      if (disposed || historyError) return;
      historyError = true;
      toast.error(t('terminalExperience.historyFailed'));
    });
});
watch(
  [shell.cwd, shell.hostHint, shell.userHint, shell.uncertain, shell.hopTarget],
  ([cwd, hostHint, userHint, uncertain, hopTarget]) => {
    if (props.session.kind !== 'ssh') return;
    const expectedHost = props.session.connection.host;
    const expectedUser = props.session.username || props.session.connection.username;
    const match = evaluateShellTargetContext(expectedHost, expectedUser, hostHint, userHint);
    store.updateShellHint(sessionId, {
      host: hostHint || hopTarget,
      uncertain,
      user: userHint,
      cwd: !uncertain && match.state !== 'mismatch' ? cwd : '',
    });
  },
  { flush: 'post' },
);
watch([() => app.terminalHistoryEnabled, () => settings.value.mode], () => {
  capture.clear();
  completion.value = '';
  highlight.clear();
  if (!enabled()) shell.reset();
  updateInput();
  void refreshHistory();
});

const recordingPath = ref('');
const recordingPending = ref(false);
const recordingError = ref('');
const toggleRecording = async () => {
  if (recordingPending.value || props.session.status !== 'connected') return;
  recordingPending.value = true;
  recordingError.value = '';
  try {
    if (recordingPath.value) {
      await invoke('stop_terminal_recording', { sessionId });
      recordingPath.value = '';
    } else {
      const path = await invoke<string | null>('start_terminal_recording', { sessionId });
      if (!disposed && !disconnected && path && !recordingError.value) {
        recordingPath.value = path;
        if (props.focused) focusInput();
      }
    }
  } catch {
    if (!disposed && !disconnected) {
      recordingPath.value = '';
      recordingError.value = 'terminalExperience.recordingFailed';
    }
  } finally {
    recordingPending.value = false;
  }
};
const enqueue = (
  command: string,
  args: Record<string, string | number | boolean>,
  beforeWrite?: () => void,
) => {
  if (props.session.status !== 'connected') return Promise.resolve();
  const request = queue.then(async () => {
    beforeWrite?.();
    if (!disposed && !disconnected) await invoke(command, { sessionId, ...args });
  });
  queue = request.catch(error => {
    // The webview can miss ssh-closed while the OS has suspended it.
    const message = error instanceof Error ? error.message : String(error);
    if (!local && /^(SSH_SESSION_NOT_FOUND|SSH_WRITE_FAILED|SSH_RESIZE_FAILED)(:|$)/.test(message))
      handleClose();
  });
  return request;
};
let inputGeneration = 0;
watch(
  () => vault.workspaceLocked,
  locked => {
    if (!locked) return;
    inputGeneration++;
    capture.clear();
  },
  { flush: 'sync' },
);
const enqueueInput = (data: string, binary = false, beforeWrite?: () => void) => {
  // An unlock must not release keys queued behind an earlier, still pending write.
  const generation = inputGeneration;
  if (vault.workspaceLocked) return Promise.reject(new Error('INPUT_UNAVAILABLE'));
  return enqueue(`${backend}_write`, binary ? { data, binary } : { data }, () => {
    if (vault.workspaceLocked || generation !== inputGeneration) throw new Error('INPUT_CHANGED');
    beforeWrite?.();
  });
};
const transferProtocol = ref('');
const transferNotice = ref('');
const connected = computed(() => props.session.status === 'connected' && !transferProtocol.value);
const canSwitchMode = computed(
  () => connected.value && !editor.value?.pending && !editor.value?.composing,
);
const focusDraft = () => {
  if (commandMode.value && !terminal.hasSelection()) editor.value?.focus();
};
const focusInput = () => {
  if (!opened || !props.active || disposed) return;
  if (commandMode.value) editor.value?.focus();
  else terminal.focus();
};
const syncMode = () => {
  // disableStdin also suppresses protocol replies, including cursor reports.
  if (terminal.textarea) {
    terminal.textarea.readOnly = commandMode.value;
    terminal.textarea.tabIndex = commandMode.value ? -1 : 0;
  }
  clearModifier();
  keyboard?.reset();
  updateInput();
};
const setMode = (command: boolean) => {
  commandMode.value = command;
  syncMode();
  if (props.active && props.focused) void nextTick(focusInput);
};
const toggleMode = () => {
  if (!canSwitchMode.value) return;
  emit('focus');
  setMode(!commandMode.value);
};
const sendText = (text: string) => {
  const data = modifiedText(text, modifier.value);
  clearModifier();
  terminal.input(data, true);
};
const press = async (key: TerminalKey | 'Ctrl' | 'Alt' | 'newline') => {
  // A tap on a split's key strip never reaches the terminal's pointer handler.
  if (!props.focused && props.active && !vault.workspaceLocked) {
    emit('focus');
    await nextTick();
  }
  if (disposed || vault.workspaceLocked || !props.focused || !props.active || commandMode.value)
    return;
  if (key === 'newline') return insertNewline();
  terminal.focus();
  if (key === 'Ctrl' || key === 'Alt') {
    const next = key === 'Ctrl' ? 'ctrl' : 'alt';
    modifier.value = modifier.value === next ? undefined : next;
    return;
  }
  const data = terminalKey(key, terminal.modes.applicationCursorKeysMode, modifier.value);
  clearModifier();
  terminal.input(data, true);
};
watch(
  () => props.focused && props.active && connected.value,
  available => {
    if (!available) {
      keyboard?.reset();
      clearModifier();
    }
  },
);
const transfers = local
  ? undefined
  : terminalTransfers(sessionId, {
      write: data => enqueue('ssh_write', { data: encode(data), binary: true }),
      display: data => {
        if (!disposed)
          terminal.write(data, () => {
            capture.check();
            suggest();
          });
      },
      maskOutput: active => enqueue('ssh_transfer_mode', { active }),
      status: (protocol, result) => {
        transferProtocol.value = result === undefined ? protocol : '';
        if (result === undefined) {
          transferNotice.value = '';
          capture.clear();
        } else {
          transferNotice.value =
            result === true
              ? t('files.terminalComplete', { protocol })
              : result instanceof Error && result.message === cancelled
                ? t('files.terminalCancelled')
                : sftpError(result instanceof Error ? result.message : result, key =>
                    te(key) ? t(key) : key,
                  );
        }
      },
    });
let exited = false;
let connectedAt = 0;
const retryPending = ref(false);
const online = touchTerminal ? useOnline() : undefined;
const canRetry = computed(
  () => retryPending.value && !vault.workspaceLocked && online?.value !== false,
);
watch(canRetry, (ready, _, onCleanup) => {
  if (!ready) return;
  // A background or offline transition postpones the one allowed reattachment.
  const timer = setTimeout(() => {
    if (!canRetry.value || disposed || exited || props.session.status !== 'disconnected') return;
    retryPending.value = false;
    const host = hosts.connections.find(h => h.id === hostId);
    if (host && props.session.kind === 'ssh') store.reconnect(sessionId, host, 'retry');
  }, 2000);
  onCleanup(() => clearTimeout(timer));
});
let unlistenExit: UnlistenFn | undefined;
const handleClose = () => {
  if (disposed || disconnected) return;
  disconnected = true;
  transfers?.stop();
  store.update(sessionId, 'disconnected');
  completion.value = '';
  shell.finish();
  if (
    props.session.kind === 'ssh' &&
    props.session.tmux &&
    (!props.session.retried || Date.now() - connectedAt > 30000)
  ) {
    retryPending.value = true;
  }
  recordingPath.value = '';
  capture.clear();
  terminal.writeln(
    `\r\n\x1b[90m${t(local ? 'localTerminal.closed' : 'ssh.connectionClosed')}\x1b[0m`,
  );
  if (!local)
    void Promise.resolve(connectRequest)
      .catch(() => {})
      .then(disconnect);
};
const startupOutput: (string | null)[] = [];
const lastOutputAt = ref(0);
const showOutput = (output: string | null) => {
  if (disposed) return;
  if (output) lastOutputAt.value = Date.now();
  if (output === null) {
    handleClose();
  } else if (local) {
    terminal.write(decode(output));
  } else {
    transfers?.output(decode(output));
  }
};

const channel = new Channel<string | null>();
channel.onmessage = output => {
  if (disposed) return;
  // ConPTY can ask for the cursor position before the open result reaches xterm.
  // Render its output once terminal input and automatic replies can go back to the PTY.
  if (local && props.session.status === 'connecting') startupOutput.push(output);
  else showOutput(output);
};

const trackInput = (data: string, recordInput = true) => {
  if (local || !broadcastableInput(data)) return;
  shell.markInput();
  canRun.value = false;
  if (app.terminalHistoryEnabled || enabled()) {
    highlight.clear();
    // A CLI may echo its own prompts in the normal buffer. Do not save those
    // replies as shell commands, even if their text appears verbatim.
    if (shell.commandRunning()) capture.clear();
    else capture.input(data, recordInput);
    completion.value = '';
  }
};
const send = (data: string, recordInput = true) => {
  if (vault.workspaceLocked || props.session.status !== 'connected' || transfers?.busy()) return;
  trackInput(data, recordInput);
  void enqueueInput(data).catch(() => {});
};

const writeDraft = async (draft: string, run: boolean) => {
  const payload = draftPayload(draft, terminal.modes.bracketedPasteMode);
  if (!payload || !canPaste()) throw new Error('INPUT_UNAVAILABLE');
  // Check again at the head of the PTY queue. Send the paste and Return atomically,
  // without feeding a targeted draft back through onData or split broadcast.
  await enqueueInput(payload + (run ? '\r' : ''), false, () => {
    if (
      !canPaste() ||
      !commandMode.value ||
      (run && (!enabled() || !shell.canRun())) ||
      payload !== draftPayload(draft, terminal.modes.bracketedPasteMode)
    )
      throw new Error('INPUT_CHANGED');
    trackInput(payload);
    if (run) trackInput('\r');
  });
};

let targetedPaste = false;
const pasteIntoPane = (command: string) => {
  if (commandMode.value) return editor.value?.insert(command) ?? false;
  targetedPaste = true;
  try {
    terminal.paste(command);
  } finally {
    targetedPaste = false;
  }
  focusInput();
  return true;
};

const selection = () => terminal.getSelection();
const contextMenu = ref<{ x: number; y: number; text: string } | null>(null);

const closeContextMenu = () => {
  contextMenu.value = null;
  focusInput();
};

const handlePointerDown = () => {
  focusedAtPointerDown = props.focused;
  contextMenu.value = null;
  emit('focus');
};

const handleContextMenu = (event: MouseEvent) => {
  if (touchTerminal || selection()) event.preventDefault();
  showSelection(event);
};
const showSelection = (event: Pick<MouseEvent, 'clientX' | 'clientY'>) => {
  const selected = selection();
  if (!selected) {
    contextMenu.value = null;
    return;
  }
  const rect = container.value?.getBoundingClientRect();
  const x = Math.max(8, Math.min(event.clientX - (rect?.left ?? 0), (rect?.width ?? 240) - 180));
  const y = Math.max(8, Math.min(event.clientY - (rect?.top ?? 0), (rect?.height ?? 160) - 80));
  contextMenu.value = { x, y, text: selected };
};

const copyFromContextMenu = async () => {
  const text = contextMenu.value?.text ?? '';
  closeContextMenu();
  if (!text) return;
  try {
    if (isTauri()) await invoke('write_terminal_clipboard', { text });
    else await navigator.clipboard.writeText(text);
  } catch {
    // Ignore clipboard rejection.
  }
};

const askAiAboutSelection = () => {
  const text = contextMenu.value?.text ?? '';
  contextMenu.value = null;
  if (text) emit('askAi', text);
};

const pasteFromMenu = (event: ClipboardEvent) => {
  const text = event.clipboardData?.getData('text/plain');
  if (text) emit('paste', text);
};
const copyFromMenu = (event: ClipboardEvent) => {
  const text = selection();
  if (text) event.clipboardData?.setData('text/plain', text);
};
const canPaste = () =>
  !vault.workspaceLocked &&
  props.active &&
  props.focused &&
  !disposed &&
  !disconnected &&
  props.session.status === 'connected' &&
  !transfers?.busy();
const pasteClipboard = (text: string) => {
  if (canPaste()) pasteIntoPane(text);
};

terminal.onData(data => {
  if (
    (vault.workspaceLocked || commandMode.value || !props.active || !props.focused) &&
    broadcastableInput(data)
  )
    return;
  if (transfers?.busy()) {
    if (data === '\x03') transfers.stop();
    return;
  }
  send(data);
  if (!commandMode.value && !targetedPaste && props.focused && broadcastableInput(data))
    emit('broadcast', data);
});

const receiveBroadcast = (data: string) => {
  // Bracketed paste framing is negotiated independently on each PTY.
  const paste = bracketedPaste(data);
  if (!terminal.modes.bracketedPasteMode) {
    send(paste ?? data, false);
  } else if (paste === undefined && data.length > 1 && /[\r\n]/.test(data)) {
    send(`\x1b[200~${data}\x1b[201~`, false);
  } else {
    send(data, false);
  }
};
terminal.onBinary(data => {
  if (!transfers?.busy()) void enqueueInput(btoa(data), true).catch(() => {});
});
terminal.onResize(({ cols, rows }) => {
  void enqueue(`${backend}_resize`, { cols, rows }).catch(() => {});
});

const fit = (focus = false) => {
  if (disposed || !opened || !props.active) return;
  if (focus) focusInput();
  if (!container.value?.clientWidth || !container.value.clientHeight) return;
  const size = fitAddon.proposeDimensions();
  if (!size || size.cols < 2 || size.rows < 1) return;
  fitAddon.fit();
};

// A newly revealed pane can still have a paused xterm renderer. Resizing it
// before its first visible paint can move the live viewport into scrollback.
const scheduleFit = () => {
  clearTimeout(fitTimeout);
  fitTimeout = setTimeout(fit, 64);
};

watch(
  [() => props.active, () => props.focused],
  async ([active], [wasActive]) => {
    if (!active) return;
    await nextTick();
    if (!props.active || !opened) return;
    if (!wasActive) scheduleFit();
    if (props.focused) focusInput();
  },
  { flush: 'post' },
);
onActivated(() => nextTick(() => fit(props.focused)));

watch(
  () => terminalOptions(app.terminalDisplay),
  options => {
    terminal.options = options;
    if (opened) void nextTick(() => fit());
  },
);

const updateTheme = () => {
  theme.value = terminalTheme();
  terminal.options.theme = theme.value;
};
watch([() => app.terminalSchemes, importedSchemes], updateTheme, { deep: true });
watch(
  () => app.terminalScrollback,
  lines => {
    terminal.options.scrollback = lines;
  },
);

// A remote exit, the connection reply and unmount can all request the same cleanup.
let disconnectRequest: Promise<void> | undefined;
const disconnect = () =>
  (disconnectRequest ??= invoke<void>(`${backend}_disconnect`, { sessionId }).catch(() => {}));
const releaseChannel = () => {
  (channel as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();
};

const flushWaiters = new Set<() => void>();
const flushPendingOutput = () => {
  if (disposed) return Promise.resolve();
  return new Promise<void>(resolve => {
    const finish = () => {
      flushWaiters.delete(finish);
      resolve();
    };
    flushWaiters.add(finish);
    terminal.write('', finish);
  });
};

const insertSuggestion = async (command: string) => {
  const connectionId = props.session.kind === 'ssh' ? props.session.connection.id : 'local';
  const drafting = commandMode.value;
  if (!connectionId || !canPaste()) throw new Error('SSH_SESSION_NOT_FOUND');
  if (!drafting && props.session.kind === 'ssh') await flushPendingOutput();
  if (!canPaste() || drafting !== commandMode.value) throw new Error('SSH_SESSION_NOT_FOUND');
  if (!drafting && props.session.kind === 'ssh' && !terminal.modes.bracketedPasteMode)
    throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  await invoke('validate_assistant_suggestion', { connectionId, sessionId, command });
  if (!canPaste() || drafting !== commandMode.value) throw new Error('SSH_SESSION_NOT_FOUND');
  if (!drafting && props.session.kind === 'ssh' && !terminal.modes.bracketedPasteMode)
    throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  if (!pasteIntoPane(command)) throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
};

const insertCommand = (command: string) => {
  return canPaste() && insertableCommand(command) && pasteIntoPane(command);
};

defineExpose({
  lastOutputAt,
  sessionId,
  cwd: shell.cwd,
  hostHint: shell.hostHint,
  userHint: shell.userHint,
  elevated: shell.elevated,
  uncertain: shell.uncertain,
  hopTarget: shell.hopTarget,
  displayDirectory: shell.displayDirectory,
  blocks: shell.blocks,
  tmux,
  discover,
  discovering,
  discoveryError,
  attach,
  insertSuggestion,
  insertCommand,
  selection,
  canPaste,
  flushPendingOutput,
  pasteClipboard,
  receiveBroadcast,
  search,
  searchResults,
  focus: focusInput,
  commandMode,
  canSwitchMode,
  toggleMode,
  toggleRecording,
  recordingPath,
  recordingPending,
  recordingError,
  transferProtocol,
  transferNotice,
  startTransfer: transfers?.start,
  stopTransfer: () => transfers?.stop(),
});

onUnmounted(() => {
  disposed = true;
  for (const finish of Array.from(flushWaiters)) finish();
  disposeSelection?.();
  keyboard?.dispose();
  window.removeEventListener('blur', clearModifier);
  highlight.clear();
  shell.dispose();
  unlistenExit?.();
  window.removeEventListener('terminal-history-cleared', refreshHistory);
  transfers?.dispose();
  authentication?.cancel();
  cursorMotion.removeEventListener('change', updateCursorMotion);
  observer?.disconnect();
  clearTimeout(fitTimeout);
  themeObserver?.disconnect();
  unlisten?.();
  unlistenRecording?.();
  capture.clear();
  // xterm queues a viewport measurement on open and needs the renderer until it runs.
  setTimeout(() => terminal.dispose());
  if (started) {
    void Promise.resolve(connectRequest)
      .catch(() => {})
      .then(disconnect)
      .finally(releaseChannel);
  } else {
    releaseChannel();
  }
});

onMounted(async () => {
  if (!container.value || !mountPoint.value) return;
  // FitAddon measures its parent as the cell area, excluding our surrounding inset.
  terminal.open(mountPoint.value);
  if (touchTerminal && terminal.textarea) {
    disposeSelection = bindTouchSelection(container.value, terminal, showSelection);
    keyboard = bindTouchKeyboard(
      container.value,
      terminal.textarea,
      () => !commandMode.value && canPaste(),
      sendText,
    );
    window.addEventListener('blur', clearModifier);
  }
  syncMode();
  cursorMotion.addEventListener('change', updateCursorMotion);
  opened = true;
  // The parent may still be revealing the terminal workspace after a Files tab.
  await nextTick();
  if (disposed || !container.value) return;
  fit(props.focused);
  observer = new ResizeObserver(scheduleFit);
  observer.observe(container.value);
  themeObserver = new MutationObserver(updateTheme);
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

  try {
    if (!isTauri()) throw new Error('DESKTOP_REQUIRED');
    if (!local) {
      unlistenExit = await listen<string>('ssh-shell-exited', event => {
        if (event.payload === sessionId) exited = true;
      });
      if (disposed) {
        unlistenExit();
        return;
      }
      unlisten = await listen<string>('ssh-closed', event => {
        if (event.payload === sessionId) handleClose();
      });
      if (disposed) {
        unlisten();
        return;
      }
    }

    unlistenRecording = await listen<string>('terminal-recording-error', event => {
      if (event.payload !== sessionId || disposed) return;
      recordingPath.value = '';
      recordingError.value = 'terminalExperience.recordingFailed';
    });
    if (disposed) {
      unlistenRecording();
      return;
    }
    listenersReady.value = true;
  } catch (error) {
    reportOpenError(error);
  }
});

const reportOpenError = (error: unknown) => {
  if (disposed) return;
  startupOutput.length = 0;
  const detail = !isTauri()
    ? t(local ? 'localTerminal.desktopRequired' : 'sessions.desktopRequired')
    : local
      ? t(
          String(error) === 'LOCAL_SHELL_NOT_FOUND'
            ? 'localTerminal.shellMissing'
            : 'localTerminal.openFailed',
        )
      : String(error).startsWith('TMUX_')
        ? t('continuity.gone')
        : sshErrorText(error, (key, values) => t(key, values ?? {}));
  store.update(sessionId, 'error', { error: detail });
  terminal.writeln(`\r\n\x1b[31m${detail}\x1b[0m`);
};

// Restoring a layout mounts panes even when their saved credentials are still locked.
const listenersReady = ref(false);
const readyToOpen = computed(() => listenersReady.value && !vault.workspaceLocked);
const openSession = async () => {
  if (!readyToOpen.value || disposed) return;
  try {
    fit();
    const dimensions = { sessionId, cols: terminal.cols, rows: terminal.rows };
    let connect: Promise<string | undefined>;
    if (props.session.kind === 'local') {
      connect = invoke<undefined>('local_open', {
        args: { ...dimensions, shellId: props.session.shell.id },
        onEvent: channel,
      });
    } else {
      const connectionId = props.session.connection.id ?? '';
      const quickTarget = !connectionId
        ? {
            host: props.session.connection.host,
            port: props.session.connection.port,
            username: props.session.connection.username,
            secretId: props.session.connection.secretId ?? null,
            authMethod: props.session.connection.authMethod ?? 'password',
            identityFile: props.session.connection.identityFile ?? null,
            agentSocket: props.session.connection.agentSocket ?? null,
            agentIdentity: props.session.connection.agentIdentity ?? null,
            routeHops: [],
            useSystemProxy: false,
            keepaliveSeconds: null,
          }
        : undefined;
      authentication = createSshAuthentication();
      connect = invoke<string>('ssh_connect', {
        args: {
          ...dimensions,
          connectionId,
          ...(quickTarget ? { quickTarget } : { expectedRevisions: props.session.revisions }),
          ...(props.session.tmux
            ? { tmux: props.session.tmux }
            : settings.value.mode === 'auto'
              ? { autoIntegration: true, identityNonce }
              : ['bash', 'zsh', 'fish', 'pwsh'].includes(settings.value.mode)
                ? { integration: settings.value.mode, identityNonce }
                : {}),
        },
        onEvent: channel,
        onAuth: authentication.onAuth,
      });
    }
    started = true;
    connectRequest = connect;
    const username = await connect;
    if (disposed) return;
    if (disconnected) {
      await disconnect();
      return;
    }
    connectedAt = Date.now();
    store.update(sessionId, 'connected', { username });
    if (!local) {
      window.addEventListener('terminal-history-cleared', refreshHistory);
      void refreshHistory();
      if (settings.value.discover) void discover();
    }
    startupOutput.forEach(showOutput);
    startupOutput.length = 0;
    void enqueue(`${backend}_resize`, { cols: terminal.cols, rows: terminal.rows }).catch(() => {});
  } catch (error) {
    reportOpenError(error);
  } finally {
    authentication?.finish();
  }
};
watch(readyToOpen, openSession, { once: true, flush: 'post' });
</script>

<style scoped>
.history-completion {
  position: absolute;
  inset-inline-end: 12px;
  inset-block-end: 8px;
  z-index: 4;
  max-width: 85%;
  display: flex;
  gap: 12px;
  box-shadow: 0 1px 4px hsl(var(--border));
}
.terminal-pane-root {
  display: flex;
  flex-direction: column;
  position: relative;
  width: 100%;
  height: 100%;
}
.return-cwd-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 4px 10px;
  border-bottom: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  font-size: 12px;
}

.input-bar,
.terminal-keys {
  display: flex;
  align-items: end;
  gap: 5px;
}
.input-bar {
  flex: none;
  background: hsl(var(--surface));
  border-top: 1px solid hsl(var(--workspace-divider));
  padding: 6px 8px;
}
.input-bar--live,
.terminal-keys {
  align-items: center;
}
.input-bar--live {
  container: terminal-input / inline-size;
}
.terminal-keys {
  min-width: 0;
  overflow-x: auto;
  padding: 2px;
}
.input-bar button {
  min-height: 44px;
  min-width: 44px;
  gap: 5px;
}
.terminal-keys button[aria-pressed='true'] {
  background: var(--list-active-bg);
  box-shadow: inset 0 0 0 1px hsl(var(--ring));
}
@media (max-width: 720px) {
  .mode-switch span {
    display: none;
  }
}
/* The sidebar and split panes can leave less room than the viewport suggests. */
@container terminal-input (max-width: 660px) {
  .mode-switch span {
    display: none;
  }
}
.terminal-container {
  width: 100%;
  flex: 1;
  min-height: 0;
  padding: 8px 10px;
  overflow: hidden;
  box-sizing: border-box;
}

.terminal-context-menu {
  position: absolute;
  z-index: 20;
  display: grid;
  min-width: 164px;
  gap: 2px;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--card));
  padding: 4px;
  box-shadow: 0 6px 20px hsl(0 0% 0% / 0.22);
}

.terminal-context-item {
  display: flex;
  align-items: center;
  width: 100%;
  border: 0;
  border-radius: 5px;
  background: transparent;
  padding: 6px 8px;
  text-align: start;
  font-size: 12px;
  color: hsl(var(--foreground));
  cursor: pointer;
}

.terminal-context-item:hover {
  background: var(--list-hover-bg);
}

.terminal-context-item:focus-visible {
  outline: 2px solid hsl(var(--ring));
}
</style>
