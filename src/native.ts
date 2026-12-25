import { createRequire } from 'node:module';

interface NativeBindings {
  lexJson(source: string): string;
  parseTokensJson(tokensJson: string): string;
  compileJson(source: string, denyWarnings: boolean): string;
}

const require = createRequire(import.meta.url);

let cached: NativeBindings | null = null;

export function loadNative(): NativeBindings {
  if (cached !== null) {
    return cached;
  }
  try {
    cached = require('../native/tiedscript_native.node') as NativeBindings;
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(
      `Failed to load the TiedScript native compiler. Run \`npm run build:native\` first.\n${message}`,
    );
  }
  return cached;
}
