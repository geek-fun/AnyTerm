import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { delimiter, dirname, join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath, URL } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const native = join(root, 'src-tauri');
const project = join(native, 'ohos');
const mode = process.argv[2] ?? 'check';
if (!['check', 'build', 'hap', 'app', 'lock'].includes(mode))
  throw new Error('Usage: npm run ohos -- [check|build|hap|app|lock]');

const generate = (name, content) => {
  const path = join(project, name);
  if (!existsSync(path) || readFileSync(path, 'utf8') !== content) writeFileSync(path, content);
};

// Resolve the OHOS runtime in its own Cargo graph, using the shared source and dependencies.
const sections = readFileSync(join(native, 'Cargo.toml'), 'utf8').split(/(?=^\[\w)/m);
// RDP peripherals are grouped with the native drive backend. The order of platforms in cfg can change.
const peripherals = sections.filter(
  s => s.startsWith('[target.') && /^\s*ironrdp-rdpdr-native\s*=/m.test(s),
);
if (peripherals.length !== 1)
  throw new Error('Expected one shared RDP peripheral dependency table');
const manifest = sections
  .filter(s => /^\[(?:package|dependencies|features)\]/.test(s) || s === peripherals[0])
  .join('');
const runtime = readFileSync(join(project, 'runtime.toml'), 'utf8');
generate('Cargo.toml', `${manifest.trimEnd()}\n\n${runtime}`);

const config = JSON.parse(readFileSync(join(native, 'tauri.conf.json'), 'utf8'));
const { productName, identifier, app } = config;
const ohos = {
  productName,
  identifier,
  version: '../../package.json',
  build: { devUrl: config.build.devUrl, frontendDist: 'dist' },
  app: {
    security: app.security,
    windows: [{ title: productName, url: 'index.html' }],
  },
  bundle: {
    active: false,
    icon: ['../icons/128x128.png'],
  },
};
generate('tauri.conf.json', `${JSON.stringify(ohos, null, 2)}\n`);

const target = 'aarch64-unknown-linux-ohos';
const sdk = resolve(
  process.env.OHOS_HOME ||
    process.env.DEVECO_SDK_HOME ||
    '/Applications/DevEco-Studio.app/Contents/sdk',
);
const ndk = resolve(process.env.OHOS_NDK_HOME || join(sdk, 'default', 'openharmony'));
const bin = join(ndk, 'native', 'llvm', 'bin');
const clang = join(bin, `${target}-clang`);
const env = {
  ...process.env,
  OHOS_HOME: sdk,
  OHOS_NDK_HOME: ndk,
  CARGO_NET_GIT_FETCH_WITH_CLI: 'true',
  CC_aarch64_unknown_linux_ohos: clang,
  // libsodium's configure invokes the unprefixed tools. macOS ar cannot archive ELF objects.
  AR: join(bin, 'llvm-ar'),
  RANLIB: join(bin, 'llvm-ranlib'),
  NM: join(bin, 'llvm-nm'),
  AR_aarch64_unknown_linux_ohos: join(bin, 'llvm-ar'),
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_LINKER: clang,
  AWS_LC_SYS_NO_ASM: '1',
  TAURI_ENV_PLATFORM: 'ohos',
};
const run = (cmd, args, cwd, environment = env) => {
  const { error, status } = spawnSync(cmd, args, { cwd, env: environment, stdio: 'inherit' });
  if (error) throw error;
  if (status !== 0) process.exit(status ?? 1);
};

const assemble = () => {
  const { version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d?)\.(0|[1-9]\d?)$/.test(version))
    throw new Error('HarmonyOS packages require X.Y.Z with minor and patch in 0..99');
  const [major, minor, patch] = version.split('.').map(Number);
  const versionCode = major * 10000 + minor * 100 + patch;
  if (versionCode < 1 || versionCode > 0x7fffffff)
    throw new Error(`HarmonyOS version code out of range for ${version}`);

  const host = join(project, 'app');
  const media = join(host, 'AppScope', 'resources', 'base', 'media');
  const libs = join(host, 'entry', 'libs', 'arm64-v8a');
  mkdirSync(media, { recursive: true });
  mkdirSync(libs, { recursive: true });
  copyFileSync(join(native, 'icons', '128x128@2x.png'), join(media, 'app_icon.png'));
  const targetDir = resolve(project, env.CARGO_TARGET_DIR || 'target');
  const library = 'libanyterm_lib.so';
  copyFileSync(join(targetDir, target, 'release', library), join(libs, library));

  const metadata = {
    app: {
      bundleName: identifier,
      vendor: 'GeekFun',
      versionCode,
      versionName: version,
      icon: '$media:app_icon',
      label: '$string:app_name',
      // Tauri's Linux path resolver needs a writable home inside the app sandbox.
      appEnvironments: [
        { name: 'TMPDIR', value: '/data/storage/el2/base/cache' },
        { name: 'HOME', value: '/data/storage/el2/base/files' },
      ],
    },
  };
  generate('app/AppScope/app.json5', `${JSON.stringify(metadata, null, 2)}\n`);
  // DevEco writes local signing credentials into this file.
  const profile = join(host, 'build-profile.json5');
  if (!existsSync(profile)) copyFileSync(join(host, 'build-profile.template.json5'), profile);

  const studio = dirname(sdk);
  const tools = join(studio, 'tools');
  const hostEnv = {
    ...process.env,
    DEVECO_SDK_HOME: sdk,
    JAVA_HOME: process.env.JAVA_HOME || join(studio, 'jbr', 'Contents', 'Home'),
    PATH: [
      ...['node', 'ohpm', 'hvigor'].map(tool => join(tools, tool, 'bin')),
      process.env.PATH,
    ].join(delimiter),
  };
  run('ohpm', ['install'], host, hostEnv);
  run(
    'hvigorw',
    [
      '--mode',
      mode === 'app' ? 'project' : 'module',
      '-p',
      'product=default',
      ...(mode === 'app'
        ? ['-p', 'buildMode=release', 'assembleApp']
        : ['-p', 'module=entry@default', '-p', 'buildMode=debug', 'assembleHap']),
      '--no-daemon',
    ],
    host,
    hostEnv,
  );
};

if (mode === 'lock') {
  run('cargo', ['generate-lockfile'], project);
} else {
  if (!existsSync(clang))
    throw new Error(`Missing ${clang}. Set OHOS_NDK_HOME to the OpenHarmony SDK directory.`);
  const build = mode === 'build' || ['app', 'hap'].includes(mode);
  if (build) {
    const args = ['run', 'build', '--', '--outDir', 'src-tauri/ohos/dist'];
    const npm = process.env.npm_execpath;
    if (npm) run(process.execPath, [npm, ...args], root);
    else run('npm', args, root);
  }
  const options = build ? ['--release', '--features', 'tauri/custom-protocol'] : [];
  run(
    'cargo',
    [build ? 'build' : 'check', '--locked', '--lib', '--target', target, ...options],
    project,
  );
  if (['app', 'hap'].includes(mode)) assemble();
}
