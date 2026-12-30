import { isOhos, touchTerminal } from '@/composables/usePlatform';
import { invoke } from '@tauri-apps/api/core';
import { computed, nextTick, onBeforeUnmount, ref, watch, type Ref } from 'vue';
import { getCurrentWindow, availableMonitors } from '@tauri-apps/api/window';
import { PhysicalPosition, PhysicalSize } from '@tauri-apps/api/dpi';
import { position } from './protocol';

export type Display = { id: number; x: number; y: number; width: number; height: number };
type Point = Pick<Display, 'x' | 'y'>;

export const useDisplays = (
  canvas: Readonly<Ref<HTMLCanvasElement | null>>,
  active: () => boolean,
  span: () => boolean,
) => {
  const displays = ref<Display[]>([]);
  const selected = ref('all');
  const area = ref<Display>();
  const selecting = ref(false);
  const full = ref(false);
  const switching = ref(false);
  const screenError = ref(false);
  const selection = ref<Display>();
  let disposed = false;
  let start: Point | undefined;
  let restore: (() => Promise<void>) | undefined;
  const crop = computed(() =>
    selected.value === 'custom'
      ? area.value
      : displays.value.find(d => String(d.id) === selected.value),
  );
  const reset = () => {
    start = undefined;
    area.value = selection.value = undefined;
    selected.value = 'all';
    selecting.value = false;
  };
  const setDisplays = (layout: Display[]) => {
    reset();
    displays.value = layout;
  };
  const choose = (value: string) => {
    selecting.value = value === 'select';
    selected.value = selecting.value ? 'all' : value;
    start = selection.value = undefined;
    void nextTick(() => canvas.value?.focus({ preventScroll: true }));
  };
  const draw = (event: PointerEvent) => {
    const surface = canvas.value;
    if (!surface) return;
    const point = position(surface, event);
    if (event.type === 'pointerdown') start = point;
    if (!start) return;
    const width = Math.abs(point.x - start.x) + 1;
    const height = Math.abs(point.y - start.y) + 1;
    selection.value = {
      id: -1,
      x: Math.min(point.x, start.x),
      y: Math.min(point.y, start.y),
      width,
      height,
    };
    if (event.type === 'pointerup') {
      if (width >= 16 && height >= 16) {
        area.value = selection.value;
        choose('custom');
      } else choose('select');
    }
  };
  const exit = async () => {
    full.value = false;
    const undo = restore;
    restore = undefined;
    if (undo)
      await undo().catch(() => {
        screenError.value = true;
      });
  };
  const toggleFull = async () => {
    if (switching.value) return;
    screenError.value = false;
    switching.value = true;
    try {
      if (full.value) return await exit();
      if (isOhos) {
        if (window.__ANYTERM_OHOS__ === '2in1' || (span() && !crop.value)) {
          const present = (enabled: boolean) =>
            invoke<void>('set_ohos_presentation', {
              full: enabled,
              span: enabled && span() && !crop.value,
            });
          restore = () => present(false);
          await present(true);
        }
        if (disposed || !active()) return await exit();
        full.value = true;
        return;
      }
      if (touchTerminal) {
        full.value = active();
        return;
      }
      const win = getCurrentWindow();
      if (!(await win.isFullscreen())) {
        if (span() && !crop.value) {
          const monitors = await availableMonitors();
          if (monitors.length < 2) throw new Error('RDP_LAYOUT');
          const left = Math.min(...monitors.map(m => m.position.x));
          const top = Math.min(...monitors.map(m => m.position.y));
          const width = Math.max(...monitors.map(m => m.position.x + m.size.width)) - left;
          const height = Math.max(...monitors.map(m => m.position.y + m.size.height)) - top;
          const maximized = await win.isMaximized();
          if (maximized) await win.unmaximize();
          restore = async () => {
            if (maximized) await win.maximize();
          };
          const [size, origin, decorated] = await Promise.all([
            win.innerSize(),
            win.outerPosition(),
            win.isDecorated(),
          ]);
          restore = async () => {
            await win.setDecorations(decorated);
            await win.setSize(size);
            await win.setPosition(origin);
            if (maximized) await win.maximize();
          };
          await win.setDecorations(false);
          await win.setSize(new PhysicalSize(width, height));
          await win.setPosition(new PhysicalPosition(left, top));
        } else {
          await win.setFullscreen(true);
          restore = () => win.setFullscreen(false);
        }
      }
      if (disposed || !active()) return await exit();
      full.value = true;
    } catch {
      await exit();
      screenError.value = true;
    } finally {
      switching.value = false;
      await nextTick();
      if (active()) canvas.value?.focus({ preventScroll: true });
    }
  };
  const cleanup = () => {
    if (!switching.value) void exit();
    if (selecting.value) reset();
  };
  watch(active, enabled => {
    if (!enabled) cleanup();
  });
  onBeforeUnmount(() => {
    disposed = true;
    cleanup();
  });
  return {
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
  };
};
