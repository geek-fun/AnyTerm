import type { ITheme } from '@xterm/xterm';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';

export const DEFAULT_SCROLLBACK = 5000;
export const MAX_SCROLLBACK = 100000;

export type SchemeMode = 'light' | 'dark';
export type TerminalScheme = { id: string; name: string; colors: ITheme };

const ansi = [
  'black',
  'red',
  'green',
  'yellow',
  'blue',
  'magenta',
  'cyan',
  'white',
  'brightBlack',
  'brightRed',
  'brightGreen',
  'brightYellow',
  'brightBlue',
  'brightMagenta',
  'brightCyan',
  'brightWhite',
] as const;

const palette = (
  background: string,
  foreground: string,
  selection: string,
  colors: string,
): ITheme => ({
  background: `#${background}`,
  foreground: `#${foreground}`,
  cursor: `#${foreground}`,
  selectionBackground: `#${selection}`,
  ...Object.fromEntries(ansi.map((key, index) => [key, `#${colors.split(' ')[index]}`])),
});

export const builtInSchemes: Record<SchemeMode, TerminalScheme[]> = {
  dark: [
    {
      id: 'nord',
      name: 'Nord',
      colors: palette(
        '2e3440',
        'eceff4',
        '434c5e',
        '3b4252 bf616a a3be8c ebcb8b 81a1c1 b48ead 88c0d0 e5e9f0 4c566a d57780 b4cf9d f0d399 8fbcdd c5a1be 8fbcbb eceff4',
      ),
    },
    {
      id: 'dracula',
      name: 'Dracula',
      colors: palette(
        '282a36',
        'f8f8f2',
        '44475a',
        '21222c ff5555 50fa7b f1fa8c bd93f9 ff79c6 8be9fd f8f8f2 6272a4 ff6e6e 69ff94 ffffA5 d6acff ff92df a4ffff ffffff',
      ),
    },
    {
      id: 'solarized-dark',
      name: 'Solarized Dark',
      colors: palette(
        '002b36',
        '93a1a1',
        '073642',
        '073642 dc322f 859900 b58900 268bd2 d33682 2aa198 eee8d5 586e75 cb4b16 93a1a1 a7a28d 839496 6c71c4 9cbaba fdf6e3',
      ),
    },
  ],
  light: [
    {
      id: 'solarized-light',
      name: 'Solarized Light',
      colors: palette(
        'fdf6e3',
        '40595f',
        'e5dcc6',
        '073642 ac241f 506300 795900 126da5 9e1b61 126e68 eee8d5 586e75 b63e15 557000 795900 126da5 544ba0 13736b fdf6e3',
      ),
    },
    {
      id: 'github-light',
      name: 'GitHub Light',
      colors: palette(
        'ffffff',
        '24292f',
        'cde7ff',
        '24292f cf222e 116329 4d2d00 0969da 8250df 1b7c83 6e7781 57606a a40e26 2da44e 633c01 218bff a475f9 3192aa 8c959f',
      ),
    },
  ],
};

export const importedSchemes = shallowRef<TerminalScheme[]>([]);
let loadingSchemes: Promise<void> | undefined;

export const loadTerminalSchemes = () => {
  if (!isTauri()) return Promise.resolve();
  loadingSchemes ??= invoke<TerminalScheme[]>('list_terminal_schemes')
    .then(schemes => {
      importedSchemes.value = schemes;
    })
    .finally(() => {
      loadingSchemes = undefined;
    });
  return loadingSchemes;
};

export const importTerminalScheme = async () => {
  const scheme = await invoke<TerminalScheme | null>('import_terminal_scheme');
  if (!scheme) return;
  importedSchemes.value = [
    ...importedSchemes.value.filter(entry => entry.id !== scheme.id),
    scheme,
  ].sort((a, b) => a.name.localeCompare(b.name));
};

export const terminalSchemeOptions = (mode: SchemeMode) => [
  ...builtInSchemes[mode],
  ...importedSchemes.value,
];

export const shortcutIds = ['palette', 'find', 'snippets', 'history'] as const;
export type TerminalShortcut = (typeof shortcutIds)[number];
type Shortcut = { code: string; key: string; shift: boolean; alt: boolean };
export type TerminalShortcuts = Record<TerminalShortcut, Shortcut>;

export const defaultTerminalShortcuts: TerminalShortcuts = {
  palette: { code: 'KeyP', key: 'P', shift: true, alt: false },
  find: { code: 'KeyF', key: 'F', shift: true, alt: false },
  snippets: { code: 'KeyJ', key: 'J', shift: true, alt: false },
  history: { code: 'KeyH', key: 'H', shift: true, alt: false },
};

const mac = /Mac|iPhone|iPad/.test(navigator.platform);
export const shortcutLabel = (shortcut: Shortcut) =>
  [
    mac ? '⌘' : 'Ctrl',
    shortcut.alt && (mac ? '⌥' : 'Alt'),
    shortcut.shift && (mac ? '⇧' : 'Shift'),
    shortcut.key,
  ]
    .filter(Boolean)
    .join(mac ? '' : '+');

export const readTerminalShortcut = (event: KeyboardEvent): Shortcut | undefined => {
  if (event.ctrlKey !== !mac || event.metaKey !== mac || (!event.shiftKey && !event.altKey)) return;
  if (!/^(Key[A-Z]|Digit[0-9])$/.test(event.code)) return;
  return {
    code: event.code,
    key: event.code.slice(-1),
    shift: event.shiftKey,
    alt: event.altKey,
  };
};

export const matchesTerminalShortcut = (event: KeyboardEvent, shortcut: Shortcut) => {
  const pressed = readTerminalShortcut(event);
  return (
    pressed?.code === shortcut.code &&
    pressed.shift === shortcut.shift &&
    pressed.alt === shortcut.alt
  );
};

export const fuzzyRank = (query: string, value: string) => {
  const searchable = value.toLowerCase();
  return query
    .toLowerCase()
    .trim()
    .split(/\s+/)
    .reduce((score, part) => {
      if (!Number.isFinite(score) || !part) return score;
      const position = searchable.indexOf(part);
      if (position >= 0) return score + position;
      let last = -1;
      for (const letter of part) {
        last = searchable.indexOf(letter, last + 1);
        if (last < 0) return Infinity;
      }
      return score + searchable.length + last;
    }, 0);
};
