import type { IMarker, Terminal } from '@xterm/xterm';

type Line = { text: string; marker: IMarker; column: number };
// Reject terminal control codes before using text as a command.
// eslint-disable-next-line no-control-regex
const printable = /^[^\u0000-\u001f\u007f-\u009f\u2028\u2029]+$/u;
const unwrapPaste = (data: string) =>
  data.startsWith('\x1b[200~') && data.endsWith('\x1b[201~') ? data.slice(6, -6) : data;

export const insertableCommand = (command: string) =>
  printable.test(command) &&
  command.trim().length > 0 &&
  new TextEncoder().encode(command).length <= 4096;

// Device, focus, and mouse reports are longer control sequences and stay on their source PTY.
const keySequence = /^(?:\[[ABCDHFZ]|O[ABCDHFPQRS]|\[(?:[1-8]|1[5-9]|2[0134])~)$/;
export const broadcastableInput = (data: string) =>
  printable.test(unwrapPaste(data)) ||
  (data.length === 1 && (data.charCodeAt(0) < 32 || data === '\x7f')) ||
  (data.startsWith('\x1b') && keySequence.test(data.slice(1)));

export const captureCommands = (terminal: Terminal, record: (_command: string) => void) => {
  let current: Line | undefined;
  let edited = false;
  let submitted: Line | undefined;
  let timeout: ReturnType<typeof setTimeout> | undefined;

  const clearSubmitted = () => {
    clearTimeout(timeout);
    submitted?.marker.dispose();
    submitted = undefined;
  };

  const reset = () => {
    current?.marker.dispose();
    current = undefined;
    edited = false;
  };

  const check = () => {
    const line = submitted;
    const buffer = terminal.buffer.active;
    if (!line || line.marker.isDisposed || buffer.type !== 'normal') return;
    let echo = buffer.getLine(line.marker.line)?.translateToString(false, line.column) ?? '';
    for (let row = line.marker.line + 1; echo.length < line.text.length; row++) {
      const continuation = buffer.getLine(row);
      if (!continuation?.isWrapped) break;
      echo += continuation.translateToString(false);
    }
    // Store only text the PTY visibly echoed, so hidden password and OTP input is omitted.
    if (echo.trimEnd() !== line.text.trimEnd()) return;
    clearSubmitted();
    record(line.text);
  };

  const input = (data: string) => {
    if (terminal.buffer.active.type !== 'normal') {
      reset();
      return;
    }
    if (data === '\r') {
      clearSubmitted();
      if (!edited && current && !current.text.startsWith(' ') && insertableCommand(current.text)) {
        submitted = current;
        current = undefined;
        timeout = setTimeout(clearSubmitted, 2000);
        check();
      }
      reset();
      return;
    }
    if (data === '\x03' || data === '\x15') {
      reset();
      return;
    }
    if (edited) return;
    if (data === '\x7f' || data === '\x08') {
      if (current) current.text = Array.from(current.text).slice(0, -1).join('');
      return;
    }
    const text = unwrapPaste(data);
    if (!printable.test(text) || text.length + (current?.text.length ?? 0) > 4096) {
      reset();
      edited = true;
      return;
    }
    if (!current) {
      const marker = terminal.registerMarker();
      if (!marker) return;
      current = { text: '', marker, column: terminal.buffer.active.cursorX };
    }
    current.text += text;
  };

  return {
    input,
    check,
    clear: () => {
      reset();
      clearSubmitted();
    },
  };
};
