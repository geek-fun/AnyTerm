import { invoke } from '@tauri-apps/api/core';

export type Write = (bytes: Uint8Array) => Promise<void>;
export type Source = { id: string; name: string; size: number };
export type Destination = { id: string; name: string };

export const encode = (bytes: Uint8Array) => {
  let data = '';
  for (let offset = 0; offset < bytes.length; offset += 8192) {
    data += String.fromCharCode(...bytes.subarray(offset, offset + 8192));
  }
  return btoa(data);
};
export const decode = (text: string) => Uint8Array.from(atob(text), char => char.charCodeAt(0));
export const utf8 = (text: string) => new TextEncoder().encode(text);
export const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);

export const filesFor = (sessionId: string) => ({
  sources: (multiple: boolean) =>
    invoke<Source[]>('terminal_pick_sources', { sessionId, multiple }),
  destination: (directory: boolean) =>
    invoke<string | null>('terminal_pick_destination', { sessionId, directory }),
  receive: (directory: string, name: string) =>
    invoke<Destination>('terminal_receive_file', { sessionId, directory, name }),
  read: async (id: string, offset: number, count: number) =>
    new Uint8Array(
      await invoke<ArrayBuffer>('terminal_read_file', { sessionId, id, offset, count }),
    ),
  write: (id: string, bytes: Uint8Array) =>
    invoke<void>('terminal_write_file', { sessionId, id, data: encode(bytes) }),
  finish: (id: string, replace = false) =>
    invoke<void>('terminal_finish_file', { sessionId, id, replace }),
  clear: () => invoke<void>('terminal_clear_files', { sessionId }),
});
export type LocalFiles = ReturnType<typeof filesFor>;

export const cancelled = 'TERMINAL_TRANSFER_CANCELLED';
export const ensureActive = (signal: AbortSignal) => {
  if (signal.aborted) throw signal.reason ?? new Error(cancelled);
};
export const timedOut = 'TERMINAL_TRANSFER_TIMEOUT';
export const badPacket = 'TERMINAL_TRANSFER_PACKET';

export class Incoming {
  private chunks: Uint8Array[] = [];
  private size = 0;
  private signal?: () => void;
  private error = '';

  feed(bytes: Uint8Array) {
    if (!bytes.length || this.error) return;
    this.chunks.push(bytes);
    this.size += bytes.length;
    if (this.size > 8 * 1024 * 1024) this.stop(badPacket);
    this.signal?.();
  }

  stop(error = cancelled) {
    this.error = error;
    this.chunks = [];
    this.size = 0;
    this.signal?.();
  }

  private async wait(timeout: number) {
    if (this.error) throw new Error(this.error);
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.signal = undefined;
        reject(new Error(timedOut));
      }, timeout);
      this.signal = () => {
        clearTimeout(timer);
        this.signal = undefined;
        resolve();
      };
    });
    if (this.error) throw new Error(this.error);
  }

  async take(count: number, timeout = 15000) {
    const deadline = Date.now() + timeout;
    while (this.size < count) await this.wait(Math.max(0, deadline - Date.now()));
    const result = new Uint8Array(count);
    let offset = 0;
    while (offset < count) {
      const first = this.chunks[0];
      const amount = Math.min(count - offset, first.length);
      result.set(first.subarray(0, amount), offset);
      offset += amount;
      if (first.length === amount) this.chunks.shift();
      else this.chunks[0] = first.subarray(amount);
    }
    this.size -= count;
    return result;
  }

  async chunk() {
    while (!this.size) await this.wait(60000);
    return this.take(this.chunks[0].length);
  }

  unread(bytes: Uint8Array) {
    if (!bytes.length || this.error) return;
    this.chunks.unshift(bytes);
    this.size += bytes.length;
  }

  remainder() {
    return this.take(this.size);
  }

  async line(delimiter: number, max: number) {
    const deadline = Date.now() + 60000;
    let inspected = 0;
    let index = 0;
    for (;;) {
      while (index < this.chunks.length) {
        const chunk = this.chunks[index++];
        const found = chunk.indexOf(delimiter);
        if (found !== -1) {
          if (inspected + found > max) throw new Error(badPacket);
          return (await this.take(inspected + found + 1)).subarray(0, -1);
        }
        inspected += chunk.length;
        if (inspected > max) throw new Error(badPacket);
      }
      await this.wait(Math.max(0, deadline - Date.now()));
    }
  }
}
