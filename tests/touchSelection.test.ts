import type { Terminal } from '@xterm/xterm';
import { bindTouchSelection } from '@/views/ssh/components/touch-selection';

const point = (clientX: number, clientY: number) => ({ clientX, clientY });
const start = point(35, 25);
const other = point(15, 15);

const setup = () => {
  const surface = {
    offsetWidth: 100,
    isConnected: true,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 50 }),
  };
  const pane = Object.assign(new EventTarget(), { querySelector: () => surface });
  const active = { viewportY: 80 };
  const select = jest.fn();
  const menu = jest.fn();
  const scrollLines = jest.fn();
  const terminal = {
    cols: 10,
    rows: 5,
    buffer: { active },
    modes: { mouseTrackingMode: 'none' },
    select,
    scrollLines,
  };
  const dispose = bindTouchSelection(
    pane as unknown as HTMLElement,
    terminal as unknown as Terminal,
    menu,
  );
  const touch = (type: string, touches: (typeof start)[], target: EventTarget = pane) =>
    target.dispatchEvent(
      Object.assign(new Event(type, { cancelable: true }), { touches, changedTouches: [start] }),
    );
  return { touch, select, scrollLines, menu, dispose, active };
};

beforeEach(() => {
  jest.useFakeTimers();
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: Object.assign(new EventTarget(), { setTimeout }),
  });
});
afterEach(() => {
  Reflect.deleteProperty(globalThis, 'window');
  jest.useRealTimers();
});

test.each(['touchstart', 'touchmove'])(
  'two fingers on %s cancel the hold and preserve native gestures',
  event => {
    const { touch, select, menu, dispose } = setup();
    touch('touchstart', [start]);
    jest.advanceTimersByTime(400);
    expect(touch(event, [start, other], event === 'touchstart' ? window : undefined)).toBe(true);
    jest.advanceTimersByTime(500);
    expect(touch('touchend', [])).toBe(true);
    expect(select).not.toHaveBeenCalled();
    expect(menu).not.toHaveBeenCalled();
    dispose?.();
  },
);

test('a second touch during selection cancels the menu', () => {
  const { touch, select, menu, dispose } = setup();
  touch('touchstart', [start]);
  jest.advanceTimersByTime(420);
  expect(select).toHaveBeenCalledTimes(1);
  expect(touch('touchmove', [start, other])).toBe(true);
  touch('touchend', []);
  expect(menu).not.toHaveBeenCalled();
  dispose?.();
});

test('reverse drags select buffer cells across scrollback and wrapped rows', () => {
  const { touch, select, menu, dispose, active } = setup();
  touch('touchstart', [start]);
  jest.advanceTimersByTime(420);
  expect(select).toHaveBeenCalledWith(3, 82, 1);
  active.viewportY = 79;
  expect(touch('touchmove', [other])).toBe(false);
  expect(select).toHaveBeenLastCalledWith(1, 80, 23);
  touch('touchend', []);
  expect(menu).toHaveBeenCalledTimes(1);
  dispose?.();
});

test('swipes scroll whole rows and disposing cancels the next hold', () => {
  const { touch, select, scrollLines, dispose } = setup();
  touch('touchstart', [start]);
  touch('touchmove', [point(35, 4)]);
  expect(scrollLines).toHaveBeenCalledWith(2);
  touch('touchend', []);
  touch('touchstart', [start]);
  dispose?.();
  jest.advanceTimersByTime(500);
  expect(select).not.toHaveBeenCalled();
});
