import type { Program } from './ast.js';
import { checkProgram } from './checker.js';
import { generate } from './codegen.js';
import {
  hasErrors,
  hasWarnings,
  sortDiagnostics,
  SourceFile,
  type Diagnostic,
} from './diagnostics.js';
import { lex } from './lexer.js';
import { ParseError, parse } from './parser.js';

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

export function compile(source: string, options: CompileOptions = {}): CompileResult {
  const fileName = options.fileName ?? '<input>';
  const sourceFile = new SourceFile(fileName, source);

  const lexed = lex(source);
  let diagnostics: Diagnostic[] = [...lexed.diagnostics];
  if (hasErrors(diagnostics)) {
    return {
      code: null,
      diagnostics: sortDiagnostics(diagnostics),
      program: null,
      sourceFile,
    };
  }

  let program: Program;
  try {
    program = parse(lexed.tokens);
  } catch (error) {
    if (error instanceof ParseError) {
      diagnostics.push(error.diagnostic);
      return {
        code: null,
        diagnostics: sortDiagnostics(diagnostics),
        program: null,
        sourceFile,
      };
    }
    throw error;
  }

  const checked = checkProgram(program);
  diagnostics.push(...checked.diagnostics);
  diagnostics = sortDiagnostics(diagnostics);

  if (hasErrors(diagnostics) || (options.denyWarnings === true && hasWarnings(diagnostics))) {
    return { code: null, diagnostics, program, sourceFile };
  }

  const code = generate(program, checked.types, checked.variantUses);
  return { code, diagnostics, program, sourceFile };
}

export function check(source: string, options: CompileOptions = {}): readonly Diagnostic[] {
  return compile(source, options).diagnostics;
}
