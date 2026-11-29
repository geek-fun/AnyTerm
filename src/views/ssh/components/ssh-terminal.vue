<template>
  <div ref="terminalContainer" class="terminal-container"></div>
</template>

<script setup lang="ts">
import { invoke, Channel } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import '@xterm/xterm/css/xterm.css';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from 'xterm-addon-fit';
import { Connection, useSecretStore } from '../../../store';
import { useLang } from '../../../lang';
import { ulid } from 'ulidx';

const props = defineProps({
  connectRef: {
    type: Object as () => Connection,
    required: true,
  },
});

const secretStore = useSecretStore();
const { getSecret, loadSecrets } = secretStore;
const lang = useLang();

const terminalContainer = ref();
const sessionId = ulid();
// set the moment the tab is unmounted; everything below resumes from an await with a check
let disposed = false;
let unlistenClosed: UnlistenFn | undefined;
let resizeObserver: ResizeObserver | undefined;

const terminal = new Terminal({
  cursorBlink: true,
  fontSize: 13,
  fontFamily: 'Menlo, Monaco, "Courier New", monospace',
});
const fitAddon = new FitAddon();
terminal.loadAddon(fitAddon);

// base64 -> raw bytes: keeps multi-byte characters intact across chunk boundaries
const b64ToBytes = (b64: string): Uint8Array => {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
};

// backend errors are `CODE: detail`; the codes a user can act on get a localized message
const errorText = (e: unknown): string => {
  const [code, ...detail] = String(e).split(': ');
  switch (code) {
    case 'AUTH_FAILED':
      return lang.t('ssh.unAuthorized');
    case 'HOST_KEY_CHANGED':
      return lang.t('ssh.hostKeyChanged', { path: detail.join(': ') });
    case 'REQUEST_DENIED':
      return lang.t('ssh.requestDenied', { request: detail.join(': ') });
    case 'SSH_CONNECT_TIMEOUT':
      return lang.t('ssh.connectTimeout', { target: detail.join(': ') });
    default:
      return String(e);
  }
};

// remote output arrives as base64 over a Tauri channel
const onEvent = new Channel<string>();
onEvent.onmessage = (b64: string) => {
  if (!disposed) terminal.write(b64ToBytes(b64));
};
// releasing a JS-created channel is missing from Tauri's typings; the method exists at
// runtime, and the optional call keeps an API change from ever breaking unmount
const releaseChannel = (channel: Channel<string>) =>
  (channel as unknown as { cleanupCallback?: () => void }).cleanupCallback?.();

// the backend runs every invoke on its own task, so concurrent calls are not ordered:
// each write and resize waits for the previous one to keep the input stream intact
let queue: Promise<unknown> = Promise.resolve();
const enqueue = (action: () => Promise<unknown>) => {
  queue = queue.then(action).catch(() => {});
};

// keyboard input goes straight into the SSH channel
terminal.onData(data => {
  enqueue(() => invoke('ssh_write', { sessionId, data }));
});
// keep the remote PTY size in sync with the rendered grid
terminal.onResize(({ cols, rows }) => {
  enqueue(() => invoke('ssh_resize', { sessionId, cols, rows }));
});

// registered synchronously: Vue ignores lifecycle hooks registered after an await
onUnmounted(() => {
  disposed = true;
  resizeObserver?.disconnect();
  unlistenClosed?.();
  terminal.dispose();
  invoke('ssh_disconnect', { sessionId })
    .catch(() => {})
    // once the backend has let go of the session, its channel has no consumer left
    .finally(() => releaseChannel(onEvent));
});

onMounted(async () => {
  await loadSecrets();
  if (disposed) return;

  const { host, port, secretId } = props.connectRef;
  const secret = await getSecret(secretId);
  if (disposed) return;

  terminal.open(terminalContainer.value);
  fitAddon.fit();
  terminal.focus();
  terminal.write(`\x1b[90m${lang.t('ssh.connecting')}\x1b[0m\r\n`);

  unlistenClosed = await listen<string>('ssh-closed', event => {
    if (event.payload === sessionId) {
      terminal.write(`\r\n\x1b[31m${lang.t('ssh.connectionClosed')}\x1b[0m\r\n`);
    }
  });
  if (disposed) {
    unlistenClosed();
    return;
  }

  resizeObserver = new ResizeObserver(() => fitAddon.fit());
  resizeObserver.observe(terminalContainer.value);

  const dim = fitAddon.proposeDimensions();
  try {
    await invoke('ssh_connect', {
      args: {
        sessionId,
        host,
        port,
        username: secret?.username,
        password: secret?.password,
        cols: dim?.cols ?? 80,
        rows: dim?.rows ?? 24,
      },
      onEvent,
    });
  } catch (e) {
    if (!disposed) terminal.write(`\r\n\x1b[31m${errorText(e)}\x1b[0m\r\n`);
  }
  // a resize during the handshake could not reach the session yet, so sync the size once more
  const size = fitAddon.proposeDimensions();
  if (size && !disposed) {
    enqueue(() => invoke('ssh_resize', { sessionId, cols: size.cols, rows: size.rows }));
  }
  // the tab may have been closed while connecting: the disconnect sent on unmount can no
  // longer race ahead of the session registration, so make sure one lands
  if (disposed) invoke('ssh_disconnect', { sessionId }).catch(() => {});
});
</script>

<style scoped>
.terminal-container {
  width: 100%;
  height: 100%;
}
</style>
