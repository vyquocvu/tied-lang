export { check, compile } from './compiler.js';
export type { CompileOptions, CompileResult } from './compiler.js';
export {
  formatDiagnostic,
  formatDiagnostics,
  hasErrors,
  hasWarnings,
  SourceFile,
} from './diagnostics.js';
export type { Diagnostic, Position, Severity, Span } from './diagnostics.js';
export { VERSION } from './version.js';
