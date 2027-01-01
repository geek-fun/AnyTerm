"""Check package contents and compare the native runtime across build modes."""

import argparse
import hashlib
import io
import json
import os
import re
from pathlib import Path
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parent.parent
BUNDLE = json.loads((ROOT / 'src-tauri/tauri.conf.json').read_text())['identifier']
VERSION = json.loads((ROOT / 'package.json').read_text())['version']
LIB = 'libs/arm64-v8a/libanyterm_lib.so'


def compute_version_code(version, raw_build):
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]?)\.(0|[1-9][0-9]?)', version):
        raise SystemExit('HarmonyOS packages require X.Y.Z with minor and patch in 0..99')
    text = '1' if raw_build in (None, '') else str(raw_build).strip()
    if not re.fullmatch(r'[1-9][0-9]?', text):
        raise SystemExit('ANYTERM_OHOS_BUILD must be an integer from 1 to 99')
    major, minor, patch = map(int, version.split('.'))
    code = (major * 10000 + minor * 100 + patch) * 100 + int(text)
    if not 1 <= code <= 0x7fffffff:
        raise SystemExit(f'HarmonyOS version code out of range for {version}')
    return code


def check(condition, field):
    if not condition:
        raise SystemExit(f'Unexpected HarmonyOS package field or content in {field}')


def entry(source, debug, expected_code):
    with ZipFile(source) as hap:
        check(hap.testzip() is None, 'entry archive')
        info = json.loads(hap.read('module.json'))
        app, module = info['app'], info['module']
        check(app['debug'] is debug, 'debug')
        check(app['bundleName'] == BUNDLE, 'bundleName')
        check((app['versionName'], app['versionCode']) == (VERSION, expected_code), 'version')
        check(module['mainElement'] == 'EntryAbility', 'mainElement')
        check(sorted(module['deviceTypes']) == ['2in1', 'phone', 'tablet'], 'deviceTypes')
        permissions = {perm['name']: perm for perm in module['requestPermissions']}
        check(set(permissions) == {'ohos.permission.INTERNET', 'ohos.permission.MICROPHONE'},
              'requestPermissions')
        mic = permissions['ohos.permission.MICROPHONE']
        check(mic['usedScene'] == {'abilities': ['EntryAbility'], 'when': 'inuse'}, 'microphone')
        ability = next(a for a in module['abilities'] if a['name'] == 'EntryAbility')
        check(
            not any(
                uri.get('scheme') == 'anyterm'
                for skill in ability['skills']
                for uri in skill.get('uris', [])
            ),
            'account callback',
        )
        check([n for n in hap.namelist() if n.endswith('.so')] == [LIB], 'native libraries')
        data = hap.read(LIB)
        check(data[:6] == b'\x7fELF\x02\x01' and data[18:20] == b'\xb7\0', 'AArch64 ELF')
        return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('release', type=Path, help='Release .app archive')
    parser.add_argument('--debug', type=Path, help='Debug .hap built from the same runtime')
    parser.add_argument(
        '--build',
        default=os.environ.get('ANYTERM_OHOS_BUILD', '1'),
        help='HarmonyOS build increment (1..99, defaults to ANYTERM_OHOS_BUILD or 1)',
    )
    args = parser.parse_args()
    expected_code = compute_version_code(VERSION, args.build)
    with ZipFile(args.release) as archive:
        check(archive.testzip() is None, 'release archive')
        summary = json.loads(archive.read('pack.info'))['summary']
        check(summary['app']['bundleName'] == BUNDLE, 'pack.info identity')
        check(summary['modules'][0]['apiVersion'] ==
              {'compatible': 20, 'releaseType': 'Release', 'target': 26}, 'API levels')
        runtime = entry(io.BytesIO(archive.read('entry-default.hap')), False, expected_code)
    if args.debug:
        check(entry(args.debug, True, expected_code) == runtime, 'debug and release runtime comparison')
    print(f'{BUNDLE} {VERSION} ({expected_code}) ARM64 runtime SHA-256 {runtime}')


if __name__ == '__main__':
    main()
