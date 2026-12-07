import { decodeHeader, Encoding, Frame } from 'zmodem2';
import { cancelled, ensureActive, filesFor, Incoming, timedOut, utf8, type Write } from './io';
import { Trzsz } from './trzsz';
import { XYModem, type Direction, type Modem } from './xymodem';
import { receiveZmodem, sendZmodem } from './zmodem';

type State = {
  protocol: string;
  incoming: Incoming;
  abort: AbortController;
  stopPeer?: () => void;
};
type Callbacks = {
  write: Write;
  display: (data: Uint8Array) => void;
  maskOutput: (active: boolean) => Promise<void>;
  status: (protocol: string, result?: unknown) => void;
};

const MAGIC = '::TRZSZ:TRANSFER:';
const ZHEX = '**\x18B';
// eslint-disable-next-line no-control-regex -- TRZSZ can include a cursor escape before its newline.
const triggered = /::TRZSZ:TRANSFER:([SRD]):\d+\.\d+\.\d+(?::(\d+))?(?::\d+)?(?:\x1b\[\?25h)?\r*\n/;
// eslint-disable-next-line no-control-regex -- ZDLE and the line trailer are protocol bytes.
const zhex = /\*\*\x18B(0[01][a-f0-9]{12})\r[\n\x8a]\x11?/i;
const cancelBytes = Uint8Array.of(24, 24, 24, 24, 24);

export const terminalTransfers = (sessionId: string, callbacks: Callbacks) => {
  const files = filesFor(sessionId);
  let active: State | undefined;
  let disposable = false;
  let stopped: ReturnType<typeof setTimeout> | undefined;
  let idle: ReturnType<typeof setTimeout> | undefined;
  let withheld: Uint8Array<ArrayBuffer> = new Uint8Array();
  let writeQueue: Promise<void> = Promise.resolve();
  let handshake: { byte: number; at: number } | undefined;
  const write: Write = bytes => {
    writeQueue = writeQueue.then(() => callbacks.write(bytes));
    return writeQueue;
  };
  const stop = (error = cancelled) => {
    if (!active || active.abort.signal.aborted) return;
    active.abort.abort(new Error(error));
    active.incoming.stop(error);
    active.stopPeer?.();
  };
  const keepAlive = () => {
    clearTimeout(idle);
    idle = setTimeout(() => stop(timedOut), 90000);
  };

  const run = async (state: State, operation: () => Promise<boolean>) => {
    active = state;
    writeQueue = Promise.resolve();
    callbacks.status(state.protocol);
    keepAlive();
    let result: unknown;
    try {
      await callbacks.maskOutput(true);
      ensureActive(state.abort.signal);
      result = (await operation()) ? true : new Error(cancelled);
      await writeQueue;
    } catch (error) {
      result = error;
      stop();
    } finally {
      clearTimeout(idle);
      await files.clear().catch(() => {});
      await callbacks.maskOutput(false).catch(() => {});
      if (active === state) active = undefined;
      if (!disposable && result === true) callbacks.display(await state.incoming.remainder());
      if (!disposable) callbacks.status(state.protocol, result);
    }
  };

  const cancelPeer = () => {
    void write(cancelBytes).catch(() => {});
  };

  const output = (data: Uint8Array) => {
    if (disposable) return;
    try {
      if (active) {
        keepAlive();
        active.incoming.feed(data);
        return;
      }
      clearTimeout(stopped);
      const last = data[data.length - 1];
      handshake = last === 67 || last === 21 ? { byte: last, at: Date.now() } : undefined;
      const bytes = new Uint8Array(withheld.length + data.length);
      bytes.set(withheld);
      bytes.set(data, withheld.length);
      withheld = new Uint8Array();
      let ascii = '';
      for (let offset = 0; offset < bytes.length; offset += 8192) {
        ascii += String.fromCharCode(...bytes.subarray(offset, offset + 8192));
      }
      const magic = ascii.match(triggered);
      const zmodem = ascii.match(zhex);
      if (
        zmodem?.index !== undefined &&
        (magic?.index === undefined || zmodem.index < magic.index)
      ) {
        let frame: Frame | undefined;
        try {
          frame = decodeHeader(Encoding.ZHEX, utf8(zmodem[1])).frame;
        } catch {
          /* Ignore a header with a bad CRC. */
        }
        if (frame === Frame.ZRQINIT || frame === Frame.ZRINIT) {
          callbacks.display(bytes.subarray(0, zmodem.index));
          const incoming = new Incoming();
          incoming.feed(bytes.subarray(zmodem.index));
          const abort = new AbortController();
          const transfer = frame === Frame.ZRQINIT ? receiveZmodem : sendZmodem;
          void run({ protocol: 'ZMODEM', incoming, abort, stopPeer: cancelPeer }, async () => {
            const completed = await transfer(incoming, write, files, abort.signal);
            if (!completed) cancelPeer();
            return completed;
          });
          return;
        }
      }
      if (magic?.index !== undefined) {
        callbacks.display(bytes.subarray(0, magic.index));
        const incoming = new Incoming();
        incoming.feed(bytes.subarray(magic.index + magic[0].length));
        const id = magic[2] ?? '';
        const protocol = new Trzsz(
          incoming,
          write,
          files,
          id === '1' || (id.length === 13 && id.endsWith('10')),
        );
        void run({ protocol: 'TRZSZ', incoming, abort: new AbortController() }, () =>
          protocol.run(magic[1]),
        );
        return;
      }
      let retain = 0;
      for (const prefix of [MAGIC, ZHEX]) {
        const start = ascii.lastIndexOf(prefix);
        if (start >= 0 && ascii.length - start < 100 && !ascii.slice(start).includes('\n')) {
          retain = Math.max(retain, ascii.length - start);
        }
        for (let size = Math.min(prefix.length - 1, ascii.length); size > retain; size--) {
          if (ascii.endsWith(prefix.slice(0, size))) {
            retain = size;
            break;
          }
        }
      }
      callbacks.display(bytes.subarray(0, bytes.length - retain));
      if (retain) {
        withheld = bytes.slice(-retain);
        stopped = setTimeout(() => {
          const rest = withheld;
          withheld = new Uint8Array();
          if (!disposable) callbacks.display(rest);
        }, 1000);
      }
    } catch (error) {
      if (active) stop(error instanceof Error ? error.message : String(error));
      else callbacks.display(data);
    }
  };

  const start = (protocol: Modem, direction: Direction) => {
    if (active || disposable) return;
    const incoming = new Incoming();
    const abort = new AbortController();
    const xy = new XYModem(incoming, write, files, protocol);
    // Some devices send the first receiver request just once, before the picker opens.
    if (direction === 'send' && handshake && Date.now() - handshake.at < 20000) {
      incoming.feed(Uint8Array.of(handshake.byte));
    }
    handshake = undefined;
    void run(
      {
        protocol: protocol.toUpperCase(),
        incoming,
        abort,
        stopPeer: cancelPeer,
      },
      async () => {
        if (direction === 'send') {
          const sources = await files.sources(protocol === 'ymodem');
          ensureActive(abort.signal);
          if (!sources.length) {
            stop();
            return false;
          }
          await xy.send(sources);
        } else {
          const target = await files.destination(protocol === 'ymodem');
          ensureActive(abort.signal);
          if (!target) {
            stop();
            return false;
          }
          await xy.receive(target);
        }
        return true;
      },
    );
  };

  return {
    output,
    start,
    stop,
    busy: () => !!active,
    dispose() {
      disposable = true;
      clearTimeout(stopped);
      stop();
    },
  };
};
