import {
  fileMatches,
  historyCompletion,
  remotePath,
  shellDirectory,
  sameSshTarget,
} from '@/views/ssh/components/shell-integration';

describe('shell metadata remains local to the active SSH transport', () => {
  test('decodes shell directory formats and rejects malformed or unsafe paths', () => {
    expect(shellDirectory(7, 'file://build/work/a%20b')).toBe('/work/a b');
    expect(shellDirectory(633, 'P;Cwd=/work/a\\x3bb')).toBe('/work/a;b');
    expect(shellDirectory(633, 'P;Cwd=/work/a\\\\x3bb')).toBe('/work/a\\x3bb');
    expect(shellDirectory(7, 'file://build/tmp/%ff')).toBe('');
    expect(shellDirectory(7, 'file://host/tmp/%00etc')).toBe('');
    expect(shellDirectory(633, 'P;Cwd=relative')).toBe('');
    expect(remotePath('//other/path')).toBe('');
    expect(remotePath('/work/../src/./a.ts')).toBe('/src/a.ts');
  });
  test('paths resolve only inside the reporting terminal and ignore web links', () => {
    const line = '中文 ./lib/run.ts:32:9 (../README.md) /tmp/log https://host/test.js';
    const matches = fileMatches(line, '/srv/work');
    expect(matches.map(m => m.path)).toEqual([
      '/srv/work/lib/run.ts',
      '/srv/README.md',
      '/tmp/log',
    ]);
    expect(matches.every(m => line.slice(m.index, m.index + m.text.length) === m.text)).toBe(true);
    expect(fileMatches(line, '').map(m => m.path)).toEqual(['/tmp/log']);
  });
  test('bare domains and identifiers stay plain text while file locations open', () => {
    const line = 'github.com example.org console.log std.io vite.config.ts sample.abc:10:2';
    expect(fileMatches(line, '/work').map(m => m.text)).toEqual(['vite.config.ts', 'sample.abc']);
  });
  test('automatic tmux retry requires the same authentication and route', () => {
    const host = {
      name: 'Example',
      id: 'host',
      host: 'example.test',
      port: 22,
      username: '',
      secretId: 'key',
      routeHops: ['a', 'b'],
    };
    expect(sameSshTarget(host, { ...host, name: 'Updated', routeHops: ['a', 'b'] })).toBe(true);
    for (const change of [
      { secretId: 'new' },
      { authMethod: 'agent' as const },
      { routeHops: ['b', 'a'] },
      { useSystemProxy: true },
      { identityFile: '/new' },
      { agentIdentity: 'other' },
    ]) {
      expect(sameSshTarget(host, { ...host, ...change })).toBe(false);
    }
  });
  test('suggests a suffix without control codes and ranks repetition and recency', () => {
    expect(historyCompletion('git', ['git add', 'git status', 'git status'])).toBe(' status');
    expect(historyCompletion('git', ['git add', 'git status'])).toBe(' add');
    expect(historyCompletion('git', ['git', 'git status\npwd', 'git\u001b[D'])).toBe('');
    expect(historyCompletion(' g', [' git status'])).toBe('');
  });
});
