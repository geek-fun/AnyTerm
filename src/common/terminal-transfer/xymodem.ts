import { crc16Xmodem } from 'zmodem2';
import {
  badPacket,
  cancelled,
  Incoming,
  text,
  timedOut,
  utf8,
  type LocalFiles,
  type Source,
  type Write,
} from './io';

const SOH = 1;
const STX = 2;
const EOT = 4;
const ACK = 6;
const NAK = 21;
const CAN = 24;
const CRC = 67;
const attempts = 10;

export type Modem = 'xmodem' | 'ymodem';
export type Direction = 'send' | 'receive';

const checksum = (data: Uint8Array) => data.reduce((sum, byte) => (sum + byte) & 0xff, 0);
const packet = (sequence: number, data: Uint8Array, crc: boolean, pad = 0x1a) => {
  const size = data.length > 128 ? 1024 : 128;
  const frame = new Uint8Array(size + 3 + (crc ? 2 : 1));
  frame.set([size === 128 ? SOH : STX, sequence, 255 - sequence]);
  const payload = frame.subarray(3, size + 3);
  payload.fill(pad);
  payload.set(data);
  const check = crc ? crc16Xmodem(payload) : checksum(payload);
  if (crc) frame.set([check >> 8, check & 0xff], size + 3);
  else frame[size + 3] = check;
  return frame;
};

const isTimeout = (error: unknown) => error instanceof Error && error.message === timedOut;

export class XYModem {
  private receiveCrc = true;
  constructor(
    private incoming: Incoming,
    private write: Write,
    private files: LocalFiles,
    private modem: Modem,
  ) {}

  private sendByte(byte: number) {
    return this.write(Uint8Array.of(byte));
  }

  private async reply(timeout = 10000) {
    const [response] = await this.incoming.take(1, timeout);
    if (response === CAN) throw new Error(cancelled);
    return response;
  }

  private async requestedCrc() {
    for (let attempt = 0; attempt < attempts * 8; attempt++) {
      const reply = await this.reply(30000);
      if (reply === CRC && this.modem === 'ymodem') return true;
      if (this.modem === 'xmodem' && (reply === CRC || reply === NAK)) return reply === CRC;
    }
    throw new Error(badPacket);
  }

  private async untilAck(frame: Uint8Array) {
    for (let attempt = 0; attempt < attempts; attempt++) {
      await this.write(frame);
      try {
        if ((await this.reply()) === ACK) return;
      } catch (error) {
        if (!isTimeout(error)) throw error;
      }
    }
    throw new Error(badPacket);
  }

  async send(sources: Source[]) {
    let crc = await this.requestedCrc();
    const batch = this.modem === 'ymodem';
    for (const source of sources) {
      if (batch) {
        const header = utf8(`${source.name}\0${source.size}\0`);
        if (header.length > 1024) throw new Error(badPacket);
        await this.untilAck(packet(0, header, true, 0));
        crc = await this.requestedCrc();
      }
      for (let offset = 0, sequence = 1; offset < source.size; sequence = (sequence + 1) & 255) {
        const data = await this.files.read(
          source.id,
          offset,
          Math.min(source.size - offset, batch ? 1024 : 128),
        );
        await this.untilAck(packet(sequence, data, crc));
        offset += data.length;
      }
      await this.untilAck(Uint8Array.of(EOT));
      if (batch) crc = await this.requestedCrc();
    }
    if (batch) await this.untilAck(packet(0, new Uint8Array(), crc, 0));
  }

  private async readFrame(expected: number, request: number, acceptEnd: boolean, initialX = false) {
    let noise = 0;
    for (let attempt = 0; attempt < attempts;) {
      try {
        const marker = await this.reply(3000);
        if (marker === EOT && acceptEnd) return null;
        if (marker !== SOH && marker !== STX) {
          if (++noise > 4096) throw new Error(badPacket);
          continue;
        }
        const size = marker === SOH ? 128 : 1024;
        const crc = this.receiveCrc;
        const frame = await this.incoming.take(size + (crc ? 4 : 3));
        const data = frame.subarray(2, size + 2);
        const sum = crc ? (frame[size + 2] << 8) | frame[size + 3] : frame[size + 2];
        if ((frame[0] ^ frame[1]) === 255 && sum === (crc ? crc16Xmodem(data) : checksum(data))) {
          if (frame[0] === expected) return data;
          if (frame[0] === ((expected - 1) & 255)) {
            await this.sendByte(ACK);
            if (request === CRC) await this.sendByte(CRC);
            attempt++;
            continue;
          }
        }
      } catch (error) {
        if (!isTimeout(error)) throw error;
        // Original XMODEM senders expect a NAK to begin a checksum transfer.
        if (initialX && attempt >= 2) {
          this.receiveCrc = false;
          request = NAK;
        }
      }
      attempt++;
      await this.sendByte(request);
    }
    throw new Error(badPacket);
  }

  async receive(destination: string) {
    const batch = this.modem === 'ymodem';
    await this.sendByte(CRC);
    do {
      let remaining: number | undefined;
      let id = destination;
      if (batch) {
        const header = await this.readFrame(0, CRC, false);
        if (!header) throw new Error(badPacket);
        const separator = header.indexOf(0);
        if (separator === 0) {
          await this.sendByte(ACK);
          return;
        }
        if (separator === -1) throw new Error(badPacket);
        const name = text(header.subarray(0, separator));
        const size = text(header.subarray(separator + 1)).split(/[\0 ]/, 1)[0];
        if (!/^\d+$/.test(size) || !Number.isSafeInteger(Number(size))) throw new Error(badPacket);
        remaining = Number(size);
        id = (await this.files.receive(destination, name)).id;
        await this.sendByte(ACK);
        await this.sendByte(CRC);
      }
      let first = true;
      for (let sequence = 1; ; sequence = (sequence + 1) & 255) {
        const data = await this.readFrame(sequence, first ? CRC : NAK, true, first && !batch);
        first = false;
        if (!data) break;
        const bytes = remaining === undefined ? data : data.subarray(0, remaining);
        if (remaining === 0) throw new Error(badPacket);
        await this.files.write(id, bytes);
        if (remaining !== undefined) remaining -= bytes.length;
        await this.sendByte(ACK);
      }
      if (remaining) throw new Error(badPacket);
      if (batch) {
        await this.sendByte(NAK);
        if ((await this.reply()) !== EOT) throw new Error(badPacket);
      }
      await this.files.finish(id, !batch);
      await this.sendByte(ACK);
      if (batch) await this.sendByte(CRC);
    } while (batch);
  }
}
