import { Buffer } from 'node:buffer';
import { execFileSync } from 'node:child_process';
import { copyFile, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';

const output = 'release-assets';
const bundles = {
  'universal-apple-darwin': {
    platform: 'macOS',
    files: [
      { directory: 'dmg', suffix: '.dmg' },
      {
        directory: 'macos',
        suffix: '.app.tar.gz',
        targets: ['darwin-aarch64', 'darwin-x86_64'],
      },
    ],
  },
  'x86_64-pc-windows-msvc': {
    platform: 'Windows',
    files: [
      { directory: 'nsis', suffix: '-setup.exe', targets: ['windows-x86_64-nsis'] },
      { directory: 'msi', suffix: '.msi', targets: ['windows-x86_64-msi'] },
    ],
  },
  'x86_64-unknown-linux-gnu': {
    platform: 'Linux',
    files: [
      { directory: 'appimage', suffix: '.AppImage', targets: ['linux-x86_64-appimage'] },
      { directory: 'deb', suffix: '.deb', targets: ['linux-x86_64-deb'] },
      { directory: 'rpm', suffix: '.rpm', targets: ['linux-x86_64-rpm'] },
    ],
  },
};

const findBundle = async (directory, suffix) => {
  const names = (await readdir(directory)).filter(name => name.endsWith(suffix));
  if (names.length !== 1) {
    throw new Error(`Expected one ${suffix} bundle in ${directory}, got ${names.length}`);
  }
  return names[0];
};

const collect = async target => {
  const bundleRoot = join('src-tauri', 'target', target, 'release', 'bundle');
  for (const { directory, suffix, targets } of bundles[target].files) {
    const source = join(bundleRoot, directory);
    const name = await findBundle(source, suffix);
    await copyFile(join(source, name), join(output, name));
    if (targets) await copyFile(join(source, `${name}.sig`), join(output, `${name}.sig`));
  }
};

const verify = async () => {
  const tag = process.env.RELEASE_TAG;
  const version = tag.slice(1);
  const baseUrl = `https://github.com/${process.env.GITHUB_REPOSITORY}/releases/download/${tag}`;
  const publishing = process.env.RELEASE_PUBLISH === 'true';
  const expectedKey = process.env.TAURI_SIGNING_PUBLIC_KEY?.trim();
  if (publishing && !expectedKey) throw new Error('Missing updater verification key');
  const platforms = {};
  await mkdir(output, { recursive: true });

  for (const { platform, files } of Object.values(bundles)) {
    const source = join('platform-assets', `bundles-${platform}`);
    const key = (await readFile(join(source, 'updater.pub'), 'utf8')).trim();
    if (publishing && key !== expectedKey) {
      throw new Error(`Unexpected updater public key for ${platform}`);
    }
    const publicKey = join(source, 'minisign.pub');
    await writeFile(publicKey, Buffer.from(key, 'base64'));

    for (const { suffix, targets } of files) {
      const name = await findBundle(source, suffix);
      await copyFile(join(source, name), join(output, name));
      if (!targets) continue;

      const signatureFile = join(source, `${name}.sig`);
      const signature = (await readFile(signatureFile, 'utf8')).trim();
      const decodedPath = join(source, `${name}.minisig`);
      const decoded = Buffer.from(signature, 'base64');
      await writeFile(decodedPath, decoded);
      execFileSync(
        'minisign',
        ['-V', '-m', join(source, name), '-p', publicKey, '-x', decodedPath],
        {
          stdio: 'inherit',
        },
      );
      const comment = decoded.toString('utf8').split(/\r?\n/)[2];
      if (!comment?.split('\t').includes(`version:${version}`)) {
        throw new Error(`Unexpected signed version for ${name}`);
      }
      await rm(decodedPath);
      await copyFile(signatureFile, join(output, `${name}.sig`));
      for (const target of targets) {
        platforms[target] = { signature, url: `${baseUrl}/${encodeURIComponent(name)}` };
      }
    }

    await rm(publicKey);
  }

  await writeFile(
    join(output, 'latest.json'),
    JSON.stringify({ version, pub_date: new Date().toISOString(), platforms }, null, 2) + '\n',
  );
};

const addNotes = async () => {
  const path = join(output, 'latest.json');
  const manifest = JSON.parse(await readFile(path, 'utf8'));
  manifest.notes = (await readFile('release-notes.md', 'utf8')).trim();
  await writeFile(path, JSON.stringify(manifest, null, 2) + '\n');
};

const [command, target] = process.argv.slice(2);
switch (command) {
  case 'collect':
    await collect(target);
    break;
  case 'verify':
    await verify();
    break;
  case 'notes':
    await addNotes();
    break;
  default:
    throw new Error(`Unknown release assets command: ${command}`);
}
