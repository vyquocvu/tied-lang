import type { Program } from './ast.js';
import type { Diagnostic } from './diagnostics.js';
import type { Token } from './lexer.js';
import { loadNative } from './native.js';

export class ParseError extends Error {
  readonly diagnostic: Diagnostic;

  constructor(diagnostic: Diagnostic) {
    super(diagnostic.message);
    this.name = 'ParseError';
    this.diagnostic = diagnostic;
  }
}

interface ParseOutput {
  readonly ok: boolean;
  readonly program?: Program;
  readonly diagnostic?: Diagnostic;
}

export function parse(tokens: readonly Token[]): Program {
  const json = loadNative().parseTokensJson(JSON.stringify(tokens));
  const result = JSON.parse(json) as ParseOutput;
  if (!result.ok) {
    throw new ParseError(
      result.diagnostic ?? {
        code: 'E0100',
        severity: 'error',
        message: 'unknown parse error',
        span: { start: 0, end: 0 },
      },
    );
  }
  if (result.program === undefined) {
    throw new Error('Internal compiler error: parse succeeded without a program');
  }
  return result.program;
}
