import type { ITheme } from '@xterm/xterm';

export const displayDefaults = {
  family: '',
  fontSize: 13,
  lineHeight: 1.1,
  letterSpacing: 0,
  minimumContrastRatio: 4.5,
  width: '15-graphemes' as '15-graphemes' | '15' | '6',
};
export type TerminalDisplay = typeof displayDefaults;

export const displayLimits = {
  fontSize: [9, 36, 1],
  lineHeight: [1, 2, 0.1],
  letterSpacing: [0, 5, 1],
  minimumContrastRatio: [1, 21, 0.5],
} as const;

export const normalizeDisplay = (value?: Partial<TerminalDisplay> | null): TerminalDisplay => {
  const result = { ...displayDefaults };
  if (!value) return result;
  for (const key of Object.keys(displayLimits) as (keyof typeof displayLimits)[]) {
    const n = value[key];
    const [min, max, step] = displayLimits[key];
    if (typeof n === 'number' && n >= min && n <= max)
      result[key] = Number((Math.round(n / step) * step).toFixed(1));
  }
  if (value.width === '15' || value.width === '6') result.width = value.width;
  if (typeof value.family === 'string' && /^[\p{L}\p{M}\p{N} ._()+-]{0,80}$/u.test(value.family))
    result.family = value.family.trim();
  return result;
};

export const terminalFont = (family: string) =>
  [
    family,
    'Menlo',
    'Consolas',
    'DejaVu Sans Mono',
    'Symbols Nerd Font Mono',
    'Symbols Nerd Font',
    'PowerlineSymbols',
    'Courier New',
  ]
    .filter(Boolean)
    .map(name => '"' + name + '"')
    .join(', ') + ', monospace';

export const terminalOptions = (value: TerminalDisplay) => {
  const { family, width: _width, ...options } = normalizeDisplay(value);
  return { ...options, fontFamily: terminalFont(family) };
};

// Both default workspaces use a dark terminal surface. Leave imported palettes intact.
export const defaultAnsi: ITheme = {
  black: '#191b20',
  red: '#ff8989',
  green: '#85d69b',
  yellow: '#efc56e',
  blue: '#83b4ff',
  magenta: '#c8a1f8',
  cyan: '#6ed6db',
  white: '#d5dbe4',
  brightBlack: '#939dab',
  brightRed: '#ffaaaa',
  brightGreen: '#adf1ba',
  brightYellow: '#ffe093',
  brightBlue: '#a5cdff',
  brightMagenta: '#dfbaff',
  brightCyan: '#99edec',
  brightWhite: '#ffffff',
};
