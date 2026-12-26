import { commandTokens } from '@/views/ssh/components/command-highlight';
import {
  commandHopHint,
  safeShellLabel,
  shellHostHint,
} from '@/views/ssh/components/shell-integration';
import { normalizeDisplay, displayDefaults, terminalOptions } from '@/common/terminalDisplay';

describe('terminal display boundaries', () => {
  test('limits corrupted persisted metrics and rejects CSS tokens in font names', () => {
    expect(
      normalizeDisplay({
        family: 'bad";color:red',
        lineHeight: 0,
        fontSize: NaN,
        minimumContrastRatio: 23,
        letterSpacing: -5,
      }),
    ).toEqual(displayDefaults);
    expect(
      terminalOptions({ ...displayDefaults, family: 'JetBrainsMono Nerd Font' }).fontFamily,
    ).toMatch(/^"JetBrainsMono Nerd Font"/);
    expect(normalizeDisplay({ width: '6', fontSize: 18 })).toMatchObject({
      width: '6',
      fontSize: 18,
    });
  });
  test('only plain labels can reach chrome', () => {
    for (const label of ['\x07root', 'admin\u202e', 'x\nuser', 'x'.repeat(256)])
      expect(safeShellLabel(label)).toBe('');
    expect(shellHostHint(633, 'P;User=root')).toEqual({ user: 'root' });
    expect(shellHostHint(633, 'P;User=\u2067root')).toEqual({});
  });
  test('identifies uncertain jumps without assuming they succeeded', () => {
    expect(commandHopHint('sudo -iu postgres')).toMatchObject({ unverified: true });
    expect(commandHopHint('sudo -u postgres -i')).toEqual({ unverified: true });
    expect(commandHopHint('sudo --user postgres --shell')).toEqual({ unverified: true });
    expect(commandHopHint('su - root')).toEqual({ unverified: true });
    expect(commandHopHint('ssh -t -p 2022 admin@db')).toEqual({
      host: 'db',
      user: 'admin',
      unverified: true,
    });
    expect(commandHopHint('docker exec -it -u root api sh').host).toBe('container:api');
    expect(commandHopHint('kubectl -n test exec -it api -- bash').host).toBe('pod:api');
    expect(commandHopHint('echo sudo -i')).toEqual({});
    expect(commandHopHint('sudo ls -s')).toEqual({});
  });
  test('highlighting respects quoted text, pipes and a bounded decoration count', () => {
    const line = 'git commit -m "你好 🦀" | grep ./log';
    expect(commandTokens(line).map(span => line.slice(span.start, span.end))).toEqual([
      'git',
      '-m',
      '"你好 🦀"',
      '|',
      'grep',
      './log',
    ]);
    expect(commandTokens('ls '.repeat(1000))).toHaveLength(1);
    expect(commandTokens('ls | '.repeat(1000))).toHaveLength(64);
  });
});
