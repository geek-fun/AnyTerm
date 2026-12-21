import { draftPayload, modifiedText, terminalKey } from '@/views/ssh/components/terminal-input';

describe('terminal input encoding', () => {
  test('drafts cannot inject key sequences or break out of bracketed paste', () => {
    for (const text of [
      ' ',
      'a\0b',
      '\x03',
      '\x1b[201~\r',
      'a\u009bb',
      'x\u2028y',
      '中'.repeat(22000),
    ]) {
      expect(draftPayload(text, true)).toBe('');
    }
    expect(draftPayload('echo 中文', false)).toBe('echo 中文');
    expect(draftPayload('a\tb', false)).toBe('');
    expect(draftPayload('a\r\nb', false)).toBe('');
    expect(draftPayload('a\r\nb\n', true)).toBe('\x1b[200~a\rb\r\x1b[201~');
  });

  test('the toolbar respects cursor mode and consumes a single modifier', () => {
    expect(terminalKey('↑', false)).toBe('\x1b[A');
    expect(terminalKey('←', true)).toBe('\x1bOD');
    expect(terminalKey('→', true, 'ctrl')).toBe('\x1b[1;5C');
    expect(terminalKey('↓', false, 'alt')).toBe('\x1b[1;3B');
    expect(terminalKey('Ctrl+C', true, 'alt')).toBe('\x03');
    expect(modifiedText('c', 'ctrl')).toBe('\x03');
    expect(modifiedText('[', 'ctrl')).toBe('\x1b');
    expect(modifiedText(' ', 'ctrl')).toBe('\x00');
    expect(modifiedText('x', 'alt')).toBe('\x1bx');
    expect(modifiedText('中文', 'ctrl')).toBe('中文');
  });
});
