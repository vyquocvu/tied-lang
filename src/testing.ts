import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { compile, type CompileOptions, type CompileResult } from './compiler.js';
import { hasErrors, type Diagnostic } from './diagnostics.js';

export interface RunTiedResult {
  readonly ok: boolean;
  readonly output: readonly string[];
  readonly diagnostics: readonly Diagnostic[];
  readonly code: string | null;
  readonly result: CompileResult;
}

export function runTiedSource(source: string, options: CompileOptions = {}): RunTiedResult {
  const result = compile(source, options);
  const output: string[] = [];
  if (result.code === null || hasErrors(result.diagnostics)) {
    return { ok: false, output, diagnostics: result.diagnostics, code: result.code, result };
  }
  const sandboxConsole = {
    log: (...args: unknown[]) => {
      output.push(args.map(String).join(' '));
    },
  };
  vm.runInNewContext(result.code, { console: sandboxConsole });
  return { ok: true, output, diagnostics: result.diagnostics, code: result.code, result };
}

export function runTiedFile(filePath: string, options: CompileOptions = {}): RunTiedResult {
  const source = readFileSync(filePath, 'utf8');
  return runTiedSource(source, { fileName: filePath, ...options });
}

export { Tape, checkIntProperty, type PropertyOptions, type PropertyResult } from './property.js';
