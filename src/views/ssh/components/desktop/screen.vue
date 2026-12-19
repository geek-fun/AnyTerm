<script setup lang="ts">
import { computed, ref, watch, useTemplateRef } from 'vue';
import { useElementSize, useEventListener, useWindowFocus } from '@vueuse/core';
import { invoke } from '@tauri-apps/api/core';
import { useDisplays } from './display';
import TransferControls, { type Transfer } from './transfer.vue';
import {
  Clipboard,
  Hand,
  Unplug,
  Keyboard,
  Maximize,
  Minimize,
  Mic,
  MicOff,
  FolderOpen,
  Volume2,
  ChevronDown,
} from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { drawFrame, keysym, scanCode, position, type InputEvent } from './protocol';

const props = defineProps<{
  active: boolean;
  connected: boolean;
  endpoint: string;
  security: string;
  pin: string;
  rdp: boolean;
  session: string;
  resources: { span: boolean; sound: boolean; microphone: boolean; folder: boolean };
}>();
const emit = defineEmits<{ input: [events: InputEvent[]]; disconnect: [] }>();
const canvas = useTemplateRef('canvas');
const viewport = useTemplateRef('viewport');
const width = ref(1);
const height = ref(1);
const scale = ref('fit');
const pan = ref(false);
const focused = ref(false);
const windowFocused = useWindowFocus();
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
  setDisplays,
} = useDisplays(
  canvas,
  () => props.connected && props.active,
  () => props.resources.span,
);
const viewWidth = computed(() => crop.value?.width ?? width.value);
const viewHeight = computed(() => crop.value?.height ?? height.value);
const displaySize = computed(() => {
  const factor =
    scale.value === 'fit'
      ? Math.min(availableWidth.value / viewWidth.value, availableHeight.value / viewHeight.value)
      : 1;
  return {
    box: {
      width: Math.floor(viewWidth.value * factor) + 'px',
      height: Math.floor(viewHeight.value * factor) + 'px',
    },
    surface: {
      left: -(crop.value?.x ?? 0) * factor + 'px',
      top: -(crop.value?.y ?? 0) * factor + 'px',
      width: width.value * factor + 'px',
      height: height.value * factor + 'px',
    },
    rectangle: selection.value
      ? {
          left: selection.value.x * factor + 'px',
          top: selection.value.y * factor + 'px',
          width: selection.value.width * factor + 'px',
          height: selection.value.height * factor + 'px',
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
  choose(value);
};
const held = new Map<string, number>();
let buttons = 0;
let last = { x: 0, y: 0 };
let drag: { x: number; y: number } | undefined;
const release = () => {
  drag = undefined;
  const events: InputEvent[] = Array.from(held, ([code, symbol]) => ({
    scan: scanCode(code),
    kind: 'key',
    keysym: symbol,
    down: false,
  }));
  held.clear();
  if (buttons) events.push({ kind: 'pointer', mask: 0, ...last });
  buttons = 0;
  if (events.length && props.connected) emit('input', events);
};
const blur = () => {
  focused.value = false;
  release();
};
useEventListener(window, 'blur', release);
watch(
  () => props.active && props.connected,
  active => {
    if (!active) {
      canvas.value?.blur();
      blur();
    }
  },
);

const key = (event: KeyboardEvent) => {
  if (!props.active || !props.connected) return;
  if (selecting.value) {
    if (event.code === 'Escape') choose('all');
    return;
  }
  if (event.code === 'Enter' && event.ctrlKey && event.altKey) {
    if (event.type === 'keydown' && !event.repeat) {
      release();
      void toggleFull();
    }
    return;
  }
  if (event.code === 'KeyG' && event.ctrlKey && event.altKey) {
    canvas.value?.blur();
    viewport.value?.focus();
    return;
  }
  const down = event.type === 'keydown';
  const code = event.code || event.key;
  const symbol = held.get(code) ?? (down ? keysym(event) : undefined);
  if (!symbol) return;
  if (down) held.set(code, symbol);
  else held.delete(code);
  emit('input', [{ kind: 'key', keysym: symbol, down, scan: scanCode(code) }]);
};
const secureAttention = () => {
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
  if (!props.active || !props.connected || !canvas.value || !viewport.value) return;
  const area = viewport.value;
  if (event.type === 'pointerdown') {
    canvas.value.setPointerCapture(event.pointerId);
    if (pan.value) drag = { x: event.clientX + area.scrollLeft, y: event.clientY + area.scrollTop };
    else canvas.value.focus({ preventScroll: true });
  }
  if (selecting.value) {
    draw(event);
    return;
  }
  if (pan.value) {
    if (drag) area.scrollTo(drag.x - event.clientX, drag.y - event.clientY);
    if (!event.buttons) drag = undefined;
    return;
  }
  last = position(canvas.value, event);
  buttons = (event.buttons & 1) | ((event.buttons & 2) << 1) | ((event.buttons & 4) >> 1);
  emit('input', [{ kind: 'pointer', mask: buttons, ...last }]);
};
const wheel = (event: WheelEvent) => {
  if (selecting.value || pan.value || !props.active || !props.connected || !canvas.value) return;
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

const toolbarPinned = ref(false);
watch(full, () => {
  toolbarPinned.value = false;
});
const muted = ref(false);
const micStatus = ref(0);
const setMicStatus = (value: number) => {
  micStatus.value = value;
};
watch(
  () => props.active && props.connected && windowFocused.value,
  enabled => {
    if (props.connected && props.rdp) emit('input', [{ kind: 'active', enabled }]);
  },
  { flush: 'sync' },
);
const micLive = computed(
  () =>
    props.connected &&
    props.active &&
    windowFocused.value &&
    props.resources.microphone &&
    !muted.value,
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
const canShare = computed(
  () => props.connected && props.active && sharing.value && windowFocused.value,
);
let revision = 0;
let previous: string | undefined;
let reading = false;
const clipboardFailed = (reason = 'desktop.clipError') => {
  sharing.value = false;
  clipError.value = reason;
};
const setClipboardAvailable = (available: boolean) => {
  clipboardAvailable.value = available;
  if (!available && sharing.value) clipboardFailed('desktop.clipUnavailable');
};
const readClipboard = async (sendInitial: boolean) => {
  if (reading || !canShare.value) return;
  reading = true;
  const current = revision;
  try {
    const text = await invoke<string | null>('desktop_read_text');
    if (text === null) return;
    if (current !== revision || !canShare.value) return;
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
    reading = false;
  }
};
watch(
  canShare,
  (enabled, _, cleanup) => {
    revision++;
    previous = undefined;
    if (props.connected) emit('input', [{ kind: 'sharing', enabled }]);
    if (!enabled) return;
    const interval = window.setInterval(() => void readClipboard(false), 600);
    cleanup(() => clearInterval(interval));
  },
  { flush: 'sync' },
);
const toggleClipboard = () => {
  clipError.value = '';
  sharing.value = !sharing.value;
  if (sharing.value) void readClipboard(true);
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
const init = (w: number, h: number) => {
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
const paint = (buffer: ArrayBuffer) => {
  const surface = canvas.value!;
  drawFrame(surface, buffer);
  if (surface.width !== width.value || surface.height !== height.value) setDisplays([]);
  width.value = surface.width;
  height.value = surface.height;
};
const focus = () => canvas.value?.focus({ preventScroll: true });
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
  <Teleport to="body" :disabled="!full"
    ><section v-show="connected" class="desktop" :class="{ full }">
      <Button
        v-if="full"
        variant="outline"
        size="icon-sm"
        class="reveal"
        :aria-label="$t('desktop.toolbar')"
        :aria-expanded="toolbarPinned"
        @click="toolbarPinned = !toolbarPinned"
      >
        <ChevronDown :class="{ 'rotate-180': toolbarPinned }" :size="14" aria-hidden="true" />
      </Button>
      <div class="toolbar" :class="{ pinned: toolbarPinned }">
        <span class="font-medium">{{ rdp ? 'RDP' : 'VNC' }}</span>
        <strong class="min-w-0 max-w-48 truncate" :title="endpoint">{{ endpoint }}</strong>
        <span
          :title="pin ? 'SHA-256 ' + pin : undefined"
          :class="security === 'plain' ? 'text-status-warning' : 'text-muted-foreground'"
          >{{ $t('desktop.' + security) }}</span
        >
        <span class="mr-auto tabular-nums text-muted-foreground"
          >{{ viewWidth }} × {{ viewHeight }}</span
        >
        <Volume2 v-if="resources.sound" role="img" :aria-label="$t('desktop.sound')" :size="14" />
        <FolderOpen
          v-if="resources.folder"
          role="img"
          :aria-label="$t('desktop.shared')"
          :size="14"
        />
        <Button
          v-if="resources.microphone"
          variant="outline"
          size="icon-sm"
          :aria-label="$t(muted ? 'desktop.unmute' : 'desktop.mute')"
          :title="$t(muted ? 'desktop.unmute' : 'desktop.mute')"
          :aria-pressed="micLive"
          @click="muted = !muted"
        >
          <component :is="micLive ? Mic : MicOff" :size="14" aria-hidden="true" />
        </Button>
        <select
          class="ui-field display"
          :aria-label="$t('desktop.display')"
          :value="selecting ? 'select' : selected"
          @change="changeDisplay(($event.target as HTMLSelectElement).value)"
        >
          <option value="all">{{ $t('desktop.all') }}</option>
          <option v-for="(item, index) in displays" :key="item.id" :value="String(item.id)">
            {{ $t('desktop.monitor', { n: index + 1 }) }} · {{ item.width }} × {{ item.height }}
          </option>
          <option v-if="area" value="custom">{{ $t('desktop.custom') }}</option>
          <option value="select">{{ $t('desktop.selectArea') }}</option>
        </select>
        <Button
          variant="ghost"
          size="icon-sm"
          :disabled="switching"
          :aria-label="$t(full ? 'desktop.exitFull' : 'desktop.full')"
          :title="$t(full ? 'desktop.exitFull' : 'desktop.full') + ' · Ctrl + Alt + Enter'"
          @click="toggleFull"
        >
          <component :is="full ? Minimize : Maximize" :size="15" aria-hidden="true" />
        </Button>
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
          @click="pan = !pan"
        >
          <Hand :size="14" aria-hidden="true" />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          :aria-label="$t('desktop.secureAttention')"
          :title="$t('desktop.secureAttention')"
          @click="secureAttention"
        >
          <Keyboard :size="15" aria-hidden="true" />
        </Button>
        <Button
          variant="outline"
          size="sm"
          :disabled="!clipboardAvailable || transferring"
          :aria-pressed="sharing"
          :title="$t(clipboardAvailable ? 'desktop.clipHint' : 'desktop.clipUnavailable')"
          @click="toggleClipboard"
        >
          <Clipboard :size="14" aria-hidden="true" /> {{ $t('desktop.clipboard') }}
        </Button>
        <TransferControls
          v-if="rdp && connected"
          :key="session"
          :session="session"
          :active="active"
          :available="clipboardAvailable"
          :transfer="transfer"
          @pause="
            sharing = false;
            clipError = '';
          "
          @focus="focus"
          @input="emit('input', $event)"
        />
        <Button
          variant="ghost"
          size="icon-sm"
          :aria-label="$t('desktop.disconnect')"
          :title="$t('desktop.disconnect')"
          @click="emit('disconnect')"
        >
          <Unplug :size="15" aria-hidden="true" />
        </Button>
      </div>
      <div ref="viewport" class="viewport" tabindex="-1">
        <div class="crop" :style="displaySize.box">
          <canvas
            ref="canvas"
            :aria-label="$t('desktop.screen')"
            data-desktop-input
            data-shortcut-input
            tabindex="0"
            :class="{ pan, selecting }"
            :style="displaySize.surface"
            @keydown.stop.prevent="key"
            @keyup.stop.prevent="key"
            @focus="focused = true"
            @blur="blur"
            @pointerdown.prevent="pointer"
            @pointermove="pointer"
            @pointerup="pointer"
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
      <footer class="flex flex-wrap justify-between gap-1 px-3 py-1 text-xs text-muted-foreground">
        <span v-if="selecting" role="status">{{ $t('desktop.selectHint') }}</span>
        <span v-else-if="screenError" role="alert" class="text-destructive-text">{{
          $t('desktop.screenError')
        }}</span>
        <span v-else>{{ $t(focused ? 'desktop.release' : 'desktop.capture') }}</span>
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
        <span v-if="resources.folder">{{ $t('desktop.shared') }}</span>
        <span v-if="transfer.state !== 'idle'" role="status" class="tabular-nums">{{
          $t('desktop.transfer.' + transfer.state, { mb: (transfer.bytes / 1048576).toFixed(1) })
        }}</span>
        <span v-if="clipError" class="text-destructive-text" role="alert">{{ $t(clipError) }}</span>
        <span v-else-if="sharing" role="status">{{
          $t(rdp ? 'desktop.rdpSharing' : 'desktop.sharing')
        }}</span>
      </footer>
    </section></Teleport
  >
</template>

<style scoped>
.text-status-warning {
  color: hsl(var(--status-warning));
}
.desktop {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}
.toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  font-size: 12px;
}
.toolbar button[aria-pressed='true'] {
  background: var(--list-active-bg);
  color: hsl(var(--foreground));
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
.full .toolbar,
.full footer {
  position: absolute;
  inset: 0 0 auto;
  z-index: 1;
  background: hsl(var(--background));
}
.full .reveal {
  position: absolute;
  right: 8px;
  top: 6px;
  z-index: 2;
  background: hsl(var(--background));
}
.full .toolbar {
  padding-right: 44px;
}
.full .toolbar:not(.pinned):not(:hover):not(:focus-within):not(:has([aria-expanded='true'])) {
  transform: translateY(calc(4px - 100%));
}
.full footer {
  inset: auto 0 0;
  pointer-events: none;
}
.full:not(:has(.toolbar.pinned, .toolbar:hover, .toolbar:focus-within)) footer:not(:has([role])) {
  visibility: hidden;
}
.display {
  min-width: 0;
  max-width: 130px;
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
</style>
