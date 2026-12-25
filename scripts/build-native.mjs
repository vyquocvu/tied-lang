import { copyFileSync, mkdirSync, existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const manifest = join(root, 'crates', 'tiedscript_native', 'Cargo.toml');
const release = process.argv.includes('--debug') ? false : true;

const args = ['build', '--manifest-path', manifest];
if (release) {
  args.push('--release');
}

const result = spawnSync('cargo', args, { cwd: root, stdio: 'inherit' });
if (result.error) {
  throw result.error;
}
if (result.status !== 0) {
  process.exit(result.status ?? 1);
}

const profile = release ? 'release' : 'debug';
const targetDir = join(root, 'crates', 'tiedscript_native', 'target', profile);
const libraryName =
  process.platform === 'darwin'
    ? 'libtiedscript_native.dylib'
    : process.platform === 'win32'
      ? 'tiedscript_native.dll'
      : 'libtiedscript_native.so';
const libraryPath = join(targetDir, libraryName);
if (!existsSync(libraryPath)) {
  throw new Error(`Native library was not produced at ${libraryPath}`);
}

const nativeDir = join(root, 'native');
mkdirSync(nativeDir, { recursive: true });
const platformKey = `${process.platform}-${process.arch}`;
const platformPath = join(nativeDir, `tiedscript_native.${platformKey}.node`);
const localPath = join(nativeDir, 'tiedscript_native.node');
copyFileSync(libraryPath, platformPath);
copyFileSync(libraryPath, localPath);
