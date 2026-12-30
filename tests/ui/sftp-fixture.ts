import { expect, type Locator } from '@playwright/test';

export const replaceRemoteEditorText = async (input: Locator, text: string) => {
  // CodeMirror can reset a DOM-only selection when the language extension loads.
  // Select through the editor so its own state tracks the replacement range.
  await expect(input).toBeFocused();
  await input.press('ControlOrMeta+a');
  await input.page().keyboard.insertText(text);
  await expect(input).toHaveText(text);
};

export const installFileFixture = () => {
  type Args = { path?: string; hostId?: string; text?: string; dropped?: string[] };
  const desktop = window as unknown as {
    __TAURI_INTERNALS__: {
      metadata: unknown;
      invoke: (_command: string, _args: Args) => Promise<unknown>;
      transformCallback: (_fn: (_payload: unknown) => void) => number;
    };
    __sftpDrop: (_x: number, _y: number) => void;
  };
  const tauri = desktop.__TAURI_INTERNALS__;
  const invoke = tauri.invoke;
  tauri.metadata = { currentWebview: { label: 'main' }, currentWindow: { label: 'main' } };
  const drop = new Map<string, number>();
  const callbacks = new Map<number, (_payload: unknown) => void>();
  const transformCallback = tauri.transformCallback;
  tauri.transformCallback = fn => {
    const id = transformCallback(fn);
    callbacks.set(id, fn);
    return id;
  };
  let jobs: Record<string, unknown>[] = [];
  let bookmarked = false;
  let text = 'const answer = 41;\n';
  tauri.invoke = async (command, args) => {
    const result = await invoke(command, args).catch(error => {
      if (String(error).includes('Unexpected Tauri command')) return undefined;
      throw error;
    });
    switch (command) {
      case 'plugin:event|listen': {
        const event = args as { event: string; handler: number };
        if (event.event.startsWith('tauri://drag')) drop.set(event.event, event.handler);
        break;
      }
      case 'sftp_list':
        return {
          path: args.path ?? '/home/example',
          entries: args.path?.endsWith('/logs')
            ? []
            : [
                { name: 'logs', kind: 'directory', size: null, mode: 493, modified: 1733000000 },
                { name: 'example.js', kind: 'file', size: 18, mode: 416, modified: 1733000000 },
              ],
        };
      case 'sftp_bookmarks':
        return bookmarked ? ['/home/example'] : [];
      case 'sftp_set_bookmark':
        bookmarked = !bookmarked;
        return bookmarked ? ['/home/example'] : [];
      case 'sftp_read_text':
        return { text, revision: 'original' };
      case 'sftp_save_text':
        text = args.text!;
        return { text, revision: 'changed' };
      case 'transfer_list':
        return jobs;
      case 'transfer_upload':
        jobs = [
          {
            id: 'large',
            hostId: 'host-1',
            host: 'example@ssh.example.test:22',
            direction: 'upload',
            status: 'running',
            local: '/fixture/large.bin',
            remote: '/home/example/large.bin',
            bytes: 52428800,
            total: 135266304,
            error: null,
          },
        ];
        break;
      case 'transfer_cancel':
        jobs = jobs.map(job => ({ ...job, status: 'paused' }));
        break;
      case 'transfer_retry':
        jobs = jobs.map(job => ({ ...job, status: 'complete', bytes: job.total }));
        break;
    }
    return result;
  };
  desktop.__sftpDrop = (x, y) => {
    const handler = drop.get('tauri://drag-drop');
    if (handler !== undefined) {
      const callback = callbacks.get(handler);
      callback?.({
        event: 'tauri://drag-drop',
        id: handler,
        payload: { paths: ['/fixture/large.bin'], position: { x, y } },
      });
    }
  };
};
