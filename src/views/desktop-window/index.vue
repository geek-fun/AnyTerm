<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ulid } from 'ulidx';
import { useLang } from '@/lang';
import { Button } from '@/components/ui/button';
import DesktopScreen from '@/views/ssh/components/desktop/screen.vue';
import {
  enqueueDesktopInput,
  latin1,
  type InputEvent,
} from '@/views/ssh/components/desktop/protocol';
import type {
  DesktopDiagnostics,
  DesktopTerminationInfo,
} from '@/views/ssh/components/desktop/profiles';
import type { DesktopWindowMode } from '@/store/sessionStore';

const { t, te } = useLang();
const route = useRoute();
const screen = useTemplateRef('screen');

const sessionId = computed(() => String(route.query.session ?? ''));
const mode = ref<DesktopWindowMode>(route.query.mode === 'mini' ? 'mini' : 'window');
const displayId = computed(() => {
  const raw = route.query.display;
  if (raw === undefined || raw === null || raw === '') return null;
  const parsed = Number(raw);
  return Number.isFinite(parsed) ? parsed : null;
});

const viewId = ref('');
const connected = ref(false);
const attaching = ref(true);
const changingMode = ref(false);
const windowPending = ref(false);
const windowError = ref(false);
// Keep input blocked until the native session has replayed its current mode.
const viewOnly = ref(true);
const rdp = route.query.protocol === 'rdp';
const endpoint = ref('');
const security = String(route.query.security ?? (rdp ? 'tls' : 'plain'));
const pin = ref('');
const diagnostics = ref<DesktopDiagnostics>();
const termination = ref<DesktopTerminationInfo>();
const resources = ref({ sound: false, span: false, microphone: false, folder: false });

let disposed = false;
let unlistenMode: (() => void) | undefined;
let queue: InputEvent[] = [];
let sending = false;

const receive = async (data: ArrayBuffer) => {
  if (!screen.value) return;
  try {
    const packet = new DataView(data);
    switch (packet.getUint8(0)) {
      case 11:
        resources.value = {
          sound: !!packet.getUint8(1),
          span: !!packet.getUint8(2),
          folder: !!packet.getUint8(3),
          microphone: !!packet.getUint8(4),
        };
        return;
      case 1:
        screen.value.init(packet.getUint16(1), packet.getUint16(3));
        pin.value = latin1(new Uint8Array(data, 5));
        connected.value = true;
        return;
      case 0:
        screen.value.paint(data);
        break;
      case 2:
        await screen.value.clipboard(latin1(new Uint8Array(data, 1)));
        break;
      case 3:
        await screen.value.clipboard(new TextDecoder().decode(new Uint8Array(data, 1)));
        break;
      case 4:
        screen.value.setClipboardAvailable(packet.getUint8(1) === 1);
        break;
      case 5:
        screen.value.setDisplays(JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))));
        break;
      case 6:
        screen.value.setTransfer(JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))));
        break;
      case 7:
        screen.value.setMicStatus(packet.getUint8(1));
        break;
      case 8:
        termination.value = JSON.parse(
          new TextDecoder().decode(new Uint8Array(data, 1)),
        ) as DesktopTerminationInfo;
        connected.value = false;
        return;
      case 9:
        diagnostics.value = JSON.parse(
          new TextDecoder().decode(new Uint8Array(data, 1)),
        ) as DesktopDiagnostics;
        return;
      case 10: {
        const state = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))) as {
          viewOnly: boolean;
        };
        changingMode.value = false;
        const gainedControl = viewOnly.value && !state.viewOnly;
        viewOnly.value = Boolean(state.viewOnly);
        if (viewOnly.value) {
          queue = [];
          resources.value.folder = false;
          resources.value.microphone = false;
        }
        if (gainedControl) {
          await nextTick();
          if (!disposed && connected.value && !viewOnly.value && document.hasFocus())
            screen.value?.focus();
        }
        return;
      }
    }
    // Only the workspace acknowledges packets. Attached views receive cached replays too.
  } catch {
    connected.value = false;
  }
};

const sendInput = async (events: InputEvent[]) => {
  if (!connected.value || !sessionId.value) return;
  if (!enqueueDesktopInput(queue, events)) {
    queue = [];
    windowError.value = true;
    return;
  }
  if (sending) return;
  sending = true;
  try {
    while (queue.length) {
      await invoke('desktop_input', { id: sessionId.value, events: queue.splice(0, 128) });
    }
  } catch (error) {
    queue = [];
    if ((error instanceof Error ? error.message : String(error)) !== 'DESKTOP_VIEW_ONLY')
      connected.value = false;
  } finally {
    sending = false;
  }
};

const toggleViewOnly = async () => {
  if (!sessionId.value || !connected.value || changingMode.value) return;
  windowError.value = false;
  changingMode.value = true;
  try {
    await invoke('desktop_set_view_only', { id: sessionId.value, enabled: !viewOnly.value });
  } catch {
    changingMode.value = false;
    windowError.value = true;
  }
};

const switchMode = async (next: 'mini' | 'window') => {
  if (windowPending.value || !isTauri()) return;
  windowPending.value = true;
  windowError.value = false;
  try {
    await invoke('desktop_update_window_mode', {
      windowLabel: getCurrentWindow().label,
      mode: next,
    });
    mode.value = next;
  } catch {
    windowError.value = true;
  } finally {
    windowPending.value = false;
  }
};

const returnToWorkspace = async () => {
  if (windowPending.value || !isTauri()) return;
  windowPending.value = true;
  windowError.value = false;
  try {
    await invoke('desktop_return_to_workspace', {
      windowLabel: getCurrentWindow().label,
      sessionId: sessionId.value,
    });
  } catch {
    windowError.value = true;
  } finally {
    windowPending.value = false;
  }
};

const disconnectSession = async () => {
  if (sessionId.value) {
    await invoke('desktop_close', { id: sessionId.value }).catch(() => {});
  }
  await returnToWorkspace();
};

const terminationText = computed(() => {
  if (!termination.value) return '';
  const key = `desktop.termination.${termination.value.reason}`;
  return te(key) ? t(key) : t('desktop.termination.unknown');
});

onMounted(async () => {
  if (!sessionId.value || !isTauri()) return;
  const assignedViewId = ulid();

  const output = new Channel<ArrayBuffer>();
  output.onmessage = data => void receive(data);
  try {
    endpoint.value =
      (await getCurrentWindow()
        .title()
        .catch(() => '')) || sessionId.value;
    if (disposed) return;
    const unlisten = await getCurrentWindow().listen<'mini' | 'window'>(
      'desktop-window-mode',
      event => {
        mode.value = event.payload;
      },
    );
    if (disposed) {
      unlisten();
      return;
    }
    unlistenMode = unlisten;
    viewId.value = assignedViewId;
    await invoke('desktop_attach_view', {
      id: sessionId.value,
      viewId: assignedViewId,
      output,
    });
    if (disposed) detach();
  } catch {
    connected.value = false;
  } finally {
    attaching.value = false;
  }
});

const detach = () => {
  if (sessionId.value && viewId.value && isTauri()) {
    void invoke('desktop_detach_view', {
      id: sessionId.value,
      viewId: viewId.value,
    }).catch(() => {});
  }
};
onBeforeUnmount(() => {
  disposed = true;
  queue = [];
  unlistenMode?.();
  detach();
});
</script>

<template>
  <main class="desktop-window-shell">
    <!-- The native attach command replays cached packets before it resolves. -->
    <DesktopScreen
      ref="screen"
      :active="true"
      :focused-pane="true"
      :connected="connected"
      :rdp="rdp"
      :session="sessionId"
      :resources="resources"
      :endpoint="endpoint"
      :security="security"
      :pin="pin"
      :changing-mode="changingMode"
      :window-pending="windowPending"
      :window-error="windowError"
      :view-only="viewOnly"
      :diagnostics="diagnostics"
      :window-mode="mode"
      :is-detached-window="true"
      :initial-display-id="displayId"
      @input="sendInput"
      @disconnect="disconnectSession"
      @toggle-view-only="toggleViewOnly"
      @open-window="switchMode"
      @return-to-workspace="returnToWorkspace"
    />
    <section v-if="!connected && !attaching" class="desktop-window-ended">
      <p>{{ terminationText || t('desktop.termination.unknown') }}</p>
      <p v-if="windowError" role="alert">{{ t('desktop.windowError') }}</p>
      <Button
        type="button"
        size="sm"
        :disabled="windowPending"
        :pending="windowPending"
        @click="returnToWorkspace"
      >
        {{ t('desktop.returnToWorkspace') }}
      </Button>
    </section>
  </main>
</template>

<style scoped>
.desktop-window-shell {
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  background: hsl(var(--background));
}
.desktop-window-ended {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 24px;
  text-align: center;
}
</style>
