export type Modifier = 'ctrl' | 'alt';
export type Arrow = '↑' | '↓' | '→' | '←';
export type TerminalKey = Arrow | 'Tab' | 'Esc' | 'Ctrl+C';

const arrows = { '↑': 'A', '↓': 'B', '→': 'C', '←': 'D' };

export const terminalKey = (key: TerminalKey, application: boolean, modifier?: Modifier) => {
  if (key === 'Ctrl+C') return '\x03';
  if (key === 'Tab' || key === 'Esc')
    return (modifier === 'alt' ? '\x1b' : '') + (key === 'Tab' ? '\t' : '\x1b');
  const prefix = modifier ? '[1;' + (modifier === 'ctrl' ? '5' : '3') : application ? 'O' : '[';
  return '\x1b' + prefix + arrows[key];
};

export const modifiedText = (text: string, modifier?: Modifier) => {
  if (!modifier || Array.from(text).length !== 1) return text;
  if (modifier === 'alt') return '\x1b' + text;
  if (text === ' ' || text === '2') return '\x00';
  if (text === '?' || text === '8') return '\x7f';
  if (/^[3-7]$/.test(text)) return String.fromCharCode(24 + Number(text));
  if (/^[a-z@-_]$/i.test(text)) return String.fromCharCode(text.charCodeAt(0) & 31);
  return text;
};

// A draft may never carry escape sequences, a bracket terminator or an implicit Enter.
// Without bracketed paste even a tab can invoke a shell completion binding.
export const draftPayload = (draft: string, bracketed: boolean) => {
  const text = draft.replace(/\r?\n/g, '\r');
  if (!text.trim() || new TextEncoder().encode(text).length > 65536) return '';
  // eslint-disable-next-line no-control-regex
  if (/[\x00-\x08\x0a-\x0c\x0e-\x1f\x7f-\x9f\u2028\u2029]/u.test(text)) return '';
  if (!bracketed) return /[\r\t]/.test(text) ? '' : text;
  return '\x1b[200~' + text + '\x1b[201~';
};
