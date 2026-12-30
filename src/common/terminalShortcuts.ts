import { isOhos, supportsLocalShell } from '@/composables/usePlatform';
export const shortcutGroups = {
  tabs: ['new-local-terminal', 'close-tab', 'next-tab', 'previous-tab'],
  clipboard: ['copy-terminal', 'paste-terminal'],
  tools: ['palette', 'find', 'snippets', 'history'],
} as const;

export const visibleShortcutGroups = !supportsLocalShell
  ? { ...shortcutGroups, tabs: shortcutGroups.tabs.filter(id => id !== 'new-local-terminal') }
  : shortcutGroups;

export type TerminalShortcut = (typeof shortcutGroups)[keyof typeof shortcutGroups][number];
export type Shortcut = {
  key: string;
  ctrl: boolean;
  meta: boolean;
  shift: boolean;
  alt: boolean;
};
export type TerminalShortcuts = Record<TerminalShortcut, Shortcut | null>;

const shortcutIds = Object.values(shortcutGroups).flat();
export const isTerminalShortcut = (id: string): id is TerminalShortcut =>
  (shortcutIds as readonly string[]).includes(id);

export const isMac = !isOhos && /Mac/.test(navigator.platform);
export const completionShortcut = isMac ? '⌥ →' : 'Alt →';
const primary = (key: string, shift: boolean): Shortcut => ({
  key,
  ctrl: !isMac,
  meta: isMac,
  shift,
  alt: false,
});
const tab = (shift: boolean): Shortcut => ({
  key: 'Tab',
  ctrl: true,
  meta: false,
  shift,
  alt: false,
});

export const defaultTerminalShortcuts: TerminalShortcuts = {
  'new-local-terminal': primary('T', !isMac),
  'close-tab': primary('W', !isMac),
  'next-tab': tab(false),
  'previous-tab': tab(true),
  'copy-terminal': primary('C', !isMac),
  'paste-terminal': primary('V', !isMac),
  palette: primary('P', true),
  find: primary('F', true),
  snippets: primary('J', true),
  history: primary('H', true),
};

const labelParts = (shortcut: Shortcut, symbols: boolean) => [
  shortcut.ctrl && (symbols ? '⌃' : 'Ctrl'),
  shortcut.alt && (symbols ? '⌥' : 'Alt'),
  shortcut.shift && (symbols ? '⇧' : 'Shift'),
  shortcut.meta && (symbols ? '⌘' : 'Command'),
  shortcut.key,
];
export const shortcutLabel = (shortcut: Shortcut | null) =>
  shortcut
    ? labelParts(shortcut, isMac)
        .filter(Boolean)
        .join(isMac ? '' : '+')
    : undefined;
export const shortcutAria = (shortcut: Shortcut | null) =>
  shortcut ? labelParts(shortcut, false).filter(Boolean).join(' + ') : undefined;

const isKey = (key: string) => /^(?:[A-Z0-9]|Tab)$/.test(key);
// WebKitGTK can report Shift+Tab as Unidentified while keeping the physical Tab code.
export const isShortcutTab = (event: KeyboardEvent) => event.key === 'Tab' || event.code === 'Tab';
export const ignoreShortcutEvent = (event: KeyboardEvent) =>
  event.isComposing ||
  event.key === 'Process' ||
  event.key === 'Dead' ||
  event.getModifierState('AltGraph');

export const readTerminalShortcut = (event: KeyboardEvent): Shortcut | undefined => {
  const { ctrlKey: ctrl, metaKey: meta, shiftKey: shift, altKey: alt } = event;
  if (ignoreShortcutEvent(event)) return;
  // Use the typed letter on non-US layouts. Option and shifted digits may produce symbols.
  const typedKey = event.key.toUpperCase();
  const key = isShortcutTab(event)
    ? 'Tab'
    : isKey(typedKey)
      ? typedKey
      : /^(?:Key[A-Z]|Digit[0-9])$/.test(event.code)
        ? event.code.slice(-1)
        : '';
  if (key) return { key, ctrl, meta, shift, alt };
};

export const sameShortcut = (left: Shortcut, right: Shortcut | null) =>
  right !== null &&
  left.key === right.key &&
  left.ctrl === right.ctrl &&
  left.meta === right.meta &&
  left.shift === right.shift &&
  left.alt === right.alt;

export const assignedShortcut = (bindings: TerminalShortcuts, key: Shortcut) =>
  shortcutIds.find(id => sameShortcut(key, bindings[id]));

export const shortcutConflict = (
  bindings: TerminalShortcuts,
  id: TerminalShortcut,
  key: Shortcut,
) => shortcutIds.find(other => other !== id && sameShortcut(key, bindings[other]));

export const canAssignShortcut = (id: TerminalShortcut, key: Shortcut) => {
  if (key.key === 'Tab') return key.ctrl && !key.meta && !key.alt;
  if (key.ctrl !== !isMac || key.meta !== isMac) return false;
  if (!isMac) return key.shift || key.alt;
  if (key.alt && !key.shift && ['H', 'M'].includes(key.key)) return false;
  if (key.shift && !key.alt && ['W', 'Z'].includes(key.key)) return false;
  if (key.shift || key.alt) return true;
  const nativeEdit = { C: 'copy-terminal', V: 'paste-terminal', W: 'close-tab' };
  if (key.key in nativeEdit) return nativeEdit[key.key as keyof typeof nativeEdit] === id;
  return !['A', 'H', 'M', 'Q', 'X', 'Z'].includes(key.key);
};

const storedShortcut = (saved: unknown): Shortcut | null | undefined => {
  if (saved === null) return null;
  if (typeof saved !== 'object' || !saved) return;
  const { key, code, ctrl, meta, shift, alt } = saved as Partial<Shortcut> & { code?: string };
  if (
    typeof key !== 'string' ||
    !isKey(key) ||
    typeof shift !== 'boolean' ||
    typeof alt !== 'boolean'
  )
    return;
  if (typeof ctrl === 'boolean' && typeof meta === 'boolean')
    return { key, ctrl, meta, shift, alt };
  if (code === `Key${key}` || code === `Digit${key}`) return { ...primary(key, shift), alt };
};

export const restoreTerminalShortcuts = (saved: unknown): TerminalShortcuts => {
  const bindings = {} as TerminalShortcuts;
  const records = (saved ?? {}) as Partial<Record<TerminalShortcut, unknown>>;
  const used: Shortcut[] = [];
  // Reserve saved bindings before filling defaults for actions added in an upgrade.
  for (const id of shortcutIds) {
    const key = storedShortcut(records[id]);
    if (key === undefined) continue;
    bindings[id] = key && !used.some(other => sameShortcut(key, other)) ? key : null;
    if (bindings[id]) used.push(bindings[id]);
  }
  for (const id of shortcutIds) {
    if (id in bindings) continue;
    const key = defaultTerminalShortcuts[id];
    bindings[id] = key && !used.some(other => sameShortcut(key, other)) ? key : null;
    if (bindings[id]) used.push(bindings[id]);
  }
  return bindings;
};

export const shortcutActionKey = (id: TerminalShortcut) =>
  ({
    'new-local-terminal': 'localTerminal.openDefault',
    'close-tab': 'terminalExperience.closeActiveTab',
    'next-tab': 'terminalShortcuts.nextTab',
    'previous-tab': 'terminalShortcuts.previousTab',
    'copy-terminal': 'terminalShortcuts.copy',
    'paste-terminal': 'terminalShortcuts.paste',
    palette: 'terminalExperience.palette',
    find: 'terminalExperience.find',
    snippets: 'terminalExperience.snippets',
    history: 'terminalExperience.history',
  })[id];
