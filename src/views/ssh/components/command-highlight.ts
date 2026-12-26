import type { IDisposable, ITheme, Terminal } from '@xterm/xterm';

type Token = {
  start: number;
  end: number;
  color: 'green' | 'blue' | 'cyan' | 'yellow' | 'magenta';
};

// A bounded lexical pass on the visible input only. Never evaluate or rewrite shell text.
export const commandTokens = (text: string) => {
  const tokens: Token[] = [];
  let command = true;
  const pattern = /"(?:\\.|[^"\\])*"?|'[^']*'?|[|&;]+|[^\s"'|&;]+/gu;
  for (const match of text.matchAll(pattern)) {
    const value = match[0];
    const separator = /^[|&;]/.test(value);
    const color = separator
      ? 'magenta'
      : /^["']/.test(value)
        ? 'yellow'
        : command
          ? 'green'
          : value.startsWith('-')
            ? 'cyan'
            : /[/\\]/.test(value)
              ? 'blue'
              : undefined;
    if (color) tokens.push({ start: match.index, end: match.index + value.length, color });
    command = separator;
    if (tokens.length >= 64) break;
  }
  return tokens;
};

export const commandHighlight = (terminal: Terminal) => {
  const marks: IDisposable[] = [];
  const clear = () => marks.splice(0).forEach(mark => mark.dispose());
  const draw = (text: string, theme: ITheme) => {
    clear();
    const buffer = terminal.buffer.active;
    if (!text || text.length > 1024 || buffer.type !== 'normal') return;
    const line = buffer.getLine(buffer.baseY + buffer.cursorY);
    if (!line) return;
    const offsets: number[] = [];
    let length = 0;
    // Walk cells backwards: a single grapheme can span two cells and many UTF-16 units.
    for (let x = buffer.cursorX - 1; x >= 0 && length < text.length; x--) {
      const cell = line.getCell(x);
      if (!cell?.getWidth()) continue;
      if (!cell.isAttributeDefault()) return;
      length += cell.getChars().length || 1;
      offsets[text.length - length] = x;
    }
    if (length !== text.length) return;
    offsets[text.length] = buffer.cursorX;
    const marker = terminal.registerMarker();
    if (!marker) return;
    marks.push(marker);
    for (const { start, end, color } of commandTokens(text)) {
      const x = offsets[start];
      if (x === undefined || !offsets[end] || !theme[color]) continue;
      const decoration = terminal.registerDecoration({
        marker,
        x,
        width: offsets[end] - x,
        foregroundColor: theme[color],
      });
      if (decoration) marks.push(decoration);
    }
  };
  return { clear, draw };
};
