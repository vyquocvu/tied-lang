export { check, compile, compileBundle, compileBundleToC, compileModules, compileToC } from './compiler.js';
export type {
  BundleCompileResult,
  CompileOptions,
  CompileResult,
  EmittedModule,
  ModuleDiagnostic,
  ModulesCompileResult,
} from './compiler.js';
export {
  formatDiagnostic,
  formatDiagnostics,
  hasErrors,
  hasWarnings,
  SourceFile,
} from './diagnostics.js';
export type { Diagnostic, Position, Severity, Span } from './diagnostics.js';
export { VERSION } from './version.js';
