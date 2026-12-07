import { Receiver, ReceiverEvent, Sender, SenderEvent } from 'zmodem2';
import { badPacket, ensureActive, Incoming, type LocalFiles, type Write } from './io';

const exchange = async (
  session: Sender | Receiver,
  incoming: Incoming,
  write: Write,
  pump: (flush: () => Promise<void>) => Promise<boolean>,
) => {
  const flush = async () => {
    const data = session.drainOutgoing();
    if (data.length) await write(data);
  };
  await flush();
  for (;;) {
    const chunk = await incoming.chunk();
    let offset = 0;
    while (offset < chunk.length) {
      const consumed = session.feedIncoming(chunk.subarray(offset));
      offset += consumed;
      const done = await pump(flush);
      await flush();
      if (done) {
        incoming.unread(chunk.subarray(offset));
        return true;
      }
      if (!consumed) throw new Error(badPacket);
    }
  }
};

export const sendZmodem = async (
  incoming: Incoming,
  write: Write,
  files: LocalFiles,
  signal: AbortSignal,
) => {
  const sources = await files.sources(true);
  ensureActive(signal);
  if (!sources.length) return false;
  const session = new Sender(false);
  let index = 0;
  const offer = () => session.startFile(sources[index].name, sources[index].size);
  offer();
  return exchange(session, incoming, write, async flush => {
    const event = session.pollEvent();
    if (event === SenderEvent.SessionComplete) return true;
    if (event === SenderEvent.FileSkipped || event === SenderEvent.FileComplete) {
      if (++index < sources.length) offer();
      else session.finishSession();
    }
    for (let request = session.pollFile(); request; request = session.pollFile()) {
      const data = await files.read(sources[index].id, request.offset, request.len);
      ensureActive(signal);
      session.feedFile(data);
      await flush();
    }
    return false;
  });
};

export const receiveZmodem = async (
  incoming: Incoming,
  write: Write,
  files: LocalFiles,
  signal: AbortSignal,
) => {
  const directory = await files.destination(true);
  ensureActive(signal);
  if (!directory) return false;
  const session = new Receiver({ streaming: false });
  let file: { id: string; size: number; bytes: number } | undefined;
  return exchange(session, incoming, write, async () => {
    let finishFile = false;
    let done = false;
    for (let event = session.pollEvent(); event; event = session.pollEvent()) {
      if (event === ReceiverEvent.FileStart) {
        const size = session.getFileSize();
        if (file || !Number.isSafeInteger(size) || size < 0) throw new Error(badPacket);
        const target = await files.receive(directory, session.getFileName());
        file = { id: target.id, size, bytes: 0 };
      } else if (event === ReceiverEvent.FileComplete) finishFile = true;
      else if (event === ReceiverEvent.SessionComplete) done = true;
    }
    const bytes = session.drainFile();
    if (bytes.length) {
      if (!file || file.bytes + bytes.length > file.size) throw new Error(badPacket);
      await files.write(file.id, bytes);
      file.bytes += bytes.length;
    }
    if (finishFile) {
      if (!file || file.bytes !== file.size) throw new Error(badPacket);
      await files.finish(file.id);
      file = undefined;
    }
    return done;
  });
};
