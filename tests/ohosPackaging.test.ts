import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = resolve(__dirname, '..');
const versionHelperUrl = pathToFileURL(join(root, 'scripts', 'ohos-version.mjs')).href;
const checkerPath = join(root, 'scripts', 'check-ohos-package.py');
const { version: currentVersion } = JSON.parse(
  readFileSync(join(root, 'package.json'), 'utf8'),
) as { version: string };

const evalVersionHelper = (version: string, build?: string) => {
  const script = `import { computeOhosVersionCode } from ${JSON.stringify(versionHelperUrl)}; console.log(JSON.stringify(computeOhosVersionCode(${JSON.stringify(version)}, ${build === undefined ? 'undefined' : JSON.stringify(build)})));`;
  return spawnSync(process.execPath, ['--input-type=module', '-e', script], {
    encoding: 'utf8',
  });
};

const buildSyntheticArchives = (
  dir: string,
  options: { versionCode: number; includeAuthSkill?: boolean },
) => {
  const script = `
import io, json, sys
from pathlib import Path
from zipfile import ZipFile

out_dir = Path(sys.argv[1])
version = sys.argv[2]
version_code = int(sys.argv[3])
include_auth = sys.argv[4] == '1'

skills = [{
    'entities': ['entity.system.home'],
    'actions': ['ohos.want.action.home'],
}]
if include_auth:
    skills.append({
        'entities': ['entity.system.browsable'],
        'actions': ['ohos.want.action.viewData'],
        'uris': [{'scheme': 'anyterm', 'host': 'auth'}],
    })

elf = b'\\x7fELF\\x02\\x01' + b'\\x00' * 12 + b'\\xb7\\x00' + b'\\x00' * 16

def make_hap(debug):
    buf = io.BytesIO()
    with ZipFile(buf, 'w') as zf:
        zf.writestr('module.json', json.dumps({
            'app': {
                'debug': debug,
                'bundleName': 'club.geekfun.anyterm',
                'versionName': version,
                'versionCode': version_code,
            },
            'module': {
                'mainElement': 'EntryAbility',
                'deviceTypes': ['2in1', 'phone', 'tablet'],
                'abilities': [{'name': 'EntryAbility', 'skills': skills}],
                'requestPermissions': [
                    {'name': 'ohos.permission.INTERNET'},
                    {
                        'name': 'ohos.permission.MICROPHONE',
                        'usedScene': {'abilities': ['EntryAbility'], 'when': 'inuse'},
                    },
                ],
            },
        }))
        zf.writestr('libs/arm64-v8a/libanyterm_lib.so', elf)
    return buf.getvalue()

(out_dir / 'debug.hap').write_bytes(make_hap(True))
with ZipFile(out_dir / 'release.app', 'w') as zf:
    zf.writestr('pack.info', json.dumps({
        'summary': {
            'app': {'bundleName': 'club.geekfun.anyterm'},
            'modules': [{'apiVersion': {'compatible': 20, 'releaseType': 'Release', 'target': 26}}],
        },
    }))
    zf.writestr('entry-default.hap', make_hap(False))
`;
  execFileSync('python3', [
    '-c',
    script,
    dir,
    currentVersion,
    String(options.versionCode),
    options.includeAuthSkill ? '1' : '0',
  ]);
  return {
    releaseApp: join(dir, 'release.app'),
    debugHap: join(dir, 'debug.hap'),
  };
};

test('HarmonyOS versionCode decouples resubmission builds from package.json version', () => {
  const first = evalVersionHelper('0.1.0');
  expect(first.status).toBe(0);
  expect(JSON.parse(first.stdout)).toEqual({ build: 1, versionCode: 10001 });

  const resubmission = evalVersionHelper('0.1.0', '2');
  expect(resubmission.status).toBe(0);
  expect(JSON.parse(resubmission.stdout)).toEqual({ build: 2, versionCode: 10002 });

  const nextPatch = evalVersionHelper('0.1.1', '1');
  expect(nextPatch.status).toBe(0);
  expect(JSON.parse(nextPatch.stdout)).toEqual({ build: 1, versionCode: 10101 });

  for (const [version, build] of [
    ['0.1.0-rc.1', '1'],
    ['0.1.0', '0'],
    ['0.1.0', '100'],
    ['0.1.0', 'abc'],
  ] as const) {
    const invalid = evalVersionHelper(version, build);
    expect(invalid.status).not.toBe(0);
  }
});

test('HarmonyOS package checker enforces decoupled build codes and absent auth callback', () => {
  const dir = mkdtempSync(join(tmpdir(), 'anyterm-ohos-check-'));
  try {
    const { versionCode: build1Code } = JSON.parse(
      evalVersionHelper(currentVersion, '1').stdout,
    ) as { versionCode: number };
    const { versionCode: build2Code } = JSON.parse(
      evalVersionHelper(currentVersion, '2').stdout,
    ) as { versionCode: number };

    const valid = buildSyntheticArchives(dir, { versionCode: build2Code });
    const ok = spawnSync(
      'python3',
      [checkerPath, valid.releaseApp, '--debug', valid.debugHap, '--build', '2'],
      { encoding: 'utf8' },
    );
    expect(ok.status).toBe(0);
    expect(ok.stdout).toContain(`club.geekfun.anyterm ${currentVersion} (${build2Code})`);

    const mismatch = spawnSync('python3', [checkerPath, valid.releaseApp, '--build', '1'], {
      encoding: 'utf8',
    });
    expect(mismatch.status).not.toBe(0);
    expect(mismatch.stderr).toContain('version');

    const withAuth = buildSyntheticArchives(dir, {
      versionCode: build1Code,
      includeAuthSkill: true,
    });
    const rejected = spawnSync('python3', [checkerPath, withAuth.releaseApp, '--build', '1'], {
      encoding: 'utf8',
    });
    expect(rejected.status).not.toBe(0);
    expect(rejected.stderr).toContain('account callback');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('mobile and HarmonyOS configs keep auth callbacks, login frames and Google SDK isolated', () => {
  const moduleJson = JSON.parse(
    readFileSync(join(root, 'src-tauri/ohos/app/entry/src/main/module.json5'), 'utf8'),
  ) as { module: { abilities: { name: string; skills: { uris?: { scheme?: string }[] }[] }[] } };
  const entryAbility = moduleJson.module.abilities.find(a => a.name === 'EntryAbility');
  expect(entryAbility).toBeDefined();
  expect(
    entryAbility?.skills.some(skill => skill.uris?.some(uri => uri.scheme === 'anyterm')),
  ).toBe(false);

  for (const configFile of ['src-tauri/tauri.ios.conf.json', 'src-tauri/tauri.android.conf.json']) {
    const config = JSON.parse(readFileSync(join(root, configFile), 'utf8')) as {
      app: { security: { csp: Record<string, string> } };
    };
    expect(config.app.security.csp['frame-src']).toBe("'none'");
  }

  const gradle = readFileSync(
    join(root, 'src-tauri/plugins/mobile-account/android/build.gradle.kts'),
    'utf8',
  );
  expect(gradle).toContain('rustls-platform-verifier');
  expect(gradle).not.toContain('googleid');
  expect(gradle).not.toContain('androidx.credentials');
});
