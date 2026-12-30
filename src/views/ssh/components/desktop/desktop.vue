<script setup lang="ts">
import { isOhos } from '@/composables/usePlatform';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ulid } from 'ulidx';
import { AppWindow, RotateCcw } from 'lucide-vue-next';
import { useSessionStore, type DesktopSession, type DesktopWindowMode } from '@/store';
import { Button } from '@/components/ui/button';
import DesktopScreen from './screen.vue';
import DesktopSetup from './setup.vue';
import { enqueueDesktopInput, latin1, type InputEvent } from './protocol';
import {
  terminationFromError,
  type DesktopDiagnostics,
  type DesktopTerminationInfo,
  type Target,
} from './profiles';

const props = defineProps<{
  initialSession: string;
  active: boolean;
  focusedPane: boolean;
  address: string;
  modeTarget?: string;
  sessionRecord?: DesktopSession;
  hasSshOnHost?: boolean;
}>();
const emit = defineEmits<{
  title: [name: string, address: string];
  protocol: [protocol: Target['protocol']];
  'open-same-host': [kind: 'ssh' | 'add-ssh' | 'files' | 'monitoring'];
}>();
const sessionStore = useSessionStore();
const setup = useTemplateRef('setup');
const screen = useTemplateRef('screen');
const pending = ref(false);
const autoConnect = ref(Boolean(props.sessionRecord?.autoConnect));
const connected = ref(false);
const endpoint = ref(props.sessionRecord?.effectiveEndpoint ?? '');
const security = ref('');
const rdp = ref(props.sessionRecord?.kind === 'rdp');
const resources = ref({ sound: false, span: false, microphone: false, folder: false });
const error = ref('');
const pin = ref('');
const viewOnly = ref(Boolean(props.sessionRecord?.viewOnly));
const diagnostics = ref<DesktopDiagnostics | undefined>(props.sessionRecord?.diagnostics);
const termination = ref<DesktopTerminationInfo | undefined>(props.sessionRecord?.termination);
const windowMode = ref<DesktopWindowMode>(props.sessionRecord?.windowMode ?? 'embedded');
const detachedLabel = ref<string | null>(props.sessionRecord?.detachedWindowLabel ?? null);

const windowPending = ref(false);
const windowError = ref(false);
let current = '';
let disposed = false;
let queue: InputEvent[] = [];
let sending = false;
let unlistenClosed: UnlistenFn | undefined;
let unlistenReturned: UnlistenFn | undefined;

watch(
  () => props.sessionRecord?.viewOnly,
  next => {
    if (next !== undefined && next !== viewOnly.value) viewOnly.value = next;
  },
);
watch(
  () => props.sessionRecord?.termination,
  next => {
    if (next) termination.value = next;
  },
);

const syncStoreStatus = (
  status: 'connecting' | 'connected' | 'disconnected' | 'error',
  details?: { error?: string; termination?: DesktopTerminationInfo },
) => {
  if (props.sessionRecord) {
    sessionStore.update(props.sessionRecord.id, status, details);
  }
};

const stop = (reason = '', termInfo?: DesktopTerminationInfo) => {
  const id = current;
  windowPending.value = windowError.value = false;
  autoConnect.value = changingMode.value = false;
  current = '';
  queue = [];
  sending = pending.value = connected.value = false;
  error.value = termInfo ? '' : reason;
  if (termInfo) termination.value = termInfo;
  windowMode.value = 'embedded';
  detachedLabel.value = null;
  if (props.sessionRecord) {
    sessionStore.setDesktopWindowMode(props.sessionRecord.id, 'embedded', null);
  }
  syncStoreStatus(reason && !termInfo ? 'error' : 'disconnected', {
    error: termInfo ? undefined : reason || undefined,
    termination: termInfo,
  });
  if (!reason || reason === 'RDP_AUTH') setup.value?.clearAccess();
  if (id) void invoke('desktop_close', { id }).catch(() => {});
  if (!disposed && props.active && props.focusedPane) void setup.value?.focus();
};

onBeforeUnmount(() => {
  disposed = true;
  unlistenClosed?.();
  unlistenReturned?.();
  if (current) stop();
});

const input = async (events: InputEvent[]) => {
  if (!connected.value || !current) return;
  const id = current;
  if (!enqueueDesktopInput(queue, events)) return stop('VNC_CLOSED');
  if (sending) return;
  sending = true;
  try {
    while (id === current && queue.length)
      await invoke('desktop_input', { id, events: queue.splice(0, 128) });
  } catch (error) {
    // A mode change in another window can overtake input already in flight.
    if (id === current) {
      queue = [];
      if ((error instanceof Error ? error.message : String(error)) !== 'DESKTOP_VIEW_ONLY')
        stop('VNC_CLOSED');
    }
  } finally {
    if (id === current) sending = false;
  }
};

const changingMode = ref(false);
const toggleViewOnly = async () => {
  const id = current;
  if (!connected.value || !id || changingMode.value) return;
  if (props.active && props.sessionRecord) sessionStore.activate(props.sessionRecord.id);
  changingMode.value = true;
  try {
    // Packet 10 confirms the change to every attached view after native cleanup.
    await invoke('desktop_set_view_only', { id, enabled: !viewOnly.value });
  } catch {
    if (id === current) stop('VNC_CLOSED');
  }
};

const openNativeWindow = async (mode: 'mini' | 'window', displayId?: number) => {
  const id = current;
  if (!connected.value || !id || windowPending.value) return;
  windowPending.value = true;
  windowError.value = false;
  const title =
    [
      ...new Set(
        [
          props.sessionRecord?.hostName,
          props.address,
          displayId != null ? `Display ${displayId + 1}` : undefined,
        ].filter(Boolean),
      ),
    ].join(' · ') || 'Desktop';
  try {
    const label = await invoke<string>('desktop_open_window', {
      sessionId: id,
      mode,
      title,
      displayId: displayId ?? null,
    });
    if (current !== id) return;
    if (displayId != null) {
      if (props.sessionRecord) {
        sessionStore.addDesktopDisplayWindow(props.sessionRecord.id, displayId, label);
      }
    } else {
      windowMode.value = mode;
      detachedLabel.value = label;
      if (props.sessionRecord) {
        sessionStore.setDesktopWindowMode(props.sessionRecord.id, mode, label);
      }
    }
  } catch {
    if (current === id) windowError.value = true;
  } finally {
    if (current === id) windowPending.value = false;
  }
};

type DesktopWindowEvent = { sessionId: string; windowLabel: string };

const restoreEmbedded = async ({ sessionId, windowLabel }: DesktopWindowEvent) => {
  if (sessionId !== current) return;
  if (props.sessionRecord) {
    sessionStore.removeDesktopDisplayWindow(props.sessionRecord.id, windowLabel);
  }
  if (detachedLabel.value !== windowLabel) return;
  detachedLabel.value = null;
  windowMode.value = 'embedded';
  windowError.value = false;
  await nextTick();
  if (sessionId === current && props.active && props.focusedPane && connected.value) {
    screen.value?.focus();
  }
};

const returnToWorkspace = async () => {
  const windowLabel = detachedLabel.value;
  const id = current;
  if (!windowLabel || !id || windowPending.value) return;
  windowPending.value = true;
  windowError.value = false;
  try {
    await invoke('desktop_return_to_workspace', { windowLabel, sessionId: id });
  } catch {
    if (id === current) windowError.value = true;
    return;
  } finally {
    if (id === current) windowPending.value = false;
  }
  await restoreEmbedded({ sessionId: id, windowLabel });
};

const recoverWindows = async () => {
  if (!isOhos) await invoke('desktop_recover_windows').catch(() => {});
};

const receive = async (id: string, data: ArrayBuffer) => {
  // A close can arrive before the native open has registered its session.
  if (new Uint8Array(data)[0] === 11) {
    if (current !== id || disposed) void invoke('desktop_close', { id }).catch(() => {});
    return;
  }
  if (id !== current || !screen.value) return;
  try {
    const packet = new DataView(data);
    switch (packet.getUint8(0)) {
      case 1:
        screen.value.init(packet.getUint16(1), packet.getUint16(3));
        pin.value = latin1(new Uint8Array(data, 5));
        pending.value = false;
        connected.value = true;
        termination.value = undefined;
        setup.value?.clearPassword();
        setup.value?.clearAccess();
        syncStoreStatus('connected');
        await nextTick();
        if (
          id === current &&
          props.active &&
          props.focusedPane &&
          windowMode.value === 'embedded'
        ) {
          screen.value?.focus();
        }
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
      case 8: {
        const info = JSON.parse(
          new TextDecoder().decode(new Uint8Array(data, 1)),
        ) as DesktopTerminationInfo;
        termination.value = info;
        if (id === current) stop('', info);
        return;
      }
      case 9: {
        const stats = JSON.parse(
          new TextDecoder().decode(new Uint8Array(data, 1)),
        ) as DesktopDiagnostics;
        diagnostics.value = stats;
        if (props.sessionRecord) sessionStore.setDesktopDiagnostics(props.sessionRecord.id, stats);
        // Both native loops wait for the primary view to consume each stats packet.
        break;
      }
      case 10: {
        const state = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 1))) as {
          viewOnly: boolean;
        };
        const gainedControl = viewOnly.value && !state.viewOnly;
        viewOnly.value = Boolean(state.viewOnly);
        changingMode.value = false;
        if (gainedControl && windowMode.value === 'embedded') {
          await nextTick();
          if (id === current && props.active && props.focusedPane) screen.value?.focus();
        }
        if (viewOnly.value) {
          resources.value.folder = false;
          resources.value.microphone = false;
        }
        if (props.sessionRecord) {
          sessionStore.setDesktopViewOnly(props.sessionRecord.id, viewOnly.value);
        }
        return;
      }
    }
    if (id === current) await invoke('desktop_input', { id, events: [{ kind: 'ack' }] });
  } catch (err) {
    if (id === current) stop(String(err).includes('VNC_SIZE') ? 'VNC_SIZE' : 'VNC_CLOSED');
  }
};

const connect = (target: Target, label: string) => {
  if (disposed || current || pending.value || connected.value) return;
  diagnostics.value = undefined;
  if (props.sessionRecord) sessionStore.setDesktopDiagnostics(props.sessionRecord.id, undefined);
  endpoint.value = label;
  rdp.value = target.protocol === 'rdp';
  const nextViewOnly = Boolean(target.viewOnly ?? target.preferences.viewOnly ?? viewOnly.value);
  viewOnly.value = nextViewOnly;
  if (props.sessionRecord) {
    sessionStore.setDesktopViewOnly(props.sessionRecord.id, nextViewOnly);
  }
  resources.value = {
    sound: target.preferences.sound,
    span: target.preferences.span,
    folder: !nextViewOnly && !!target.folder,
    microphone: !nextViewOnly && target.microphone,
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
  if (props.sessionRecord?.quickConnect)
    sessionStore.setDesktopTunnel(props.sessionRecord.id, target.sshSession ?? undefined);
  emit('title', target.name || label, label);
  const id = ulid();
  current = id;
  pending.value = true;
  termination.value = undefined;
  syncStoreStatus('connecting');
  if (!target.trust) error.value = '';
  const output = new Channel<ArrayBuffer>();
  output.onmessage = data => void receive(id, data);
  const effectiveTarget: Target = {
    ...target,
    preferences: { ...target.preferences, span: resources.value.span, viewOnly: nextViewOnly },
    viewOnly: nextViewOnly,
  };
  void invoke('desktop_open', { id, target: effectiveTarget, output })
    .then(() => {
      if (current === id) {
        stop(termination.value ? '' : 'VNC_CLOSED', termination.value);
      }
    })
    .catch(err => {
      if (current !== id) return;
      const code = err instanceof Error ? err.message : String(err);
      current = '';
      stop(code, terminationFromError(code));
    });
};

const isDetachedToNativeWindow = computed(() => connected.value && windowMode.value !== 'embedded');

onMounted(async () => {
  if (!isOhos && isTauri()) {
    const restore = ({ payload }: { payload: DesktopWindowEvent }) => {
      void restoreEmbedded(payload);
    };
    const subscriptions = await Promise.all(
      ['desktop-window-closed', 'desktop-window-returned'].map(name =>
        listen<DesktopWindowEvent>(name, restore).catch(() => undefined),
      ),
    );
    if (disposed) {
      subscriptions.forEach(stop => stop?.());
      return;
    }
    [unlistenClosed, unlistenReturned] = subscriptions;
  }
  ready.value = true;
});

// A freshly launched or restored tunnel is usable only after SSH authentication.
const ready = ref(false);
const tunnelStatus = computed(() => {
  const rec = props.sessionRecord;
  if (!rec?.profile.sshHostId) return 'connected';
  return (
    sessionStore.sshSessions.find(
      s => s.id === rec.parentSshSessionId && s.connection.id === rec.profile.sshHostId,
    )?.status ?? 'disconnected'
  );
});
// A replacement tunnel makes manual reconnect possible, never grants fresh consent.
watch(
  () => props.sessionRecord?.parentSshSessionId,
  (_next, old) => {
    if (old) autoConnect.value = false;
  },
);
watch([ready, tunnelStatus], ([mounted, status]) => {
  const rec = props.sessionRecord;
  if (
    !mounted ||
    !rec ||
    !autoConnect.value ||
    rec.restoreKind === 'takeover_paused' ||
    status === 'connecting'
  )
    return;
  // Consume the intent once, including on failure. A later status update must not retry.
  autoConnect.value = false;
  if (status !== 'connected') {
    stop('VNC_SSH');
    return;
  }
  const profile = rec.profile;
  if (!profile.keychainId && !(profile.protocol === 'vnc' && profile.preferences.rsa === 'off')) {
    syncStoreStatus('disconnected');
    return;
  }
  connect(
    {
      ...profile,
      sshSession: rec.parentSshSessionId ?? null,
      password: '',
      trust: null,
      microphone: false,
      folder: null,
      viewOnly: rec.viewOnly,
    },
    rec.effectiveEndpoint,
  );
});

defineExpose({
  connected,
  pending,
  viewOnly,
  stop: () => stop(),
  toggleViewOnly,
  openNativeWindow,
  returnToWorkspace,
  focus: () => {
    if (connected.value && windowMode.value === 'embedded') screen.value?.focus();
    else void setup.value?.focus();
  },
});
</script>
<template>
  <div class="flex flex-1 min-h-0 min-w-0 flex-col">
    <DesktopSetup
      v-show="!connected"
      ref="setup"
      :active="active && !connected"
      :initial-session="sessionRecord?.parentSshSessionId || initialSession"
      :initial-profile="sessionRecord?.profile"
      :initial-view-only="viewOnly"
      :locked-target="Boolean(sessionRecord && !sessionRecord.quickConnect)"
      :termination="termination"
      :pending="pending || (autoConnect && tunnelStatus === 'connecting')"
      :error="error"
      @clear="error = ''"
      @cancel="stop()"
      @connect="connect"
      @protocol="emit('protocol', $event)"
      @update:view-only="
        val => {
          viewOnly = val;
          if (sessionRecord) sessionStore.setDesktopViewOnly(sessionRecord.id, val);
        }
      "
    />
    <div v-if="isDetachedToNativeWindow" class="detached-placeholder">
      <AppWindow :size="24" aria-hidden="true" class="text-muted-foreground" />
      <p class="font-medium">{{ sessionRecord?.hostName || endpoint }}</p>
      <p class="text-xs text-muted-foreground">
        {{ $t(windowMode === 'mini' ? 'desktop.miniWindow' : 'desktop.moveToWindow') }}
        <template v-if="viewOnly"> · {{ $t('desktop.viewOnly') }}</template>
      </p>
      <p v-if="windowError" role="alert" class="text-xs text-destructive-text">
        {{ $t('desktop.windowError') }}
      </p>
      <div class="flex flex-wrap justify-center gap-2">
        <Button
          type="button"
          size="sm"
          :pending="windowPending"
          :disabled="windowPending"
          @click="returnToWorkspace"
        >
          {{ $t('desktop.returnToWorkspace') }}
        </Button>
        <Button type="button" size="sm" variant="outline" @click="recoverWindows">
          <RotateCcw :size="14" aria-hidden="true" />
          {{ $t('desktop.recoverWindows') }}
        </Button>
      </div>
    </div>
    <DesktopScreen
      ref="screen"
      :mode-target="modeTarget"
      :window-pending="windowPending"
      :window-error="windowError"
      :address="address"
      :focused-pane="focusedPane"
      :changing-mode="changingMode"
      :hidden="isDetachedToNativeWindow"
      :active="active && !isDetachedToNativeWindow"
      :connected="connected"
      :rdp="rdp"
      :session="current"
      :resources="resources"
      :endpoint="endpoint"
      :security="security"
      :pin="pin"
      :view-only="viewOnly"
      :diagnostics="diagnostics"
      :window-mode="windowMode"
      :host-id="sessionRecord?.hostId"
      :has-ssh-on-host="hasSshOnHost"
      :environment="sessionRecord?.environment"
      :route-summary="sessionRecord?.routeSummary"
      @input="input"
      @disconnect="stop()"
      @toggle-view-only="toggleViewOnly"
      @open-window="openNativeWindow"
      @return-to-workspace="returnToWorkspace"
      @recover-windows="recoverWindows"
      @open-same-host="emit('open-same-host', $event)"
    />
  </div>
</template>

<style scoped>
.detached-placeholder {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px;
  text-align: center;
  background: hsl(var(--surface));
}
</style>
