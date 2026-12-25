import type { Program } from './ast.js';
import { SourceFile, type Diagnostic } from './diagnostics.js';
import { loadNative } from './native.js';

export interface CompileOptions {
  readonly fileName?: string;
  readonly denyWarnings?: boolean;
}

export interface CompileResult {
  readonly code: string | null;
  readonly diagnostics: readonly Diagnostic[];
  readonly program: Program | null;
  readonly sourceFile: SourceFile;
}

interface NativeCompileOutput {
  readonly code: string | null;
  readonly diagnostics: Diagnostic[];
  readonly program: Program | null;
}

export function compile(source: string, options: CompileOptions = {}): CompileResult {
  const fileName = options.fileName ?? '<input>';
  const sourceFile = new SourceFile(fileName, source);
  const json = loadNative().compileJson(source, options.denyWarnings === true);
  const result = JSON.parse(json) as NativeCompileOutput;
  return {
    code: result.code,
    diagnostics: result.diagnostics,
    program: result.program,
    sourceFile,
  };
}

export function check(source: string, options: CompileOptions = {}): readonly Diagnostic[] {
  return compile(source, options).diagnostics;
}
