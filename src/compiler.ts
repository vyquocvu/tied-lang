import type { Program } from './ast.js';
import { SourceFile, type Diagnostic } from './diagnostics.js';
import { loadNative } from './native.js';

export interface CompileOptions {
  readonly fileName?: string;
  readonly denyWarnings?: boolean;
}

export interface CompileResult {
  readonly code: string | null;
  readonly sourceMap: string | null;
  readonly diagnostics: readonly Diagnostic[];
  readonly program: Program | null;
  readonly sourceFile: SourceFile;
}

interface NativeCompileOutput {
  readonly code: string | null;
  readonly sourceMap: string | null;
  readonly diagnostics: Diagnostic[];
  readonly program: Program | null;
}

export function compile(source: string, options: CompileOptions = {}): CompileResult {
  const fileName = options.fileName ?? '<input>';
  const sourceFile = new SourceFile(fileName, source);
  const json = loadNative().compileJson(source, options.denyWarnings === true);
  const result = JSON.parse(json) as NativeCompileOutput;
  let sourceMap = result.sourceMap ?? null;
  if (sourceMap !== null && fileName !== '<input>') {
    const parsed = JSON.parse(sourceMap) as { sources: string[] };
    parsed.sources = [fileName];
    sourceMap = JSON.stringify(parsed);
  }
  return {
    code: result.code,
    sourceMap,
    diagnostics: result.diagnostics,
    program: result.program,
    sourceFile,
  };
}

export interface ModuleDiagnostic extends Diagnostic {
  readonly file: string;
}

export interface BundleCompileResult {
  readonly code: string | null;
  readonly diagnostics: readonly ModuleDiagnostic[];
  readonly sourceFiles: ReadonlyMap<string, SourceFile>;
}

interface NativeBundleOutput {
  readonly code: string | null;
  readonly diagnostics: ModuleDiagnostic[];
}

export function compileBundle(
  entryFile: string,
  modules: Readonly<Record<string, string>>,
  options: CompileOptions = {},
): BundleCompileResult {
  const sourceFiles = new Map<string, SourceFile>();
  for (const [file, text] of Object.entries(modules)) {
    sourceFiles.set(file, new SourceFile(file, text));
  }
  const json = loadNative().compileBundleJson(
    entryFile,
    JSON.stringify(modules),
    options.denyWarnings === true,
  );
  const result = JSON.parse(json) as NativeBundleOutput;
  return {
    code: result.code,
    diagnostics: result.diagnostics,
    sourceFiles,
  };
}

export interface EmittedModule {
  readonly file: string;
  readonly code: string;
}

export interface ModulesCompileResult {
  readonly modules: readonly EmittedModule[] | null;
  readonly diagnostics: readonly ModuleDiagnostic[];
  readonly sourceFiles: ReadonlyMap<string, SourceFile>;
}

interface NativeModulesOutput {
  readonly modules: EmittedModule[] | null;
  readonly diagnostics: ModuleDiagnostic[];
}

export function compileModules(
  entryFile: string,
  modules: Readonly<Record<string, string>>,
  options: CompileOptions = {},
): ModulesCompileResult {
  const sourceFiles = new Map<string, SourceFile>();
  for (const [file, text] of Object.entries(modules)) {
    sourceFiles.set(file, new SourceFile(file, text));
  }
  const json = loadNative().compileModulesJson(
    entryFile,
    JSON.stringify(modules),
    options.denyWarnings === true,
  );
  const result = JSON.parse(json) as NativeModulesOutput;
  return {
    modules: result.modules,
    diagnostics: result.diagnostics,
    sourceFiles,
  };
}

export function compileToC(source: string, options: CompileOptions = {}): CompileResult {
  const fileName = options.fileName ?? '<input>';
  const sourceFile = new SourceFile(fileName, source);
  const json = loadNative().compileToCJson(source, options.denyWarnings === true);
  const result = JSON.parse(json) as NativeCompileOutput;
  return {
    code: result.code,
    sourceMap: null,
    diagnostics: result.diagnostics,
    program: result.program,
    sourceFile,
  };
}

export function compileBundleToC(
  entryFile: string,
  modules: Readonly<Record<string, string>>,
  options: CompileOptions = {},
): BundleCompileResult {
  const sourceFiles = new Map<string, SourceFile>();
  for (const [file, text] of Object.entries(modules)) {
    sourceFiles.set(file, new SourceFile(file, text));
  }
  const json = loadNative().compileBundleToCJson(
    entryFile,
    JSON.stringify(modules),
    options.denyWarnings === true,
  );
  const result = JSON.parse(json) as NativeBundleOutput;
  return {
    code: result.code,
    diagnostics: result.diagnostics,
    sourceFiles,
  };
}

export function check(source: string, options: CompileOptions = {}): readonly Diagnostic[] {
  return compile(source, options).diagnostics;
}
