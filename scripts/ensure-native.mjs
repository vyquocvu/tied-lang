import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const platformKey = `${process.platform}-${process.arch}`;
const candidates = [
  join(root, 'native', `tiedscript_native.${platformKey}.node`),
  join(root, 'native', 'tiedscript_native.node'),
  join(root, 'prebuilt', `tiedscript_native.${platformKey}.node`),
  join(root, 'prebuilt', 'tiedscript_native.node'),
];

if (candidates.some((path) => existsSync(path))) {
  process.exit(0);
}

const cargo = spawnSync('cargo', ['--version'], { stdio: 'ignore' });
if (cargo.status !== 0) {
  console.error(
    [
      `No prebuilt TiedScript native compiler was found for ${platformKey}.`,
      'Rust/Cargo was not detected, so the native compiler cannot be built automatically.',
      'Install Rust (https://rustup.rs) and run `npm run build:native`,',
      'or install a package release that includes a prebuilt binary for your platform.',
    ].join('\n'),
  );
  process.exit(1);
}

console.error(`No prebuilt native binary found for ${platformKey}; building from source...`);
const result = spawnSync(process.execPath, [join(root, 'scripts', 'build-native.mjs')], {
  cwd: root,
  stdio: 'inherit',
});
if (result.error) {
  console.error(result.error.message);
  process.exit(1);
}
process.exit(result.status ?? 1);
