import { Md5 } from 'ts-md5';
import { deflate, Inflate } from 'pako';
import { badPacket, decode, encode, Incoming, text, utf8, type LocalFiles, type Write } from './io';

const MAX_DATA = 2 * 1024 * 1024;
const MAX_FILES = 1000;

const inflate = (data: string, limit = 16384) => {
  const decoder = new Inflate({ chunkSize: Math.min(limit + 1, 65536) });
  const output = new Uint8Array(limit);
  let bytes = 0;
  decoder.onData = chunk => {
    if (typeof chunk === 'string') throw new Error(badPacket);
    const data = chunk instanceof ArrayBuffer ? new Uint8Array(chunk) : chunk;
    if (bytes + data.length > limit) throw new Error(badPacket);
    output.set(data, bytes);
    bytes += data.length;
  };
  if (!decoder.push(decode(data), true) || decoder.err) throw new Error(badPacket);
  return output.subarray(0, bytes);
};

const digest = (hash: Md5) => new Uint8Array((hash.end(true) as Int32Array<ArrayBuffer>).buffer);

export class Trzsz {
  private newline: string;
  private marker: number;

  constructor(
    private incoming: Incoming,
    private write: Write,
    private files: LocalFiles,
    windows: boolean,
  ) {
    this.newline = windows ? '!\n' : '\n';
    this.marker = windows ? 33 : 10;
  }

  private send(kind: string, value: string | number) {
    return this.write(utf8(`#${kind}:${value}${this.newline}`));
  }

  private async sendData(kind: string, bytes: Uint8Array<ArrayBuffer>) {
    await this.send(kind, encode(deflate(bytes)));
  }

  private async receive(kind: string) {
    const prefix = `#${kind}:`;
    for (let attempt = 0; attempt < 32; attempt++) {
      // A tmux status or Windows console escape sequence can precede the frame.
      const line = text(await this.incoming.line(this.marker, MAX_DATA * 2)).replace(/\r/g, '');
      const index = line.lastIndexOf(prefix);
      if (index >= 0) return line.slice(index + prefix.length).trim();
      const failure = line.match(/#(?:FAIL|fail):([A-Za-z0-9+/=]+)/);
      if (failure) throw new Error(text(inflate(failure[1])));
    }
    throw new Error(badPacket);
  }

  private async number(kind: string) {
    const value = await this.receive(kind);
    if (!/^\d+$/.test(value) || !Number.isSafeInteger(Number(value))) throw new Error(badPacket);
    return Number(value);
  }

  private async checkNumber(kind: string, value: number) {
    await this.send(kind, value);
    if ((await this.number('SUCC')) !== value) throw new Error(badPacket);
  }

  async run(mode: string) {
    const sources = mode === 'R' ? await this.files.sources(true) : [];
    const directory = mode === 'S' ? await this.files.destination(true) : null;
    const confirm = !!directory || sources.length > 0;
    // Negotiate the interoperable base64 protocol. The PTY can transform raw bytes
    // on servers that do not fully disable terminal translations.
    await this.sendData(
      'ACT',
      utf8(
        JSON.stringify({
          lang: 'js',
          confirm,
          version: '1.1.8',
          protocol: 0,
          binary: false,
          support_dir: false,
          ...(this.marker === 33 ? { newline: this.newline } : {}),
        }),
      ),
    );
    if (!confirm) {
      if (mode === 'D') throw new Error('TERMINAL_TRANSFER_FOLDERS');
      return false;
    }
    try {
      const config = JSON.parse(text(inflate(await this.receive('CFG'))));
      if (config.binary === true || config.directory === true || Number(config.protocol ?? 0) > 0) {
        throw new Error('TERMINAL_TRANSFER_CONFIG');
      }
      if (directory) {
        const count = await this.number('NUM');
        if (count > MAX_FILES) throw new Error(badPacket);
        await this.send('SUCC', count);
        for (let index = 0; index < count; index++) {
          const name = text(inflate(await this.receive('NAME')));
          const file = await this.files.receive(directory, name);
          await this.sendData('SUCC', utf8(file.name));
          const size = await this.number('SIZE');
          await this.send('SUCC', size);
          const hash = new Md5();
          let received = 0;
          while (received < size) {
            const data = inflate(await this.receive('DATA'), Math.min(MAX_DATA, size - received));
            if (!data.length) throw new Error(badPacket);
            await this.files.write(file.id, data);
            hash.appendByteArray(data);
            received += data.length;
            await this.send('SUCC', data.length);
          }
          const remoteHash = inflate(await this.receive('MD5'), 16);
          const localHash = digest(hash);
          if (encode(remoteHash) !== encode(localHash)) throw new Error(badPacket);
          await this.files.finish(file.id);
          await this.sendData('SUCC', localHash);
        }
      } else {
        await this.checkNumber('NUM', sources.length);
        for (const source of sources) {
          await this.sendData('NAME', utf8(source.name));
          await this.receive('SUCC');
          await this.checkNumber('SIZE', source.size);
          const hash = new Md5();
          const chunk = Math.min(64 * 1024, Math.max(1024, Number(config.bufsize) || 65536));
          for (let offset = 0; offset < source.size;) {
            const data = await this.files.read(
              source.id,
              offset,
              Math.min(chunk, source.size - offset),
            );
            hash.appendByteArray(data);
            await this.sendData('DATA', data);
            if ((await this.number('SUCC')) !== data.length) throw new Error(badPacket);
            offset += data.length;
          }
          const localHash = digest(hash);
          await this.sendData('MD5', localHash);
          if (encode(inflate(await this.receive('SUCC'), 16)) !== encode(localHash))
            throw new Error(badPacket);
        }
      }
      await this.sendData('EXIT', utf8('Transfer complete'));
      return true;
    } catch (error) {
      await this.sendData('fail', utf8('Transfer stopped')).catch(() => {});
      throw error;
    }
  }
}
