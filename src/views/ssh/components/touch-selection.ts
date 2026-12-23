import type { Terminal } from '@xterm/xterm';

// Work in buffer coordinates so scrollback, reverse drags and wrapped rows
// select the same text as xterm's mouse selection.
export const bindTouchSelection = (
  container: HTMLElement,
  terminal: Terminal,
  menu: (point: { clientX: number; clientY: number }) => void,
) => {
  const surface = container.querySelector<HTMLElement>('.xterm-screen');
  if (!surface) return;
  const listeners = new AbortController();
  const options = { signal: listeners.signal, capture: true, passive: false };
  let press: number | undefined;
  let start: { x: number; y: number; cell: number; lastY: number } | undefined;
  let selecting = false;
  let scrolling = false;
  const cellAt = (x: number, y: number) => {
    const rect = surface.getBoundingClientRect();
    const col = Math.floor(((x - rect.left) * terminal.cols) / rect.width);
    const row = Math.floor(((y - rect.top) * terminal.rows) / rect.height);
    return (
      (terminal.buffer.active.viewportY + Math.min(terminal.rows - 1, Math.max(0, row))) *
        terminal.cols +
      Math.min(terminal.cols - 1, Math.max(0, col))
    );
  };
  const select = (end: number) => {
    if (!start) return;
    const from = Math.min(start.cell, end);
    terminal.select(
      from % terminal.cols,
      Math.floor(from / terminal.cols),
      Math.abs(end - start.cell) + 1,
    );
  };
  const reset = () => {
    clearTimeout(press);
    selecting = false;
    scrolling = false;
    start = undefined;
  };
  const consume = (event: TouchEvent) => {
    if (event.cancelable) event.preventDefault();
    event.stopImmediatePropagation();
  };
  container.addEventListener(
    'touchstart',
    event => {
      reset();
      if (event.touches.length !== 1 || !surface.offsetWidth) return;
      const { clientX: x, clientY: y } = event.touches[0];
      start = { x, y, cell: cellAt(x, y), lastY: y };
      press = window.setTimeout(() => {
        if (!start || !surface.isConnected || !surface.offsetWidth) return;
        selecting = true;
        select(start.cell);
      }, 420);
    },
    options,
  );
  container.addEventListener(
    'touchmove',
    event => {
      if (event.touches.length !== 1) return reset();
      if (!start) return;
      const { clientX: x, clientY: y } = event.touches[0];
      if (selecting) {
        consume(event);
        select(cellAt(x, y));
        return;
      }
      if (!scrolling && Math.hypot(x - start.x, y - start.y) < 7) return;
      clearTimeout(press);
      // Keep xterm's own mouse protocol active for full-screen applications.
      if (terminal.modes.mouseTrackingMode !== 'none') return;
      scrolling = true;
      consume(event);
      const height = surface.getBoundingClientRect().height / terminal.rows;
      if (!height) return;
      const lines = Math.trunc((start.lastY - y) / height);
      if (lines) {
        terminal.scrollLines(lines);
        start.lastY -= lines * height;
      }
    },
    options,
  );
  container.addEventListener(
    'touchend',
    event => {
      if (selecting || scrolling) consume(event);
      if (selecting && event.changedTouches.length) menu(event.changedTouches[0]);
      reset();
    },
    options,
  );
  container.addEventListener('touchcancel', reset, options);
  // The second finger can land outside this pane.
  window.addEventListener(
    'touchstart',
    event => {
      if (event.touches.length > 1) reset();
    },
    options,
  );
  window.addEventListener('blur', reset, options);
  return () => {
    reset();
    listeners.abort();
  };
};
