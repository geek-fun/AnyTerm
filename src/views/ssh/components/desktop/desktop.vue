<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, useTemplateRef } from 'vue';
import { Channel, invoke } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import { refreshAccount } from '@/common/account';
import DesktopScreen from './screen.vue';
import DesktopSetup from './setup.vue';
import { latin1, type InputEvent } from './protocol';
import type { Target } from './profiles';

const props = defineProps<{ initialSession: string; active: boolean }>();
const emit = defineEmits<{ title: [name: string] }>();
const setup = useTemplateRef('setup');
const screen = useTemplateRef('screen');
const pending = ref(false);
const connected = ref(false);
const endpoint = ref('');
const security = ref('');
const rdp = ref(false);
const resources = ref({ sound: false, span: false, microphone: false, folder: false });
const error = ref('');
const pin = ref('');
let current = '';
let queue: InputEvent[] = [];
let sending = false;
const stop = (reason = '') => {
  const id = current;
  current = '';
  queue = [];
  sending = pending.value = connected.value = false;
  error.value = reason;
  if (!reason || reason === 'RDP_AUTH') setup.value?.clearAccess();
  if (id) void invoke('desktop_close', { id }).catch(() => {});
  void setup.value?.focus();
};
onBeforeUnmount(() => {
  if (current) stop();
});

const input = async (events: InputEvent[]) => {
  if (!connected.value) return;
  const id = current;
  const last = queue[queue.length - 1];
  const first = events[0];
  if (
    events.length === 1 &&
    last?.kind === 'pointer' &&
    first.kind === 'pointer' &&
    last.mask === first.mask
  )
    queue.pop();
  if (queue.length + events.length > 1024) return stop('VNC_CLOSED');
  queue.push(...events);
  if (sending) return;
  sending = true;
  try {
    while (id === current && queue.length)
      await invoke('desktop_input', { id, events: queue.splice(0, 128) });
  } catch {
    if (id === current) stop('VNC_CLOSED');
  } finally {
    if (id === current) sending = false;
  }
};

const receive = async (id: string, data: ArrayBuffer) => {
  if (id !== current || !screen.value) return;
  try {
    const packet = new DataView(data);
    switch (packet.getUint8(0)) {
      case 1:
        screen.value.init(packet.getUint16(1), packet.getUint16(3));
        pin.value = latin1(new Uint8Array(data, 5));
        pending.value = false;
        connected.value = true;
        setup.value?.clearPassword();
        setup.value?.clearAccess();
        await nextTick();
        if (id === current && props.active) screen.value?.focus();
        return;
      case 0:
        screen.value.paint(data);
        break;
      case 2:
        await screen.value.clipboard(latin1(new Uint8Array(data, 1)));
        break;
      case 7:
        screen.value.setMicStatus(packet.getUint8(1));
        break;
      case 5:
        screen.value.setDisplays(JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))));
        break;
      case 6:
        screen.value.setTransfer(JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))));
        break;
      case 4:
        screen.value.setClipboardAvailable(packet.getUint8(1) === 1);
        break;
      case 3:
        await screen.value.clipboard(new TextDecoder().decode(new Uint8Array(data, 1)));
        break;
    }
    if (id === current) await invoke('desktop_input', { id, events: [{ kind: 'ack' }] });
  } catch (err) {
    if (id === current) stop(String(err).includes('VNC_SIZE') ? 'VNC_SIZE' : 'VNC_CLOSED');
  }
};

const connect = (target: Target, label: string) => {
  if (current || pending.value || connected.value) return;
  endpoint.value = label;
  rdp.value = target.protocol === 'rdp';
  resources.value = {
    sound: target.preferences.sound,
    span: target.preferences.span,
    folder: !!target.folder,
    microphone: target.microphone,
  };
  security.value =
    target.preferences.rsa === 'encrypted'
      ? 'rsa'
      : target.preferences.rsa === 'loginOnly'
        ? 'sshRsa'
        : target.sshSession
          ? target.tls
            ? 'sshTls'
            : 'ssh'
          : target.tls
            ? 'tls'
            : 'plain';
  emit('title', target.protocol.toUpperCase() + ' · ' + (target.name || label));
  const id = ulid();
  current = id;
  pending.value = true;
  if (!target.trust) error.value = '';
  const output = new Channel<ArrayBuffer>();
  output.onmessage = data => void receive(id, data);
  void invoke('desktop_open', { id, target, output })
    .then(() => {
      if (current === id) stop('VNC_CLOSED');
    })
    .catch(err => {
      if (current !== id) return;
      const code = err instanceof Error ? err.message : String(err);
      current = '';
      if (code.startsWith('ACCOUNT_')) void refreshAccount().catch(() => {});
      stop(code);
    });
};
</script>
<template>
  <div class="flex flex-1 min-h-0 min-w-0 flex-col">
    <DesktopSetup
      v-show="!connected"
      ref="setup"
      :active="active && !connected"
      :initial-session="initialSession"
      :pending="pending"
      :error="error"
      @clear="error = ''"
      @cancel="stop()"
      @connect="connect"
    />
    <DesktopScreen
      ref="screen"
      :active="active"
      :connected="connected"
      :rdp="rdp"
      :session="current"
      :resources="resources"
      :endpoint="endpoint"
      :security="security"
      :pin="pin"
      @input="input"
      @disconnect="stop()"
    />
  </div>
</template>
