<script setup lang="ts">
import { useDesktopPopup } from './useDesktopPopup';
import { isOhos, touchTerminal, sandboxed, supportsRdpDevices } from '@/composables/usePlatform';
import { useDesktopTouch } from './touch';
import RemoteKeyboard from './remote-keyboard.vue';
import { useVaultStore } from '@/store/vaultStore';
import DesktopKeyboard from './keyboard.vue';
import {
  computed,
  nextTick,
  onBeforeUnmount,
  ref,
  shallowRef,
  watch,
  useTemplateRef,
  type ComponentPublicInstance,
} from 'vue';
import { useElementSize, useEventListener, useWindowFocus } from '@vueuse/core';
import { invoke } from '@tauri-apps/api/core';
import { useDisplays, type Display } from './display';
import TransferControls, { type Transfer } from './transfer.vue';
import {
  Activity,
  AppWindow,
  Clipboard,
  ExternalLink,
  Eye,
  Folder,
  FolderOpen,
  Hand,
  Keyboard,
  Maximize,
  Mic,
  MicOff,
  Minimize,
  PictureInPicture2,
  Plus,
  RotateCcw,
  ZoomOut,
  Terminal,
  Unplug,
  Volume2,
  Ellipsis,
  Signal,
} from 'lucide-vue-next';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { formatBytes } from '@/common/sftp';
import { isMac } from '@/common/terminalShortcuts';
import { useLang } from '@/lang';
import {
  createVncPresenter,
  drawFrame,
  keysym,
  scanCode,
  position,
  type InputEvent,
} from './protocol';
import type { DesktopDiagnostics } from './profiles';
import type { DesktopWindowMode } from '@/store/sessionStore';

const props = defineProps<{
  active: boolean;
  focusedPane: boolean;
  address?: string;
  modeTarget?: string;
  changingMode?: boolean;
  windowPending?: boolean;
  windowError?: boolean;
  hidden?: boolean;
  connected: boolean;
  endpoint: string;
  security: string;
  pin: string;
  rdp: boolean;
  session: string;
  resources: { span: boolean; sound: boolean; microphone: boolean; folder: boolean };
  viewOnly?: boolean;
  diagnostics?: DesktopDiagnostics;
  windowMode?: DesktopWindowMode;
  isDetachedWindow?: boolean;
  hostId?: string;
  hasSshOnHost?: boolean;
  environment?: string | null;
  routeSummary?: string;
  initialDisplayId?: number | null;
}>();
const emit = defineEmits<{
  input: [events: InputEvent[]];
  disconnect: [];
  'toggle-view-only': [];
  'open-window': [mode: 'mini' | 'window', displayId?: number];
  'return-to-workspace': [];
  'recover-windows': [];
  'open-same-host': [kind: 'ssh' | 'add-ssh' | 'files' | 'monitoring'];
}>();
const { t, locale } = useLang();
const canvas = shallowRef<HTMLCanvasElement | null>(null);
const viewport = useTemplateRef('viewport');
const width = ref(1);
const height = ref(1);
const scale = ref('fit');
const pan = ref(false);
const controlsOpen = ref(false);
const windowFocused = useWindowFocus();
const vault = useVaultStore();
const { width: availableWidth, height: availableHeight } = useElementSize(viewport);
const {
  displays,
  selected,
  area,
  selecting,
  selection,
  crop,
  full,
  switching,
  screenError,
  choose,
  draw,
  toggleFull,
  setDisplays: rawSetDisplays,
} = useDisplays(
  canvas,
  () => props.connected && props.active && !vault.workspaceLocked,
  () => props.resources.span,
);

const controlsVisible = computed(() => props.active && props.connected && !props.hidden);
const canDetach = isOhos && window.__ANYTERM_OHOS__ !== 'phone';
const {
  target: popup,
  focused: popupFocused,
  pending: popupPending,
  failed: popupFailed,
  open: openPopup,
  close: closePopup,
} = useDesktopPopup(
  () => props.connected && !vault.workspaceLocked,
  () => canvas.value?.focus({ preventScroll: true }),
  () => release(),
);
const interactive = computed(
  () => (props.active || !!popup.value) && props.connected && !vault.workspaceLocked,
);
const detach = (mode: 'window' | 'mini') => {
  controlsOpen.value = false;
  openPopup(mode);
};
const setDisplays = (layout: Display[]) => {
  rawSetDisplays(layout);
  if (props.initialDisplayId != null && layout.some(item => item.id === props.initialDisplayId)) {
    choose(String(props.initialDisplayId));
  }
};

const isViewOnly = computed(() => Boolean(props.viewOnly));
const viewWidth = computed(() => crop.value?.width ?? width.value);
const viewHeight = computed(() => crop.value?.height ?? height.value);
const keyboard = useTemplateRef<InstanceType<typeof RemoteKeyboard>>('keyboard');
const typing = ref(false);
// WKWebView can blur the input between a touch and the resulting click.
const dismissOnClick = ref(false);
const toggleKeyboard = (event: MouseEvent) => {
  const closing = typing.value || (event.detail > 0 && dismissOnClick.value);
  dismissOnClick.value = false;
  if (closing) {
    leavePane();
    focus();
    return;
  }
  typing.value = true;
  void nextTick(() => keyboard.value?.focus());
};
const sendTouch = (events: InputEvent[]) => {
  if (interactive.value && !isViewOnly.value && !document.hidden) emit('input', events);
};
const fit = computed(() =>
  Math.min(availableWidth.value / viewWidth.value, availableHeight.value / viewHeight.value),
);
const factor = computed<number>(() =>
  scale.value === 'fit'
    ? fit.value
    : scale.value === 'zoom'
      ? Math.max(fit.value, gestures.zoom.value)
      : 1,
);
const gestures = useDesktopTouch(viewport, canvas, scale, factor, fit, sendTouch);
const displaySize = computed(() => {
  const ratio = factor.value;
  return {
    box: {
      width: Math.floor(viewWidth.value * ratio) + 'px',
      height: Math.floor(viewHeight.value * ratio) + 'px',
    },
    surface: {
      left: -(crop.value?.x ?? 0) * ratio + 'px',
      top: -(crop.value?.y ?? 0) * ratio + 'px',
      width: width.value * ratio + 'px',
      height: height.value * ratio + 'px',
    },
    rectangle: selection.value
      ? {
          left: selection.value.x * ratio + 'px',
          top: selection.value.y * ratio + 'px',
          width: selection.value.width * ratio + 'px',
          height: selection.value.height * ratio + 'px',
        }
      : {},
  };
});
watch(scale, () => {
  pan.value = false;
});

watch(selected, () => {
  pan.value = false;
  viewport.value?.scrollTo(0, 0);
});
const changeDisplay = (value: string) => {
  release();
  if (value === 'select') {
    scale.value = 'fit';
    pan.value = false;
  }
  controlsOpen.value = false;
  choose(value);
};
const held = new Map<string, number>();
let inferredControl: string | undefined;
let buttons = 0;
let last = { x: 0, y: 0 };
let drag: { x: number; y: number } | undefined;
const endDrag = (): InputEvent[] => {
  drag = undefined;
  const pressed = buttons;
  buttons = 0;
  return pressed ? [{ kind: 'pointer', mask: 0, ...last }] : [];
};
const lostCapture = () => {
  const events = endDrag();
  if (events.length && props.connected && !isViewOnly.value) emit('input', events);
};
const release = () => {
  const events: InputEvent[] = Array.from(held, ([code, symbol]) => ({
    scan: scanCode(code),
    kind: 'key',
    keysym: symbol,
    down: false,
  }));
  held.clear();
  inferredControl = undefined;
  events.push(...endDrag(), ...gestures.endDrag());
  if (events.length && props.connected && !isViewOnly.value) emit('input', events);
};
const leavePane = () => {
  typing.value = false;
  release();
};
useEventListener(window, 'blur', leavePane);
useEventListener(document, 'visibilitychange', () => {
  if (document.hidden) leavePane();
});
watch(
  () => props.focusedPane,
  focused => {
    if (!focused) leavePane();
  },
);
watch(interactive, active => {
  if (!active) {
    canvas.value?.blur();
    leavePane();
  }
});

const key = (event: KeyboardEvent) => {
  if (!interactive.value) return;
  // WKWebView consumes the native Close Window accelerator while the canvas owns keys.
  if (
    props.isDetachedWindow &&
    isMac &&
    event.code === 'KeyW' &&
    event.metaKey &&
    event.shiftKey &&
    !event.altKey &&
    !event.ctrlKey
  ) {
    if (event.type === 'keydown' && !event.repeat) {
      release();
      emit('return-to-workspace');
    }
    return;
  }
  if (selecting.value) {
    if (event.code === 'Escape') choose('all');
    return;
  }
  if (event.code === 'Enter' && event.ctrlKey && event.altKey) {
    if (event.type === 'keydown' && !event.repeat) {
      release();
      if (popup.value) closePopup();
      else void toggleFull();
    }
    return;
  }
  if (event.code === 'KeyG' && event.ctrlKey && event.altKey) {
    canvas.value?.blur();
    controlsButton.value?.$el.focus();
    return;
  }
  if (isViewOnly.value) return;
  const down = event.type === 'keydown';
  const code = event.code || event.key;
  if (code === 'ControlLeft') inferredControl = undefined;
  const symbol = held.get(code) ?? (down ? keysym(event) : undefined);
  if (!symbol) return;
  const events: InputEvent[] = [];
  // A WebView can deliver a chord with modifier flags but no modifier keydown,
  // for example when keyboard focus changed while Control was held.
  if (
    down &&
    event.ctrlKey &&
    !code.startsWith('Control') &&
    !held.has('ControlLeft') &&
    !held.has('ControlRight')
  ) {
    held.set('ControlLeft', 0xffe3);
    inferredControl = code;
    events.push({ kind: 'key', keysym: 0xffe3, down: true, scan: scanCode('ControlLeft') });
  }
  if (down) held.set(code, symbol);
  else held.delete(code);
  events.push({ kind: 'key', keysym: symbol, down, scan: scanCode(code) });
  if (!down && inferredControl === code) {
    if (held.delete('ControlLeft'))
      events.push({ kind: 'key', keysym: 0xffe3, down: false, scan: scanCode('ControlLeft') });
    inferredControl = undefined;
  }
  emit('input', events);
};
const secureAttention = () => {
  if (isViewOnly.value) return;
  controlsOpen.value = false;
  const keys = [
    { keysym: 0xffe3, scan: 29 },
    { keysym: 0xffe9, scan: 56 },
    { keysym: 0xffff, scan: 0xe053 },
  ];
  emit(
    'input',
    [true, false].flatMap(down =>
      (down ? keys : [...keys].reverse()).map(key => ({ ...key, kind: 'key' as const, down })),
    ),
  );
  focus();
};
const pointer = (event: PointerEvent) => {
  if (!interactive.value || !canvas.value || !viewport.value) return;
  const area = viewport.value;
  if (event.type === 'pointerdown') {
    if (event.isTrusted && !canvas.value.hasPointerCapture(event.pointerId))
      canvas.value.setPointerCapture(event.pointerId);
    if (pan.value) drag = { x: event.clientX + area.scrollLeft, y: event.clientY + area.scrollTop };
    else if (!typing.value) canvas.value.focus({ preventScroll: true });
  }
  if (selecting.value) {
    draw(event);
    return;
  }
  if (pan.value) {
    if (drag) area.scrollTo(drag.x - event.clientX, drag.y - event.clientY);
    if (event.type === 'pointerup') drag = undefined;
    return;
  }
  if (event.pointerType === 'touch') return gestures.touch(event);
  if (isViewOnly.value) return;
  last = position(canvas.value, event);
  const reported = (event.buttons & 1) | ((event.buttons & 2) << 1) | ((event.buttons & 4) >> 1);
  // WKWebView can report buttons=0 throughout a captured drag. Only a real press can
  // start one. Keep its mask until release, cancellation, blur or loss of capture.
  if (event.type === 'pointerdown') buttons = reported | ([1, 2, 4][event.button] ?? 0);
  else if (event.type === 'pointerup') buttons = 0;
  else if (buttons && reported) buttons = reported;
  emit('input', [{ kind: 'pointer', mask: buttons, ...last }]);
};
const wheel = (event: WheelEvent) => {
  if (isViewOnly.value || selecting.value || pan.value || !interactive.value || !canvas.value)
    return;
  event.preventDefault();
  const point = position(canvas.value, event);
  const bit =
    Math.abs(event.deltaY) >= Math.abs(event.deltaX)
      ? event.deltaY < 0
        ? 8
        : 16
      : event.deltaX < 0
        ? 32
        : 64;
  emit('input', [
    { kind: 'pointer', mask: buttons | bit, ...point },
    { kind: 'pointer', mask: buttons, ...point },
  ]);
};

const controlsButton = useTemplateRef<InstanceType<typeof Button>>('controlsButton');
watch([full, controlsVisible], () => {
  controlsOpen.value = false;
});
watch(isViewOnly, () => {
  pan.value = false;
  if (selecting.value) choose('all');
  controlsOpen.value = false;
});
const togglePan = () => {
  pan.value = !pan.value;
  controlsOpen.value = false;
};
const foreground = computed(
  () =>
    interactive.value &&
    (popup.value ? popupFocused.value : props.focusedPane && windowFocused.value),
);
const muted = ref(false);
const micStatus = ref(0);
const setMicStatus = (value: number) => {
  micStatus.value = value;
};
watch(
  foreground,
  enabled => {
    if (props.connected && props.rdp) emit('input', [{ kind: 'active', enabled }]);
  },
  { flush: 'sync' },
);
const micLive = computed(
  () => foreground.value && props.resources.microphone && !muted.value && !isViewOnly.value,
);
watch(
  micLive,
  enabled => {
    if (props.connected && props.resources.microphone)
      emit('input', [{ kind: 'microphone', enabled }]);
  },
  { flush: 'sync' },
);
const emptyTransfer = (): Transfer => ({ state: 'idle', bytes: 0, files: false, receive: false });
const transfer = ref<Transfer>(emptyTransfer());
const transferring = computed(() => ['offered', 'receiving'].includes(transfer.value.state));
const setTransfer = (status: Transfer) => {
  transfer.value = status;
};
const sharing = ref(false);
const clipboardAvailable = ref(false);
const clipError = ref('');
const canShare = computed(() => foreground.value && sharing.value && !isViewOnly.value);
let revision = 0;
// Undefined means we still need a baseline. Null means the clipboard had no shareable text.
let previous: string | null | undefined;
let readingRevision: number | undefined;
const clipboardFailed = (reason = 'desktop.clipError') => {
  sharing.value = false;
  clipError.value = reason;
};
const setClipboardAvailable = (available: boolean) => {
  clipboardAvailable.value = available;
  if (!available && sharing.value) clipboardFailed('desktop.clipUnavailable');
};
const readClipboard = async (sendInitial: boolean) => {
  if (readingRevision === revision || !canShare.value) return;
  const current = revision;
  readingRevision = current;
  try {
    const text = await invoke<string | null>(
      touchTerminal ? 'read_terminal_clipboard' : 'desktop_read_text',
    );
    if (current !== revision || !canShare.value) return;
    if (text === null) {
      previous = null;
      return;
    }
    if (new TextEncoder().encode(text).length > 1048576) return clipboardFailed();
    if (text !== previous && (sendInitial || previous !== undefined)) {
      if (!props.rdp && /[\u0100-\uffff]/.test(text))
        return clipboardFailed('desktop.clipEncoding');
      emit('input', [{ kind: 'clipboard', text }]);
    }
    previous = text;
  } catch {
    if (current === revision) clipboardFailed();
  } finally {
    if (readingRevision === current) readingRevision = undefined;
  }
};
watch(
  [canShare, sharing],
  ([enabled], [wasEnabled, wasSharing], cleanup) => {
    if (enabled === wasEnabled) return;
    revision++;
    previous = undefined;
    if (props.connected) emit('input', [{ kind: 'sharing', enabled }]);
    if (!enabled || isOhos) return;
    // Only an explicit opt-in sends existing text. Refocusing establishes a new baseline.
    if (!touchTerminal || !wasSharing) void readClipboard(!wasSharing);
    // iOS pasteboard reads require a deliberate action. Never poll the device clipboard.
    if (touchTerminal) return;
    const interval = window.setInterval(() => void readClipboard(false), 600);
    cleanup(() => clearInterval(interval));
  },
  { flush: 'sync' },
);
watch(
  isViewOnly,
  blocked => {
    if (!blocked) return;
    // Entering view-only releases all held input and turns off sharing immediately.
    gestures.cancel();
    typing.value = false;
    drag = undefined;
    held.clear();
    inferredControl = undefined;
    buttons = 0;
    sharing.value = false;
    muted.value = true;
  },
  { flush: 'sync' },
);
const toggleClipboard = () => {
  if (isViewOnly.value) return;
  clipError.value = '';
  sharing.value = !sharing.value;
};
const clipboard = async (text: string) => {
  if (!canShare.value) return;

  if (text === previous) return;
  const current = ++revision;
  previous = text;
  try {
    await invoke('write_terminal_clipboard', { text });
  } catch {
    if (current === revision) clipboardFailed();
  }
};

const latencyLabel = computed(() =>
  props.diagnostics?.latencyMs != null
    ? `${props.diagnostics.latencyMs} ms`
    : t('desktop.unavailable'),
);
const transferRateLabel = computed(() =>
  props.diagnostics?.bytesPerSec != null
    ? `${formatBytes(props.diagnostics.bytesPerSec, locale.value)}/s`
    : t('desktop.unavailable'),
);
const fpsLabel = computed(() =>
  props.diagnostics?.fps != null ? `${props.diagnostics.fps}` : t('desktop.unavailable'),
);

let presenter: ReturnType<typeof createVncPresenter> | undefined;
onBeforeUnmount(() => presenter?.dispose());
const init = (w: number, h: number) => {
  presenter?.dispose();
  presenter = undefined;
  setDisplays([]);
  transfer.value = emptyTransfer();
  muted.value = screenError.value = false;
  micStatus.value = 0;
  scale.value = 'fit';
  const surface = canvas.value!;
  surface.width = width.value = w;
  surface.height = height.value = h;
  sharing.value = pan.value = false;
  clipboardAvailable.value = !props.rdp;
  clipError.value = '';
};
watch(
  () => props.connected,
  connected => {
    if (!connected && canvas.value) init(1, 1);
  },
);
// ArkWeb needs a new drawing context in the destination document. Keep
// painting the old canvas until the replacement is mounted, then copy it
// synchronously before exposing the new canvas to incoming frame deltas.
const bindCanvas = (element: Element | ComponentPublicInstance | null) => {
  if (!element || element === canvas.value) return;
  const surface = element as HTMLCanvasElement;
  const previous = canvas.value;
  if (presenter && props.connected) {
    presenter.bind(surface);
  } else if (previous && props.connected) {
    surface.width = previous.width;
    surface.height = previous.height;
    surface.getContext('2d', { alpha: false })?.drawImage(previous, 0, 0);
  }
  canvas.value = surface;
};
watch(popup, () => leavePane(), { flush: 'sync' });
const paint = (buffer: ArrayBuffer) => {
  const surface = canvas.value!;
  // RDP batches updates on the native decoded image. VNC needs the webview
  // surface for CopyRect and presents accumulated changes on the display clock.
  if (props.rdp) drawFrame(surface, buffer);
  else {
    presenter ??= createVncPresenter(surface);
    presenter.paint(buffer);
  }
  if (surface.width !== width.value || surface.height !== height.value) setDisplays([]);
  width.value = surface.width;
  height.value = surface.height;
};
const focus = () => canvas.value?.focus({ preventScroll: true });
const onControlsOpened = (event: Event) => {
  if (!touchTerminal) return;
  // WKWebView opens a native picker when Radix autofocuses the first select.
  event.preventDefault();
  if (event.target instanceof HTMLElement) {
    const menu = event.target.querySelector<HTMLElement>('.desktop-menu') ?? event.target;
    menu.focus({ preventScroll: true });
  }
};
const onControlsClosed = (event: Event) => {
  if (
    canvas.value?.ownerDocument.activeElement === canvas.value ||
    selecting.value ||
    pan.value ||
    !controlsVisible.value
  ) {
    event.preventDefault();
  }
};
defineExpose({
  setMicStatus,
  init,
  paint,
  setDisplays,
  setTransfer,
  clipboard,
  setClipboardAvailable,
  focus,
});
</script>

<template>
  <Teleport to="body" :disabled="!full">
    <section
      v-show="connected && !hidden && !vault.workspaceLocked"
      class="desktop"
      :class="{ full, 'touch-desktop': touchTerminal }"
      :data-view-only="isViewOnly"
    >
      <div v-if="popup" class="flex flex-1 items-center justify-center">
        <Button type="button" @click="closePopup">{{ $t('desktop.returnToWorkspace') }}</Button>
      </div>
      <Teleport :to="popup ?? 'body'" :disabled="!popup">
        <div v-if="popup" class="flex items-center justify-between gap-2 p-1">
          <span class="truncate text-xs">{{ isViewOnly ? $t('desktop.viewOnly') : endpoint }}</span>
          <Button size="sm" type="button" variant="outline" @click="closePopup">{{
            $t('desktop.returnToWorkspace')
          }}</Button>
        </div>
        <div ref="viewport" class="viewport" tabindex="-1" @dragover.prevent @drop.prevent.stop>
          <div class="crop" :style="displaySize.box">
            <canvas
              :key="popup ? 'popup' : 'workspace'"
              :ref="bindCanvas"
              :aria-label="$t('desktop.screen')"
              :aria-description="isViewOnly ? $t('desktop.viewOnlyActive') : $t('desktop.release')"
              data-desktop-input
              data-shortcut-input
              tabindex="0"
              :class="{ pan, selecting, 'view-only': isViewOnly }"
              :style="displaySize.surface"
              @keydown.stop.prevent="key"
              @keyup.stop.prevent="key"
              @paste.prevent.stop
              @drop.prevent.stop
              @blur="release"
              @pointerdown.prevent="pointer"
              @pointermove="pointer"
              @pointerup="pointer"
              @lostpointercapture="
                e => {
                  if (e.pointerType === 'touch' && !pan) gestures.lostCapture(e.pointerId);
                  else lostCapture();
                }
              "
              @pointercancel="
                release();
                if (selecting) choose('all');
              "
              @contextmenu.prevent
              @wheel="wheel"
            />
            <div v-if="selection" :style="displaySize.rectangle" class="selection" />
          </div>
        </div>
      </Teleport>
      <RemoteKeyboard
        v-if="typing && controlsVisible && !isViewOnly"
        ref="keyboard"
        @input="sendTouch"
        @hardware="key"
        @close="leavePane"
      />
      <div
        v-if="controlsVisible"
        class="desktop-actions"
        :class="{ floating: full }"
        role="group"
        :aria-label="endpoint || $t('desktop.toolbar')"
      >
        <div v-if="!full" class="desktop-destination" :title="endpoint">
          <span class="font-medium text-foreground">{{ rdp ? 'RDP' : 'VNC' }}</span>
          <span class="truncate">{{ address || endpoint }}</span>
        </div>
        <Teleport
          v-if="isViewOnly"
          :key="modeTarget"
          :to="modeTarget ?? 'body'"
          :disabled="full || !modeTarget"
          defer
        >
          <Button
            class="tab-read-only"
            :disabled="changingMode"
            size="sm"
            variant="ghost"
            data-testid="desktop-view-only-badge"
            :aria-label="$t('desktop.takeControl')"
            :title="$t('desktop.viewOnlyActive') + ' · ' + $t('desktop.takeControl')"
            @click="emit('toggle-view-only')"
          >
            <Eye :size="14" aria-hidden="true" />{{ $t('desktop.viewOnly') }}
          </Button>
        </Teleport>
        <DesktopKeyboard
          v-if="isOhos && !isViewOnly && !popup"
          :key="session"
          :active="foreground"
          :rdp="rdp"
          :sharing="canShare"
          @input="events => emit('input', events)"
        />
        <Button
          v-if="pan"
          variant="outline"
          size="icon-sm"
          :aria-label="$t('desktop.pan')"
          :title="$t('desktop.pan')"
          :aria-pressed="true"
          @click="togglePan"
        >
          <Hand :size="14" aria-hidden="true" />
        </Button>
        <Button
          v-if="resources.microphone"
          variant="outline"
          size="icon-sm"
          :disabled="isViewOnly"
          :aria-label="$t(muted ? 'desktop.unmute' : 'desktop.mute')"
          :title="$t(muted ? 'desktop.unmute' : 'desktop.mute')"
          :aria-pressed="micLive"
          @click="muted = !muted"
        >
          <component :is="micLive ? Mic : MicOff" :size="14" aria-hidden="true" />
        </Button>
        <Popover>
          <PopoverTrigger as-child>
            <Button
              variant="ghost"
              size="sm"
              class="latency"
              :aria-label="
                $t('desktop.diagnostics') + ' · ' + $t('desktop.latency') + ' ' + latencyLabel
              "
              :title="
                $t('desktop.diagnostics') + ' · ' + $t('desktop.latency') + ' ' + latencyLabel
              "
            >
              <Signal :size="13" aria-hidden="true" />
              <span v-if="diagnostics?.latencyMs != null">{{ latencyLabel }}</span>
            </Button>
          </PopoverTrigger>
          <PopoverContent
            :side="full ? 'bottom' : 'top'"
            align="end"
            :aria-label="$t('desktop.diagnostics')"
            class="text-xs"
          >
            <div class="flex items-baseline gap-2">
              <strong>{{ rdp ? 'RDP' : 'VNC' }}</strong>
              <span class="break-all">{{ endpoint }}</span>
            </div>
            <p v-if="environment || routeSummary" class="break-all text-muted-foreground">
              {{ [environment, routeSummary].filter(Boolean).join(' · ') }}
            </p>
            <p class="mt-1 text-muted-foreground">
              {{ viewWidth }} × {{ viewHeight }}
              <span v-if="security"> · {{ $t('desktop.' + security) }}</span>
              <Volume2
                v-if="resources.sound"
                class="inline"
                role="img"
                :aria-label="$t('desktop.sound')"
                :size="14"
              />
            </p>
            <details v-if="pin" class="mt-1 break-all">
              <summary class="cursor-pointer">SHA-256</summary>
              <code>{{ pin }}</code>
            </details>
            <div class="mt-2 grid gap-1 border-t border-border pt-2 tabular-nums">
              <span>{{ $t('desktop.latency') }}: {{ latencyLabel }}</span>
              <span>{{ $t('desktop.transferRate') }}: {{ transferRateLabel }}</span>
              <span>{{ $t('desktop.frameRate') }}: {{ fpsLabel }}</span>
            </div>
          </PopoverContent>
        </Popover>
        <Button
          v-if="touchTerminal && scale === 'zoom'"
          size="icon-sm"
          variant="ghost"
          :aria-label="$t('desktop.resetZoom')"
          @click="scale = 'fit'"
          ><ZoomOut :size="17"
        /></Button>
        <Button
          v-if="touchTerminal && !isOhos && !isViewOnly"
          size="icon-sm"
          variant="ghost"
          :aria-label="$t(typing ? 'desktop.hideKeyboard' : 'desktop.remoteKeyboard')"
          @pointerdown.prevent="dismissOnClick = typing"
          @pointercancel="dismissOnClick = false"
          @mousedown.prevent
          @click="toggleKeyboard"
          ><Keyboard :size="17"
        /></Button>
        <Button
          variant="ghost"
          size="icon-sm"
          :disabled="switching || !!popup"
          :data-exit-fullscreen="full ? '' : undefined"
          :aria-label="$t(full ? 'desktop.exitFull' : 'desktop.full')"
          :title="$t(full ? 'desktop.exitFull' : 'desktop.full') + ' · Ctrl + Alt + Enter'"
          @click="toggleFull"
        >
          <component :is="full ? Minimize : Maximize" :size="15" aria-hidden="true" />
        </Button>
        <Popover v-model:open="controlsOpen">
          <PopoverTrigger as-child>
            <Button
              ref="controlsButton"
              size="icon-sm"
              variant="ghost"
              :aria-label="$t('desktop.toolbar')"
              :title="$t('desktop.toolbar') + ' · ' + $t('desktop.release')"
            >
              <Ellipsis :size="17" aria-hidden="true" />
            </Button>
          </PopoverTrigger>
          <PopoverContent
            align="end"
            :side="full ? 'bottom' : 'top'"
            :aria-label="$t('desktop.toolbar')"
            class="desktop-menu"
            :class="{ 'touch-menu': touchTerminal }"
            tabindex="-1"
            @open-auto-focus="onControlsOpened"
            @close-auto-focus="onControlsClosed"
          >
            <div class="control-group">
              <select
                class="ui-field display"
                :aria-label="$t('desktop.display')"
                :value="selecting ? 'select' : selected"
                @change="changeDisplay(($event.target as HTMLSelectElement).value)"
              >
                <option value="all">{{ $t('desktop.all') }}</option>
                <option v-for="(item, index) in displays" :key="item.id" :value="String(item.id)">
                  {{ $t('desktop.monitor', { n: index + 1 }) }} · {{ item.width }} ×
                  {{ item.height }}
                </option>
                <option v-if="area" value="custom">{{ $t('desktop.custom') }}</option>
                <option value="select">{{ $t('desktop.selectArea') }}</option>
              </select>
              <SegmentedControl
                v-model="scale"
                :aria-label="$t('desktop.scale')"
                :options="[
                  { id: 'fit', label: $t('desktop.fit') },
                  { id: 'actual', label: '1:1' },
                ]"
              />
              <Button
                v-if="scale === 'actual'"
                variant="outline"
                size="icon-sm"
                :aria-label="$t('desktop.pan')"
                :title="$t('desktop.pan')"
                :aria-pressed="pan"
                @click="togglePan"
              >
                <Hand :size="14" aria-hidden="true" />
              </Button>
            </div>
            <div class="control-group">
              <Button
                v-if="!isViewOnly"
                :disabled="changingMode"
                size="sm"
                variant="ghost"
                @click="emit('toggle-view-only')"
              >
                <Eye :size="14" aria-hidden="true" /> {{ $t('desktop.switchToViewOnly') }}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                :disabled="isViewOnly"
                :aria-label="$t('desktop.secureAttention')"
                :title="$t('desktop.secureAttention')"
                @click="secureAttention"
              >
                <Keyboard :size="15" aria-hidden="true" /> {{ $t('desktop.secureAttention') }}
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!clipboardAvailable || transferring || isViewOnly"
                :aria-pressed="sharing"
                :title="
                  $t(
                    isViewOnly
                      ? 'desktop.errors.DESKTOP_VIEW_ONLY'
                      : clipboardAvailable
                        ? isOhos
                          ? 'desktop.ohosSharing'
                          : 'desktop.clipHint'
                        : 'desktop.clipUnavailable',
                  )
                "
                @click="toggleClipboard"
              >
                <Clipboard :size="14" aria-hidden="true" /> {{ $t('desktop.clipboard') }}
              </Button>
              <TransferControls
                v-if="rdp && connected && supportsRdpDevices"
                :key="session"
                :session="session"
                :active="active"
                :available="clipboardAvailable && !isViewOnly"
                :transfer="transfer"
                @pause="
                  sharing = false;
                  clipError = '';
                "
                @focus="focus"
                @input="emit('input', $event)"
              />
            </div>
            <div v-if="hostId && !isDetachedWindow" class="control-group same-host">
              <Button
                v-if="hasSshOnHost"
                type="button"
                size="sm"
                variant="ghost"
                :title="$t('desktop.sameHostSsh')"
                @click="emit('open-same-host', 'ssh')"
              >
                <Terminal :size="13" aria-hidden="true" />
                {{ $t('desktop.sameHostSsh') }}
              </Button>
              <Button
                v-else
                type="button"
                size="sm"
                variant="ghost"
                :title="$t('desktop.addHostSsh')"
                @click="emit('open-same-host', 'add-ssh')"
              >
                <Plus :size="13" aria-hidden="true" />
                {{ $t('desktop.addHostSsh') }}
              </Button>
              <Button
                v-if="hasSshOnHost"
                type="button"
                size="sm"
                variant="ghost"
                :title="$t('desktop.sameHostFiles')"
                @click="emit('open-same-host', 'files')"
              >
                <Folder :size="13" aria-hidden="true" />
                {{ $t('desktop.sameHostFiles') }}
              </Button>
              <Button
                v-if="hasSshOnHost"
                type="button"
                size="sm"
                variant="ghost"
                :title="$t('desktop.sameHostMonitoring')"
                @click="emit('open-same-host', 'monitoring')"
              >
                <Activity :size="13" aria-hidden="true" />
                {{ $t('desktop.sameHostMonitoring') }}
              </Button>
            </div>
            <div v-if="canDetach && !popup" class="control-group">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                :disabled="popupPending"
                @click="detach('window')"
              >
                <AppWindow :size="15" aria-hidden="true" /> {{ $t('desktop.moveToWindow') }}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                :disabled="popupPending"
                @click="detach('mini')"
              >
                <PictureInPicture2 :size="14" aria-hidden="true" /> {{ $t('desktop.miniWindow') }}
              </Button>
            </div>
            <div class="control-group">
              <DropdownMenu v-if="!sandboxed && !isDetachedWindow">
                <DropdownMenuTrigger as-child>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    :pending="windowPending"
                    :disabled="windowPending"
                    :aria-label="$t('desktop.moveToWindow')"
                    :title="$t('desktop.moveToWindow')"
                  >
                    <AppWindow :size="15" aria-hidden="true" /> {{ $t('desktop.moveToWindow') }}
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem @select="emit('open-window', 'mini')">
                    <PictureInPicture2 :size="14" aria-hidden="true" />
                    {{ $t('desktop.miniWindow') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem @select="emit('open-window', 'window')">
                    <ExternalLink :size="14" aria-hidden="true" />
                    {{ $t('desktop.moveToWindow') }}
                  </DropdownMenuItem>
                  <template v-if="displays.length > 1">
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      v-for="(item, index) in displays"
                      :key="item.id"
                      @select="emit('open-window', 'window', item.id)"
                    >
                      <ExternalLink :size="14" aria-hidden="true" />
                      {{ $t('desktop.separateDisplayWindow', { index: index + 1 }) }}
                    </DropdownMenuItem>
                  </template>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem @select="emit('recover-windows')">
                    <RotateCcw :size="14" aria-hidden="true" />
                    {{ $t('desktop.recoverWindows') }}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
              <template v-else-if="isDetachedWindow">
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  :disabled="windowPending"
                  @click="emit('open-window', windowMode === 'mini' ? 'window' : 'mini')"
                >
                  {{ $t(windowMode === 'mini' ? 'desktop.moveToWindow' : 'desktop.miniWindow') }}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  :disabled="windowPending"
                  @click="emit('return-to-workspace')"
                >
                  {{ $t('desktop.returnToWorkspace') }}
                </Button>
              </template>
              <Button
                variant="ghost"
                size="sm"
                :aria-label="$t('desktop.disconnect')"
                :title="$t('desktop.disconnect')"
                @click="emit('disconnect')"
              >
                <Unplug :size="15" aria-hidden="true" /> {{ $t('desktop.disconnect') }}
              </Button>
            </div>
            <p class="px-2 pt-2 text-xs text-muted-foreground">
              {{ $t(touchTerminal ? 'desktop.gestures' : 'desktop.release') }}
            </p>
          </PopoverContent>
        </Popover>
      </div>
      <div
        v-if="
          selecting ||
          screenError ||
          windowError ||
          popupFailed ||
          security === 'plain' ||
          resources.microphone ||
          resources.folder ||
          transfer.state !== 'idle' ||
          clipError ||
          sharing
        "
        class="desktop-notice"
      >
        <span v-if="security === 'plain'" class="text-status-warning">{{
          $t('desktop.plain')
        }}</span>
        <span v-if="windowError || popupFailed" role="alert" class="text-destructive-text">{{
          $t('desktop.windowError')
        }}</span>
        <span v-if="selecting" role="status">{{ $t('desktop.selectHint') }}</span>
        <span v-else-if="screenError" role="alert" class="text-destructive-text">{{
          $t('desktop.screenError')
        }}</span>
        <span
          v-if="resources.microphone"
          :class="{ 'text-destructive-text': micLive && micStatus === 2 }"
          role="status"
          >{{
            $t(
              !micLive
                ? 'desktop.micPaused'
                : micStatus === 1
                  ? 'desktop.micLive'
                  : micStatus === 2
                    ? 'desktop.micError'
                    : 'desktop.micReady',
            )
          }}</span
        >
        <span v-if="resources.folder"
          ><FolderOpen class="inline" :size="13" aria-hidden="true" />
          {{ $t('desktop.shared') }}</span
        >
        <span v-if="transfer.state !== 'idle'" role="status" class="tabular-nums">{{
          $t(
            'desktop.transfer.' +
              (isOhos && transfer.state === 'saved' ? 'exported' : transfer.state),
            { mb: (transfer.bytes / 1048576).toFixed(1) },
          )
        }}</span>
        <span v-if="clipError" class="text-destructive-text" role="alert">{{ $t(clipError) }}</span>
        <span v-else-if="sharing" role="status">{{
          $t(isOhos ? 'desktop.ohosSharing' : rdp ? 'desktop.rdpSharing' : 'desktop.sharing')
        }}</span>
      </div>
    </section>
  </Teleport>
</template>

<style scoped>
.text-status-warning {
  color: hsl(var(--status-warning));
}
.desktop {
  position: relative;
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}
.tab-read-only {
  height: 22px;
  gap: 4px;
  padding-inline: 5px;
  white-space: nowrap;
  font-size: 11px;
  background: hsl(var(--status-warning) / 0.14);
}
.desktop-actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: 3px;
  height: 24px;
  padding-inline: 10px 4px;
  border-top: 1px solid hsl(var(--border));
  color: hsl(var(--muted-foreground));
  background: hsl(var(--chrome));
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
html[data-mobile] .desktop-actions {
  height: auto;
  min-height: 44px;
  flex-wrap: wrap;
  padding-block: 2px;
}
html[data-mobile] .desktop-actions > .ui-button {
  height: 40px;
  min-width: 40px;
}
.desktop-actions > .ui-button {
  flex: none;
  height: 22px;
  border-radius: 4px;
}
.desktop-destination {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  margin-inline-end: auto;
  white-space: nowrap;
}
.desktop-actions.floating:not(:has(.tab-read-only)) {
  padding-inline: 4px;
}
.desktop-actions.floating {
  position: absolute;
  inset: 6px auto auto 50%;
  transform: translateX(-50%);
  z-index: 1;
  border-radius: var(--radius);
  background: hsl(var(--background));
  box-shadow: var(--tabs-pill-shadow);
}
.latency {
  min-width: 68px;
  padding-inline: 3px;
  gap: 4px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  color: hsl(var(--muted-foreground));
}
.desktop-menu[data-state='closed'] {
  pointer-events: none;
}

.desktop-menu {
  width: min(310px, calc(100vw - 16px));
  max-height: var(--radix-popover-content-available-height);
  overflow: auto;
  padding: 8px;
}
.control-group {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px;
}
.touch-menu .control-group :deep(button),
.touch-menu .display {
  min-width: 44px;
  min-height: 44px;
}
.touch-menu .control-group :deep(.segmented) {
  height: auto;
}
.control-group :deep(.ui-button) {
  gap: 7px;
}
.control-group:not(.same-host) > .ui-button:not([aria-pressed]) {
  flex-basis: 100%;
  justify-content: flex-start;
}
.control-group > .ui-button[aria-pressed='true'] {
  background: var(--list-active-bg);
}
.control-group + .control-group {
  border-top: 1px solid hsl(var(--border));
  margin-top: 6px;
  padding-top: 6px;
}
.full .desktop-notice {
  bottom: 6px;
}
.desktop-notice {
  position: absolute;
  bottom: 30px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  width: max-content;
  max-width: 96%;
  pointer-events: none;
  font-size: 12px;
  padding: 4px 8px;
  border-radius: var(--radius);
  background: hsl(var(--background));
}
.viewport {
  display: flex;
  overflow: auto;
  flex: 1;
  min-height: 0;
  background: hsl(var(--surface));
  outline: none;
}
.full {
  position: fixed;
  inset: 0;
  z-index: 40;
  background: hsl(var(--background));
}
.display {
  min-width: 0;
  flex: 1;
  height: 28px;
  border: 1px solid hsl(var(--input));
  border-radius: calc(var(--radius) - 2px);
  background: hsl(var(--background));
  padding: 0 6px;
}
.crop {
  position: relative;
  flex: none;
  overflow: clip;
  margin: auto;
}
.crop:has(canvas:focus-visible) {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}
canvas {
  display: block;
  position: absolute;
  max-width: none;
  touch-action: none;
  outline: none;
}
canvas.view-only:not(.pan):not(.selecting) {
  cursor: default;
}
canvas:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}
canvas.selecting {
  cursor: crosshair;
}
.selection {
  position: absolute;
  pointer-events: none;
  border: 2px solid hsl(var(--primary));
  box-shadow: 0 0 0 100vmax rgb(0 0 0 / 42%);
}
canvas.pan {
  cursor: grab;
}
canvas.pan:active {
  cursor: grabbing;
}
.touch-desktop .desktop-actions {
  /* 44px touch target plus the top divider. */
  height: 45px;
  padding-inline: 6px;
  gap: 0;
}
.touch-desktop .desktop-actions > .ui-button {
  min-width: 44px;
  height: 44px;
}
.touch-desktop .viewport {
  overscroll-behavior: none;
  -webkit-touch-callout: none;
  user-select: none;
}
.touch-desktop.full {
  top: var(--visual-top, 0);
  bottom: auto;
  height: min(100dvh, var(--visual-height, 100dvh));
  padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom)
    env(safe-area-inset-left);
}
.touch-desktop.full .desktop-actions {
  top: calc(env(safe-area-inset-top) + 4px);
}
</style>
