import type { IMarker, Terminal, ILink } from '@xterm/xterm';
import { ref } from 'vue';
import { insertableCommand } from './command-capture';

export type CommandBlock = {
  id: number;
  command: string;
  cwd: string;
  output: string;
  started: number;
  duration?: number;
  exit?: number;
};

export { sameSshTarget } from '@/common/hosts';

// Filter remote metadata before putting it in the workspace chrome.
// eslint-disable-next-line no-control-regex
const unsafeText = /[\x00-\x1f\x7f-\x9f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/u;
export const safeShellLabel = (text: string) =>
  text.length <= 255 && !unsafeText.test(text) ? text.trim() : '';

export const remotePath = (path: string) => {
  if (!path.startsWith('/') || path.startsWith('//') || path.length > 4096 || unsafeText.test(path))
    return '';
  const parts: string[] = [];
  for (const part of path.split('/')) {
    if (part === '..') parts.pop();
    else if (part && part !== '.') parts.push(part);
  }
  return '/' + parts.join('/');
};

export const shellDirectory = (code: number, data: string) => {
  if (code === 633 && data.startsWith('P;Cwd=')) {
    return remotePath(
      data
        .slice(6)
        .replace(/\\x([0-9a-f]{2})|\\\\/gi, (_, hex) =>
          hex ? String.fromCharCode(parseInt(hex, 16)) : '\\',
        ),
    );
  }
  if (code === 7 && /^file:\/\/[^/]*\//.test(data)) {
    try {
      return remotePath(decodeURIComponent(data.replace(/^file:\/\/[^/]*/, '')));
    } catch {
      return '';
    }
  }
  return '';
};

export const shellHostHint = (code: number, data: string): { host?: string; user?: string } => {
  if (code === 7 && /^file:\/\/([^/]+)\//.test(data)) {
    const match = /^file:\/\/([^/]+)\//.exec(data);
    const host = safeShellLabel(match?.[1] ?? '');
    if (host && host.toLowerCase() !== 'localhost' && host !== '127.0.0.1') {
      return { host };
    }
  }
  if (code === 633) {
    if (data.startsWith('P;Host=')) {
      const host = safeShellLabel(data.slice(7));
      if (host) return { host };
    }
    if (data.startsWith('P;User=')) {
      const user = safeShellLabel(data.slice(7));
      if (user) return { user };
    }
  }
  return {};
};

/**
 * Extracts an untrusted remote-hop hint from an entered CLI command such as
 * `ssh prod-db`, `docker exec -it api bash`, or `kubectl exec ...`.
 * Never used to retarget SFTP or authorize tools; only used to warn about mismatch.
 */
export const commandHopHint = (
  command: string,
): { host?: string; user?: string; unverified?: boolean } => {
  const trimmed = command.trim();
  if (!trimmed) return {};
  const words = trimmed.split(/\s+/);
  let index = 0;
  const skipOptions = (withValue: RegExp) => {
    while (words[index]?.startsWith('-')) {
      const option = words[index++];
      if (option === '--') break;
      if (withValue.test(option)) index++;
    }
  };
  if (words[0] === 'sudo') {
    index++;
    skipOptions(/^(?:-[ughpCT]|--user|--group|--host|--prompt|--close-from|--command-timeout)$/);
    if (words.slice(1, index).some(option => /^-[is]|^--(?:login|shell)$/.test(option)))
      return { unverified: true };
  }
  const tool = words[index++];
  if (tool === 'su' || (index > 1 && /^(?:ba|z|fi)?sh$/.test(tool))) return { unverified: true };
  if (tool === 'ssh') {
    skipOptions(/^-[bBcDEeFIiJLlmOoPpQRSWw]$/);
    const target = /^([\w.-]+@)?([\w.:[\]-]+)$/.exec(words[index] ?? '');
    return { host: target?.[2], user: target?.[1]?.slice(0, -1), unverified: true };
  }
  if (tool === 'kubectl' || tool === 'docker' || tool === 'podman') {
    const kube = tool === 'kubectl';
    const options = kube
      ? /^(?:-n|--namespace|-c|--container|--context|--kubeconfig)$/
      : /^(?:-e|--env|-u|--user|-w|--workdir|--env-file|--context)$/;
    skipOptions(options);
    if (words[index++] !== 'exec') return {};
    skipOptions(options);
    const name = words[index] ?? '';
    return {
      host: /^[\w./-]+$/.test(name) ? (kube ? 'pod:' : 'container:') + name : undefined,
      unverified: true,
    };
  }
  return {};
};

export const historyCompletion = (prefix: string, commands: string[]) => {
  if (prefix.length < 2 || prefix.startsWith(' ')) return '';
  const scores = new Map<string, number>();
  commands.forEach((text, index) => {
    if (text.length > prefix.length && text.startsWith(prefix) && insertableCommand(text)) {
      scores.set(text, (scores.get(text) ?? 0) + 1 / (index + 4));
    }
  });
  return [...scores].sort((a, b) => b[1] - a[1])[0]?.[0].slice(prefix.length) ?? '';
};

export const fileMatches = (line: string, cwd: string) => {
  const matches: { path: string; index: number; text: string }[] = [];
  // Match path tokens, including common compiler locations such as src/main.rs:17:5.
  const pattern =
    /(?:^|[\s"'(=])((?:(?:\.{1,2}\/|\/|[\w.-]+\/)[^\s"'<>()[\]{}:,;]+|[\w-]+(?:\.[\w-]+)+))(?=:\d+|[\s"'()[\]{}:,;]|$)/gu;
  for (const m of line.matchAll(pattern)) {
    const text = m[1];
    if (text.endsWith('/') || text.startsWith('//') || text.includes('://')) continue;
    // Bare dots also occur in hostnames and code. Require a known file suffix or source location.
    if (
      !text.includes('/') &&
      !/\.(?:[cm]?[jt]sx?|vue|svelte|html|css|scss|rs|py|go|java|rb|cpp|cc|c|h|sh|bash|zsh|fish|json|toml|ya?ml|ini|conf|md|txt|sql)$/i.test(
        text,
      ) &&
      !/^:\d+:\d+/.test(line.slice(m.index + m[0].length))
    )
      continue;
    const path = remotePath(
      text.startsWith('/') ? text : cwd ? cwd.replace(/\/$/, '') + '/' + text : '',
    );
    if (path && path !== '/')
      matches.push({ path, text, index: m.index + m[0].length - text.length });
  }
  return matches;
};

export const integrateShell = (
  terminal: Terminal,
  enabled: () => boolean,
  check: () => void,
  completed: (block: CommandBlock) => void,
  openFile: (path: string) => void,
  identityNonce: string,
) => {
  const cwd = ref('');
  const hostHint = ref('');
  const userHint = ref('');
  const elevated = ref(false);
  const uncertain = ref(false);
  const hopTarget = ref('');
  const displayDirectory = ref('');
  const observeCommand = (command: string) => {
    if (!enabled()) return;
    const hop = commandHopHint(command);
    if (!hop.unverified) return;
    uncertain.value = true;
    hopTarget.value = safeShellLabel(hop.host ?? '');
    hostHint.value = '';
    userHint.value = '';
    elevated.value = false;
    cwd.value = '';
    displayDirectory.value = '';
  };
  const blocks = ref<CommandBlock[]>([]);
  const prompt = ref(false);
  let dirty = false;
  const canRun = () => {
    const buffer = terminal.buffer.active;
    return (
      !!input &&
      !input.marker.isDisposed &&
      !dirty &&
      prompt.value &&
      buffer.type === 'normal' &&
      buffer.baseY + buffer.cursorY === input.marker.line &&
      buffer.cursorX === input.column &&
      !buffer.getLine(input.marker.line)?.translateToString(true, input.column)
    );
  };
  let marker: IMarker | undefined;
  let column = 0;
  let sequence = 0;
  let pending = '';
  let input: { marker: IMarker; column: number } | undefined;
  const resetInput = () => {
    input?.marker.dispose();
    input = undefined;
    pending = '';
  };
  // An edited or redrawn line may not match the typed keys. Use only the visible
  // input span for the in-memory title. Never pass it to persistent history.
  const visibleCommand = () => {
    if (!input || input.marker.isDisposed) return '';
    const buffer = terminal.buffer.normal;
    const end = buffer.baseY + buffer.cursorY;
    if (end - input.marker.line > 16) return '';
    let text = '';
    for (let y = input.marker.line; y <= end; y++) {
      const line = buffer.getLine(y);
      if (!line || (y > input.marker.line && !line.isWrapped)) break;
      text += line.translateToString(
        y === end,
        y === input.marker.line ? input.column : 0,
        y === end ? buffer.cursorX : undefined,
      );
    }
    return !text.startsWith(' ') && insertableCommand(text) ? text : '';
  };
  let running: CommandBlock | undefined;
  // Track line-relative paths against the directory in effect when output was written.
  const directories: { marker: IMarker; cwd: string }[] = [];
  const finish = (exit?: number) => {
    if (!running) return;
    running.duration = Date.now() - running.started;
    running.exit = exit;
    const b = terminal.buffer.normal;
    if (marker && !marker.isDisposed) {
      const end = b.baseY + b.cursorY;
      const lines = [];
      for (let y = Math.max(marker.line, end - 80); y <= end; y++) {
        const line = b.getLine(y);
        lines.push(
          line?.translateToString(
            true,
            y === marker.line ? column : 0,
            y === end ? b.cursorX : undefined,
          ) ?? '',
        );
      }
      running.output = lines.join('\n').trimEnd().slice(-8192);
    }
    marker?.dispose();
    marker = undefined;
    const block = running;
    running = undefined;
    completed(block);
  };
  const reset = () => {
    marker?.dispose();
    marker = undefined;
    resetInput();
    prompt.value = false;
    cwd.value = '';
    hostHint.value = '';
    userHint.value = '';
    elevated.value = false;
    uncertain.value = false;
    hopTarget.value = '';
    displayDirectory.value = '';
    running = undefined;
    blocks.value = [];
    directories.splice(0).forEach(d => d.marker.dispose());
  };
  const handle = (code: number, data: string) => {
    if (!enabled() || terminal.buffer.active.type !== 'normal' || data.length > 8192) return false;
    if (code === 633 && data.startsWith('P;AnyTermIdentity=')) {
      const [nonce, uid, name] = data.slice('P;AnyTermIdentity='.length).split(';');
      // Ordinary terminal output cannot clear a hop warning or a privileged shell marker.
      if (!identityNonce || nonce !== identityNonce) return true;
      userHint.value = safeShellLabel(name ?? '');
      elevated.value = uid === '0' || userHint.value === 'root';
      uncertain.value = !userHint.value;
      hopTarget.value = '';
      hostHint.value = '';
      return true;
    }
    const hint = shellHostHint(code, data);
    if (hint.host && hint.host !== hostHint.value) {
      if (hostHint.value) {
        userHint.value = '';
      }
      hostHint.value = hint.host;
      cwd.value = '';
      displayDirectory.value = '';
    }
    if (code === 633 && data.startsWith('P;User=')) {
      userHint.value = hint.user ?? '';
      elevated.value ||= userHint.value === 'root';
    }
    const path = shellDirectory(code, data);
    if ((code === 633 && data.startsWith('P;Cwd=')) || (code === 7 && data.startsWith('file://'))) {
      const windows = data.slice(6).replace(/\\\\/g, '\\');
      displayDirectory.value =
        path ||
        (code === 633 &&
        /^[A-Za-z]:\\/.test(windows) &&
        windows.length <= 4096 &&
        !unsafeText.test(windows)
          ? windows
          : '');
      if (!path) cwd.value = '';
    }
    if (path && path !== cwd.value) {
      cwd.value = path;
      const position = terminal.registerMarker();
      if (position) directories.push({ marker: position, cwd: path });
      while (directories.length > 128 || directories[0]?.marker.isDisposed)
        directories.shift()?.marker.dispose();
      return true;
    }
    if (code === 7) return false;
    const [kind, value] = data.split(';', 2);
    if (kind === 'A' || kind === 'B') {
      if (kind === 'A') finish();
      if (!prompt.value) dirty = false;
      prompt.value = true;
      resetInput();
      if (kind === 'B') {
        const position = terminal.registerMarker();
        if (position) input = { marker: position, column: terminal.buffer.normal.cursorX };
      }
    } else if (kind === 'C') {
      check();
      if (running) return true;
      prompt.value = false;
      marker = terminal.registerMarker();
      column = terminal.buffer.active.cursorX;
      const command = pending || visibleCommand();
      observeCommand(command);
      blocks.value.unshift({
        id: ++sequence,
        command,
        cwd: cwd.value,
        output: '',
        started: Date.now(),
      });
      if (blocks.value.length > 100) blocks.value.pop();
      running = blocks.value[0];
      resetInput();
    } else if (kind === 'D') {
      finish(/^\d{1,9}$/.test(value) ? Number(value) : undefined);
      prompt.value = false;
      resetInput();
    } else return false;
    return true;
  };
  const handlers = [7, 133, 633].map(code =>
    terminal.parser.registerOscHandler(code, data => handle(code, data)),
  );
  const links = terminal.registerLinkProvider({
    provideLinks: (row, callback) => {
      const buffer = terminal.buffer.active;
      const line = buffer.getLine(row - 1);
      if (!enabled() || buffer.type !== 'normal' || !line) {
        callback(undefined);
        return;
      }
      const dir = [...directories].reverse().find(d => !d.marker.isDisposed && d.marker.line < row);
      // xterm ranges use cell coordinates, not JS string offsets (CJK and combining marks).
      const offsets: number[] = [];
      let text = '';
      for (let x = 0; x < line.length; x++) {
        const cell = line.getCell(x);
        if (!cell?.getWidth()) continue;
        const token = cell.getChars() || ' ';
        for (let i = 0; i < token.length; i++) offsets.push(x + 1);
        text += token;
      }
      offsets.push(line.length + 1);
      callback(
        fileMatches(text, dir?.cwd ?? '').map<ILink>(match => ({
          range: {
            start: { x: offsets[match.index], y: row },
            end: { x: offsets[match.index + match.text.length] - 1, y: row },
          },
          text: match.text,
          activate: () => {
            if (enabled() && !terminal.hasSelection()) openFile(match.path);
          },
        })),
      );
    },
  });
  return {
    cwd,
    hostHint,
    userHint,
    elevated,
    uncertain,
    hopTarget,
    displayDirectory,
    observeCommand,
    blocks,
    prompt,
    canRun,
    commandRunning: () => !!running,
    markInput: () => (dirty = true),
    reset,
    finish,
    submitted: (text: string) => {
      if (enabled() && prompt.value) pending = text;
    },
    dispose: () => {
      reset();
      links.dispose();
      handlers.forEach(h => h.dispose());
    },
  };
};
