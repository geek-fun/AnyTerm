export type InputEvent =
  | { kind: 'key'; down: boolean; keysym: number; scan?: number }
  | { kind: 'sharing' | 'microphone' | 'active' | 'viewOnly'; enabled: boolean }
  | { kind: 'receiveFiles' | 'cancelTransfer' | 'ack' }
  | { kind: 'pointer'; mask: number; x: number; y: number }
  | { kind: 'clipboard'; text: string };

const special = new Map(
  Object.entries({
    Backspace: 0xff08,
    Tab: 0xff09,
    Enter: 0xff0d,
    Escape: 0xff1b,
    Insert: 0xff63,
    Delete: 0xffff,
    Home: 0xff50,
    End: 0xff57,
    ArrowLeft: 0xff51,
    ArrowUp: 0xff52,
    ArrowRight: 0xff53,
    ArrowDown: 0xff54,
    PageUp: 0xff55,
    PageDown: 0xff56,
    Shift: 0xffe1,
    Control: 0xffe3,
    Alt: 0xffe9,
    Meta: 0xffeb,
    AltGraph: 0xfe03,
    CapsLock: 0xffe5,
    NumLock: 0xff7f,
    ScrollLock: 0xff14,
    Pause: 0xff13,
    PrintScreen: 0xff61,
    ContextMenu: 0xff67,
  }),
);

export const keysym = (event: Pick<KeyboardEvent, 'key' | 'location'>) => {
  const { key, location } = event;
  const named = special.get(key);
  if (named)
    return named + Number(location === 2 && ['Shift', 'Control', 'Alt', 'Meta'].includes(key));
  if (/^F([1-9]|1\d|2[0-4])$/.test(key)) return 0xffbd + Number(key.slice(1));
  if ([...key].length !== 1) return;
  const point = key.codePointAt(0)!;
  return point <= 255 ? point : 0x01000000 | point;
};

export const position = (
  canvas: HTMLCanvasElement,
  event: Pick<MouseEvent, 'clientX' | 'clientY'>,
) => {
  const rect = canvas.getBoundingClientRect();
  const coordinate = (offset: number, displayed: number, actual: number) =>
    Math.max(0, Math.min(actual - 1, Math.floor((offset * actual) / displayed)));
  return {
    x: coordinate(event.clientX - rect.left, rect.width, canvas.width),
    y: coordinate(event.clientY - rect.top, rect.height, canvas.height),
  };
};

export const latin1 = (bytes: Uint8Array) => {
  let text = '';
  for (let i = 0; i < bytes.length; i += 8192)
    text += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return text;
};

// The native decoder emits ordered RGBA, CopyRect and resize operations.
export const drawFrame = (canvas: HTMLCanvasElement, buffer: ArrayBuffer) => {
  const view = new DataView(buffer);
  const ctx = canvas.getContext('2d', { alpha: false });
  if (!ctx) throw new Error('VNC_SIZE');
  let left = canvas.width;
  let top = canvas.height;
  let right = 0;
  let bottom = 0;
  let at = 1;
  const word = () => {
    const value = view.getUint16(at);
    at += 2;
    return value;
  };
  while (at < buffer.byteLength) {
    const op = view.getUint8(at++);
    const x = word(),
      y = word(),
      w = word(),
      h = word();
    if (op === 2) {
      canvas.width = w;
      canvas.height = h;
      left = top = 0;
      right = w;
      bottom = h;
    } else if (op === 1) {
      ctx.drawImage(canvas, word(), word(), w, h, x, y, w, h);
    } else {
      const pixels = new Uint8ClampedArray(buffer, at, w * h * 4);
      ctx.putImageData(new ImageData(pixels, w, h), x, y);
      at += pixels.length;
    }
    if (op !== 2) {
      left = Math.min(left, x);
      top = Math.min(top, y);
      right = Math.max(right, x + w);
      bottom = Math.max(bottom, y + h);
    }
  }
  return { left, top, right, bottom };
};

// RFB CopyRect can read pixels from earlier updates, including ones that have
// not reached the display yet. Keep a single ordered surface, never a packet queue.
export const createVncPresenter = (canvas: HTMLCanvasElement) => {
  const back = document.createElement('canvas');
  back.width = canvas.width;
  back.height = canvas.height;
  const context = (surface: HTMLCanvasElement) => {
    const ctx = surface.getContext('2d', { alpha: false });
    if (!ctx) throw new Error('VNC_SIZE');
    return ctx;
  };
  let ctx = context(canvas);
  let clock: Window = window;
  let pending: ReturnType<typeof drawFrame> | undefined;
  let request: number | undefined;
  const present = () => {
    request = undefined;
    if (!pending) return;
    const { left, top, right, bottom } = pending;
    pending = undefined;
    const w = right - left;
    const h = bottom - top;
    ctx.drawImage(back, left, top, w, h, left, top, w, h);
  };
  const paint = (buffer: ArrayBuffer) => {
    const dirty = drawFrame(back, buffer);
    if (canvas.width !== back.width || canvas.height !== back.height) {
      canvas.width = back.width;
      canvas.height = back.height;
      pending = undefined;
    }
    if (!dirty.right || !dirty.bottom) return;
    pending = pending
      ? {
          left: Math.min(pending.left, dirty.left),
          top: Math.min(pending.top, dirty.top),
          right: Math.max(pending.right, dirty.right),
          bottom: Math.max(pending.bottom, dirty.bottom),
        }
      : dirty;
    if (request === undefined) {
      // Teleport can bind the canvas before moving it out of the closing window.
      clock = canvas.ownerDocument.defaultView ?? window;
      request = clock.requestAnimationFrame(present);
    }
  };
  const cancel = () => {
    if (request !== undefined) clock.cancelAnimationFrame(request);
    request = pending = undefined;
  };
  const bind = (surface: HTMLCanvasElement) => {
    // The back buffer includes pending deltas and the source pixels for future CopyRect updates.
    cancel();
    surface.width = back.width;
    surface.height = back.height;
    canvas = surface;
    ctx = context(surface);
    ctx.drawImage(back, 0, 0);
  };
  const dispose = () => {
    cancel();
    back.width = back.height = 0;
  };
  return { paint, bind, dispose };
};

// Windows Set 1 scan codes, including extended non-printing keys.
const scans = new Map<string, number>();
const row = (first: number, codes: string) =>
  codes.split(' ').forEach((code, index) => scans.set(code, first + index));
row(
  1,
  'Escape Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace Tab',
);
row(
  16,
  'KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Enter ControlLeft',
);
row(
  30,
  'KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Backquote ShiftLeft Backslash',
);
row(
  44,
  'KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight NumpadMultiply AltLeft Space CapsLock',
);
row(
  59,
  'F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 NumLock ScrollLock Numpad7 Numpad8 Numpad9 NumpadSubtract Numpad4 Numpad5 Numpad6 NumpadAdd Numpad1 Numpad2 Numpad3 Numpad0 NumpadDecimal',
);
row(86, 'IntlBackslash F11 F12');
row(0xe01c, 'NumpadEnter ControlRight');
row(0xe035, 'NumpadDivide');
row(0xe037, 'PrintScreen AltRight');
row(0xe047, 'Home ArrowUp PageUp');
row(0xe04b, 'ArrowLeft');
row(0xe04d, 'ArrowRight');
row(0xe04f, 'End ArrowDown PageDown Insert Delete');
row(0xe05b, 'MetaLeft MetaRight ContextMenu');
export const scanCode = (code: string) => scans.get(code);

export const enqueueDesktopInput = (queue: InputEvent[], events: InputEvent[]) => {
  const first = events[0];
  if (events.length === 1 && first.kind === 'pointer') {
    // A run can start with a press or release, even when the preceding batch is in flight.
    // Keep that edge, the first held movement that starts the drag, and the latest position.
    const keep = first.mask & 7 ? 3 : 2;
    let count = 0;
    for (let i = queue.length - 1; i >= 0 && count < keep; i--) {
      const event = queue[i];
      if (event.kind !== 'pointer' || event.mask !== first.mask) break;
      count++;
    }
    if (count === keep) queue.pop();
  }
  if (queue.length + events.length > 1024) return false;
  queue.push(...events);
  return true;
};
