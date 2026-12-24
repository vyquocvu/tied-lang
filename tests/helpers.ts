import vm from 'node:vm';
import { compile, formatDiagnostics, type CompileOptions, type CompileResult, type Diagnostic } from '../src/index.js';

export interface RunResult {
  readonly output: unknown[];
  readonly code: string;
  readonly result: CompileResult;
}

export function errorsOf(diagnostics: readonly Diagnostic[]): Diagnostic[] {
  return diagnostics.filter((diagnostic) => diagnostic.severity === 'error');
}

export function warningsOf(diagnostics: readonly Diagnostic[]): Diagnostic[] {
  return diagnostics.filter((diagnostic) => diagnostic.severity === 'warning');
}

export function compileOk(source: string, options: CompileOptions = {}): CompileResult {
  const result = compile(source, { fileName: 'test.tied', ...options });
  const errors = errorsOf(result.diagnostics);
  if (errors.length > 0 || result.code === null) {
    throw new Error(
      `Expected compilation to succeed, but got:\n${formatDiagnostics(result.diagnostics, result.sourceFile)}`,
    );
  }
  return result;
}

export function compileFails(source: string, options: CompileOptions = {}): CompileResult {
  const result = compile(source, { fileName: 'test.tied', ...options });
  if (result.code !== null) {
    throw new Error('Expected compilation to fail, but it produced code.');
  }
  return result;
}

export function compileErrorCodes(source: string, options: CompileOptions = {}): string[] {
  return errorsOf(compileFails(source, options).diagnostics).map((diagnostic) => diagnostic.code);
}

export function runProgram(source: string, options: CompileOptions = {}): RunResult {
  const result = compileOk(source, options);
  const output: unknown[] = [];
  const sandbox = {
    console: {
      log: (...args: unknown[]): void => {
        output.push(args.length === 1 ? args[0] : args);
      },
    },
  };
  vm.runInNewContext(result.code!, sandbox, { timeout: 5000 });
  return { output, code: result.code!, result };
}
