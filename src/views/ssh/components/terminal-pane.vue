<template>
  <div class="terminal-pane-root" @contextmenu="handleContextMenu">
    <div
      ref="container"
      class="terminal-container"
      data-terminal-input
      :style="{ backgroundColor: theme.background }"
      @focusin="emit('focus')"
      @pointerdown="handlePointerDown"
      @paste.capture.stop.prevent="pasteFromMenu"
      @copy.capture.stop.prevent="copyFromMenu"
    ></div>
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
import { Terminal } from '@xterm/xterm';
import { SearchAddon } from '@xterm/addon-search';
import { toast } from 'vue-sonner';
import { FitAddon } from 'xterm-addon-fit';
import '@xterm/xterm/css/xterm.css';
import { useLang } from '@/lang';
import { sftpError } from '@/common/sftp';
import { terminalTransfers } from '@/common/terminal-transfer';
import { cancelled, decode, encode } from '@/common/terminal-transfer/io';
import { useAppStore, useSessionStore } from '@/store';
import { importedSchemes, terminalSchemeOptions } from '@/common/terminalPreferences';
import {
  bracketedPaste,
  broadcastableInput,
  captureCommands,
  insertableCommand,
} from './command-capture';
import type { TerminalSession } from '@/store';
import { createSshAuthentication, sshErrorText } from '@/common';

const props = defineProps<{ session: TerminalSession; active: boolean; focused: boolean }>();
const emit = defineEmits<{
  focus: [];
  paste: [text: string];
  broadcast: [data: string];
  askAi: [text: string];
}>();
const { t, te } = useLang();
const store = useSessionStore();
const app = useAppStore();
const container = ref<HTMLElement>();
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
    brightBlack: readToken('--terminal-muted'),
    red: readToken('--terminal-error'),
    ...scheme?.colors,
    ...(scheme && { cursor: scheme.colors.cursor ?? scheme.colors.foreground }),
  };
};
const theme = shallowRef(terminalTheme());
const cursorMotion = matchMedia('(prefers-reduced-motion: no-preference)');
const terminal = new Terminal({
  cursorBlink: cursorMotion.matches,
  fontSize: 13,
  fontFamily: 'Menlo, Consolas, "Courier New", monospace',
  theme: theme.value,
  scrollback: app.terminalScrollback,
  allowProposedApi: true,
});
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

let historyError = false;
const capture = captureCommands(terminal, command => {
  if (!app.terminalHistoryEnabled || props.session.kind !== 'ssh') return;
  const connectionId = props.session.connection.id;
  if (!connectionId) return;
  void invoke('remember_terminal_command', { connectionId, command }).catch(() => {
    if (disposed || historyError) return;
    historyError = true;
    toast.error(t('terminalExperience.historyFailed'));
  });
});
watch(
  () => app.terminalHistoryEnabled,
  () => capture.clear(),
);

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
        if (props.focused) terminal.focus();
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
const enqueue = (command: string, args: Record<string, string | number | boolean>) => {
  if (props.session.status !== 'connected') return Promise.resolve();
  const request = queue.then(async () => {
    if (!disposed && !disconnected) await invoke(command, { sessionId, ...args });
  });
  queue = request.catch(() => {});
  return request;
};
const transferProtocol = ref('');
const transferNotice = ref('');
const transfers = local
  ? undefined
  : terminalTransfers(sessionId, {
      write: data => enqueue('ssh_write', { data: encode(data), binary: true }),
      display: data => {
        if (!disposed) terminal.write(data, capture.check);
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
const handleClose = () => {
  if (disposed || disconnected) return;
  disconnected = true;
  transfers?.stop();
  store.update(sessionId, 'disconnected');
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
const showOutput = (output: string | null) => {
  if (disposed) return;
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

const send = (data: string, recordInput = true) => {
  if (props.session.status !== 'connected' || transfers?.busy()) return;
  if (!local && app.terminalHistoryEnabled && broadcastableInput(data))
    capture.input(data, recordInput);
  void enqueue(`${backend}_write`, { data }).catch(() => {});
};

let targetedPaste = false;
const pasteIntoPane = (command: string) => {
  targetedPaste = true;
  try {
    terminal.paste(command);
  } finally {
    targetedPaste = false;
  }
  terminal.focus();
};

const selection = () => terminal.getSelection();
const contextMenu = ref<{ x: number; y: number; text: string } | null>(null);

const closeContextMenu = () => {
  contextMenu.value = null;
  terminal.focus();
};

const handlePointerDown = () => {
  contextMenu.value = null;
  emit('focus');
};

const handleContextMenu = (event: MouseEvent) => {
  const selected = selection().trim();
  if (!selected) {
    contextMenu.value = null;
    return;
  }
  event.preventDefault();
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
  if (transfers?.busy()) {
    if (data === '\x03') transfers.stop();
    return;
  }
  send(data);
  if (!targetedPaste && props.focused && broadcastableInput(data)) emit('broadcast', data);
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
  if (!transfers?.busy())
    void enqueue(`${backend}_write`, { data: btoa(data), binary: true }).catch(() => {});
});
terminal.onResize(({ cols, rows }) => {
  void enqueue(`${backend}_resize`, { cols, rows }).catch(() => {});
});

const fit = (focus = false) => {
  if (disposed || !opened || !props.active) return;
  if (focus) terminal.focus();
  if (!container.value?.clientWidth || !container.value.clientHeight) return;
  const size = fitAddon.proposeDimensions();
  if (!size || size.cols < 2 || size.rows < 1) return;
  fitAddon.fit();
};

watch(
  [() => props.active, () => props.focused],
  async ([active], [wasActive]) => {
    if (!active) return;
    await nextTick();
    if (!props.active || !opened) return;
    if (!wasActive) fit();
    if (props.focused) terminal.focus();
  },
  { flush: 'post' },
);
onActivated(() => nextTick(() => fit(props.focused)));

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

const disconnect = () => invoke(`${backend}_disconnect`, { sessionId }).catch(() => {});
const releaseChannel = () => {
  (channel as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();
};

const insertSuggestion = async (command: string) => {
  const connectionId = props.session.kind === 'ssh' ? props.session.connection.id : 'local';
  if (!connectionId || !props.focused || props.session.status !== 'connected')
    throw new Error('SSH_SESSION_NOT_FOUND');
  if (props.session.kind === 'ssh' && !terminal.modes.bracketedPasteMode)
    throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  await invoke('validate_assistant_suggestion', { connectionId, sessionId, command });
  if (disposed || disconnected || !props.focused) throw new Error('SSH_SESSION_NOT_FOUND');
  if (props.session.kind === 'ssh' && !terminal.modes.bracketedPasteMode)
    throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  pasteIntoPane(command);
};

const insertCommand = (command: string) => {
  if (
    !props.focused ||
    disconnected ||
    props.session.status !== 'connected' ||
    !insertableCommand(command)
  )
    return false;
  pasteIntoPane(command);
  return true;
};

defineExpose({
  sessionId,
  insertSuggestion,
  insertCommand,
  selection,
  canPaste,
  pasteClipboard,
  receiveBroadcast,
  search,
  searchResults,
  focus: () => {
    if (opened && props.active) terminal.focus();
  },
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
  if (!container.value) return;
  terminal.open(container.value);
  cursorMotion.addEventListener('change', updateCursorMotion);
  opened = true;
  // The parent may still be revealing the terminal workspace after a Files tab.
  await nextTick();
  if (disposed || !container.value) return;
  fit(props.focused);
  observer = new ResizeObserver(() => {
    // Fit after the viewport settles to keep terminal cells steady during sidebar motion.
    clearTimeout(fitTimeout);
    fitTimeout = setTimeout(fit, 64);
  });
  observer.observe(container.value);
  themeObserver = new MutationObserver(updateTheme);
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  if (!local) terminal.writeln(`\x1b[90m${t('ssh.connecting')}\x1b[0m`);

  try {
    if (!isTauri()) throw new Error('DESKTOP_REQUIRED');
    if (!local) {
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
    const dimensions = { sessionId, cols: terminal.cols, rows: terminal.rows };
    let connect: Promise<string | undefined>;
    if (props.session.kind === 'local') {
      connect = invoke<undefined>('local_open', {
        args: { ...dimensions, shellId: props.session.shell.id },
        onEvent: channel,
      });
    } else {
      const connectionId = props.session.connection.id;
      if (!connectionId) throw new Error('SSH_HOST_NOT_FOUND');
      authentication = createSshAuthentication();
      const onRoute = new Channel<boolean>();
      onRoute.onmessage = skipped => {
        if (!disposed) store.setRouteSkipped(sessionId, skipped);
      };
      connect = invoke<string>('ssh_connect', {
        args: { ...dimensions, connectionId },
        onEvent: channel,
        onAuth: authentication.onAuth,
        onRoute,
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
    store.update(sessionId, 'connected', { username });
    startupOutput.forEach(showOutput);
    startupOutput.length = 0;
    void enqueue(`${backend}_resize`, { cols: terminal.cols, rows: terminal.rows }).catch(() => {});
  } catch (error) {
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
        : sshErrorText(error, (key, values) => t(key, values ?? {}));
    store.update(sessionId, 'error', { error: detail });
    terminal.writeln(`\r\n\x1b[31m${detail}\x1b[0m`);
  } finally {
    authentication?.finish();
  }
});
</script>

<style scoped>
.terminal-pane-root {
  position: relative;
  width: 100%;
  height: 100%;
}

.terminal-container {
  width: 100%;
  height: 100%;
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
