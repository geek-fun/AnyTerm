<template>
  <div ref="terminalContainer" class="terminal-container"></div>
</template>

<script setup lang="ts">
import { invoke, Channel } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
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
let disposed = false;

// base64 -> raw bytes: keeps multi-byte characters intact across chunk boundaries
const b64ToBytes = (b64: string): Uint8Array => {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
};

onMounted(async () => {
  await loadSecrets();
  const terminal = new Terminal({
    cursorBlink: true,
    fontSize: 13,
    fontFamily: 'Menlo, Monaco, "Courier New", monospace',
  });
  const fitAddon = new FitAddon();
  terminal.loadAddon(fitAddon);
  terminal.open(terminalContainer.value);
  fitAddon.fit();
  terminal.focus();

  const sessionId = ulid();
  const { host, port, secretId } = props.connectRef;
  const secret = await getSecret(secretId);

  // remote output arrives as base64 over a Tauri channel
  const onEvent = new Channel<string>();
  onEvent.onmessage = (b64: string) => {
    terminal.write(b64ToBytes(b64));
  };

  // keyboard input goes straight into the SSH channel
  terminal.onData(data => {
    invoke('ssh_write', { sessionId, data }).catch(() => {});
  });
  // keep the remote PTY size in sync with the rendered grid
  terminal.onResize(({ cols, rows }) => {
    invoke('ssh_resize', { sessionId, cols, rows }).catch(() => {});
  });

  const unlistenClosed = await listen<string>('ssh-closed', event => {
    if (event.payload === sessionId) {
      terminal.write('\r\n\x1b[31m[connection closed]\x1b[0m\r\n');
    }
  });

  const resizeObserver = new ResizeObserver(() => fitAddon.fit());
  resizeObserver.observe(terminalContainer.value);

  try {
    await invoke('ssh_connect', {
      sessionId,
      host,
      port,
      username: secret?.username,
      password: secret?.password,
      onEvent,
    });
    const dim = fitAddon.proposeDimensions();
    if (dim) {
      invoke('ssh_resize', { sessionId, cols: dim.cols, rows: dim.rows }).catch(() => {});
    }
  } catch (e) {
    const msg = String(e);
    if (msg.startsWith('AUTH_FAILED')) {
      terminal.write(`\r\n\x1b[31m${lang.t('ssh.unAuthorized')}\x1b[0m\r\n`);
    } else {
      terminal.write(`\r\n\x1b[31m${msg}\x1b[0m\r\n`);
    }
  }

  onUnmounted(() => {
    if (disposed) return;
    disposed = true;
    resizeObserver.disconnect();
    unlistenClosed();
    invoke('ssh_disconnect', { sessionId }).catch(() => {});
    terminal.dispose();
  });
});
</script>

<style scoped>
.terminal-container {
  width: 100%;
  height: 100%;
}
</style>
