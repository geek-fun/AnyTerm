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
import { useSecretStore } from '@/store';
import { useSessionStore } from '@/store/sessionStore';
import type { TerminalSession } from '@/store/sessionStore';
import { sshCredentials, sshErrorText } from '@/common/ssh';

const props = defineProps<{ session: TerminalSession; active: boolean }>();
const { t } = useLang();
const store = useSessionStore();
const secretStore = useSecretStore();
const container = ref<HTMLElement>();
const sessionId = props.session.id;
let disposed = false;
let opened = false;
let started = false;
let disconnected = false;
let unlisten: UnlistenFn | undefined;
let observer: ResizeObserver | undefined;
let themeObserver: MutationObserver | undefined;
let queue: Promise<unknown> = Promise.resolve();
let connectRequest: Promise<unknown> | undefined;

const readToken = (name: string) =>
  `hsl(${getComputedStyle(document.documentElement).getPropertyValue(name).trim()})`;
const terminalTheme = () => ({
  background: readToken('--terminal-background'),
  foreground: readToken('--terminal-foreground'),
  cursor: readToken('--terminal-foreground'),
  selectionBackground: '#536782',
  brightBlack: '#a5abb4',
  red: '#ee8f93',
});
const terminal = new Terminal({
  cursorBlink: true,
  fontSize: 13,
  fontFamily: 'Menlo, Consolas, "Courier New", monospace',
  theme: terminalTheme(),
});
const fitAddon = new FitAddon();
terminal.loadAddon(fitAddon);
const channel = new Channel<string>();
channel.onmessage = output => {
  if (!disposed)
    terminal.write(Uint8Array.from(atob(output), character => character.charCodeAt(0)));
};

function enqueue(command: string, args: Record<string, string | number>) {
  if (props.session.status !== 'connected') return;
  queue = queue
    .then(() => {
      if (!disposed && !disconnected) return invoke(command, { sessionId, ...args });
    })
    .catch(() => {});
}

terminal.onData(data => enqueue('ssh_write', { data }));
terminal.onResize(({ cols, rows }) => enqueue('ssh_resize', { cols, rows }));

function fit(focus = false) {
  if (!opened || !props.active || !container.value?.clientWidth || !container.value.clientHeight)
    return;
  fitAddon.fit();
  if (focus) terminal.focus();
}

watch(
  () => props.active,
  active => {
    if (active) fit(true);
  },
  { flush: 'post' },
);
onActivated(() => nextTick(() => fit(true)));

const disconnect = () => invoke('ssh_disconnect', { sessionId }).catch(() => {});
function releaseChannel() {
  (channel as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();
}

onUnmounted(() => {
  disposed = true;
  observer?.disconnect();
  themeObserver?.disconnect();
  unlisten?.();
  terminal.dispose();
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
  opened = true;
  fit(true);
  observer = new ResizeObserver(() => fit());
  observer.observe(container.value);
  themeObserver = new MutationObserver(() => {
    terminal.options.theme = terminalTheme();
  });
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  terminal.writeln(`\x1b[90m${t('ssh.connecting')}\x1b[0m`);

  try {
    if (!isTauri()) throw new Error(t('sessions.desktopRequired'));
    await secretStore.loadSecrets();
    if (disposed) return;
    const connection = props.session.connection;
    const credentials = sshCredentials(
      connection,
      secretStore.secrets.find(secret => secret.id === connection.secretId),
    );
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
    connectRequest = invoke('ssh_connect', {
      args: { ...credentials, sessionId, cols: terminal.cols, rows: terminal.rows },
      onEvent: channel,
    });
    await connectRequest;
    if (disposed) return;
    if (disconnected) {
      await disconnect();
      return;
    }
    store.update(sessionId, 'connected', { username: credentials.username });
    enqueue('ssh_resize', { cols: terminal.cols, rows: terminal.rows });
  } catch (error) {
    if (disposed) return;
    const detail = sshErrorText(error, (key, values) => t(key, values ?? {}));
    store.update(sessionId, 'error', { error: detail });
    terminal.writeln(`\r\n\x1b[31m${detail}\x1b[0m`);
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
