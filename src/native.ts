import { createRequire } from 'node:module';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

interface NativeBindings {
  lexJson(source: string): string;
  parseTokensJson(tokensJson: string): string;
  compileJson(source: string, denyWarnings: boolean): string;
  analyzeJson(source: string): string;
  compileBundleJson(entryFile: string, modulesJson: string, denyWarnings: boolean): string;
  compileModulesJson(entryFile: string, modulesJson: string, denyWarnings: boolean): string;
  compileToCJson(source: string, denyWarnings: boolean): string;
  compileBundleToCJson(entryFile: string, modulesJson: string, denyWarnings: boolean): string;
}

const require = createRequire(import.meta.url);
const here = dirname(fileURLToPath(import.meta.url));
const packageRoot = join(here, '..');

function candidatePaths(): string[] {
  const platformKey = `${process.platform}-${process.arch}`;
  const names = [
    `tiedscript_native.${platformKey}.node`,
    'tiedscript_native.node',
  ];
  const dirs = [join(packageRoot, 'native'), join(packageRoot, 'prebuilt')];
  const paths: string[] = [];
  for (const dir of dirs) {
    for (const name of names) {
      paths.push(join(dir, name));
    }
  }
  return paths;
}

let cached: NativeBindings | null = null;

export function loadNative(): NativeBindings {
  if (cached !== null) {
    return cached;
  }

  const tried: string[] = [];
  for (const path of candidatePaths()) {
    tried.push(path);
    if (!existsSync(path)) {
      continue;
    }
    try {
      cached = require(path) as NativeBindings;
      return cached;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new Error(
        `Found a TiedScript native binary at ${path}, but it could not be loaded.\n` +
          `This usually means the binary is for a different platform or is corrupted.\n` +
          `Try rebuilding from source with \`npm run build:native\` (requires Rust).\n${message}`,
      );
    }
  }

  throw new Error(
    'No TiedScript native compiler binary was found for this platform.\n' +
      `Platform: ${process.platform}-${process.arch}\n` +
      `Looked for:\n${tried.map((path) => `  - ${path}`).join('\n')}\n` +
      'To build from source, install Rust and run `npm run build:native`.\n' +
      'If you installed from npm, make sure your platform is supported by the published prebuilt binaries.',
  );
}
