<template>
  <div ref="container" class="terminal-container"></div>
</template>

<script setup lang="ts">
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from 'xterm-addon-fit';
import '@xterm/xterm/css/xterm.css';
import { useLang } from '@/lang';
import { useSessionStore } from '@/store';
import type { TerminalSession } from '@/store';
import { createSshAuthentication, sshErrorText } from '@/common';

const props = defineProps<{ session: TerminalSession; active: boolean }>();
const { t } = useLang();
const store = useSessionStore();
const container = ref<HTMLElement>();
const sessionId = props.session.id;
let disposed = false;
let opened = false;
let started = false;
let disconnected = false;
let unlisten: UnlistenFn | undefined;
let observer: ResizeObserver | undefined;
let fitTimeout: ReturnType<typeof setTimeout> | undefined;
let themeObserver: MutationObserver | undefined;
let queue: Promise<unknown> = Promise.resolve();
let connectRequest: Promise<unknown> | undefined;
let authentication: ReturnType<typeof createSshAuthentication> | undefined;

const terminalTheme = () => {
  const style = getComputedStyle(document.documentElement);
  const readToken = (name: string) => `hsl(${style.getPropertyValue(name).trim()})`;
  const foreground = readToken('--terminal-foreground');
  return {
    foreground,
    cursor: foreground,
    background: readToken('--terminal-background'),
    selectionBackground: readToken('--terminal-selection'),
    brightBlack: readToken('--terminal-muted'),
    red: readToken('--terminal-error'),
  };
};
const cursorMotion = matchMedia('(prefers-reduced-motion: no-preference)');
const terminal = new Terminal({
  cursorBlink: cursorMotion.matches,
  fontSize: 13,
  fontFamily: 'Menlo, Consolas, "Courier New", monospace',
  theme: terminalTheme(),
});
const updateCursorMotion = () => (terminal.options.cursorBlink = cursorMotion.matches);
const fitAddon = new FitAddon();
terminal.loadAddon(fitAddon);
const channel = new Channel<string>();
channel.onmessage = output => {
  if (!disposed)
    terminal.write(Uint8Array.from(atob(output), character => character.charCodeAt(0)));
};

const enqueue = (command: string, args: Record<string, string | number>) => {
  if (props.session.status !== 'connected') return;
  queue = queue
    .then(() => {
      if (!disposed && !disconnected) return invoke(command, { sessionId, ...args });
    })
    .catch(() => {});
};

terminal.onData(data => enqueue('ssh_write', { data }));
terminal.onResize(({ cols, rows }) => enqueue('ssh_resize', { cols, rows }));

const fit = (focus = false) => {
  if (disposed || !opened || !props.active) return;
  if (!container.value?.clientWidth || !container.value.clientHeight) return;
  fitAddon.fit();
  if (focus) terminal.focus();
};

watch(
  () => props.active,
  active => {
    if (active) fit(true);
  },
  { flush: 'post' },
);
onActivated(() => nextTick(() => fit(true)));

const disconnect = () => invoke('ssh_disconnect', { sessionId }).catch(() => {});
const releaseChannel = () => {
  (channel as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();
};

const insertSuggestion = async (command: string) => {
  const connectionId = props.session.connection.id;
  if (!connectionId || !props.active || props.session.status !== 'connected')
    throw new Error('SSH_SESSION_NOT_FOUND');
  if (!terminal.modes.bracketedPasteMode) throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  await invoke('validate_assistant_suggestion', { connectionId, sessionId, command });
  if (disposed || disconnected || !props.active) throw new Error('SSH_SESSION_NOT_FOUND');
  if (!terminal.modes.bracketedPasteMode) throw new Error('ASSISTANT_PASTE_UNAVAILABLE');
  terminal.paste(command);
  terminal.focus();
};

defineExpose({ sessionId, insertSuggestion });

onUnmounted(() => {
  disposed = true;
  authentication?.cancel();
  cursorMotion.removeEventListener('change', updateCursorMotion);
  observer?.disconnect();
  clearTimeout(fitTimeout);
  themeObserver?.disconnect();
  unlisten?.();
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
  fit(true);
  observer = new ResizeObserver(() => {
    // Fit after the viewport settles to keep terminal cells steady during sidebar motion.
    clearTimeout(fitTimeout);
    fitTimeout = setTimeout(fit, 64);
  });
  observer.observe(container.value);
  themeObserver = new MutationObserver(() => {
    terminal.options.theme = terminalTheme();
  });
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  terminal.writeln(`\x1b[90m${t('ssh.connecting')}\x1b[0m`);

  try {
    if (!isTauri()) throw new Error(t('sessions.desktopRequired'));
    const connectionId = props.session.connection.id;
    if (!connectionId) throw new Error('SSH_HOST_NOT_FOUND');
    unlisten = await listen<string>('ssh-closed', event => {
      if (event.payload !== sessionId || disposed) return;
      disconnected = true;
      store.update(sessionId, 'disconnected');
      terminal.writeln(`\r\n\x1b[90m${t('ssh.connectionClosed')}\x1b[0m`);
      void Promise.resolve(connectRequest)
        .catch(() => {})
        .then(disconnect);
    });
    if (disposed) {
      unlisten();
      return;
    }

    started = true;
    authentication = createSshAuthentication();
    const onRoute = new Channel<boolean>();
    onRoute.onmessage = skipped => {
      if (!disposed) store.setRouteSkipped(sessionId, skipped);
    };
    const connect = invoke<string>('ssh_connect', {
      args: { connectionId, sessionId, cols: terminal.cols, rows: terminal.rows },
      onEvent: channel,
      onAuth: authentication.onAuth,
      onRoute,
    });
    connectRequest = connect;
    const username = await connect;
    if (disposed) return;
    if (disconnected) {
      await disconnect();
      return;
    }
    store.update(sessionId, 'connected', { username });
    enqueue('ssh_resize', { cols: terminal.cols, rows: terminal.rows });
  } catch (error) {
    if (disposed) return;
    const detail = sshErrorText(error, (key, values) => t(key, values ?? {}));
    store.update(sessionId, 'error', { error: detail });
    terminal.writeln(`\r\n\x1b[31m${detail}\x1b[0m`);
  } finally {
    authentication?.finish();
  }
});
</script>

<style scoped>
.terminal-container {
  width: 100%;
  height: 100%;
  padding: 10px 12px;
}
</style>
