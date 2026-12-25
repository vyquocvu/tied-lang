import type { Diagnostic } from './diagnostics.js';
import { loadNative } from './native.js';

export type TokenKind =
  | 'number'
  | 'string'
  | 'identifier'
  | 'eof'
  | 'function'
  | 'let'
  | 'const'
  | 'return'
  | 'if'
  | 'else'
  | 'while'
  | 'for'
  | 'break'
  | 'continue'
  | 'match'
  | 'type'
  | 'enum'
  | 'true'
  | 'false'
  | '('
  | ')'
  | '{'
  | '}'
  | '['
  | ']'
  | ','
  | ';'
  | ':'
  | '.'
  | '?'
  | '=>'
  | '++'
  | '--'
  | '='
  | '=='
  | '!='
  | '==='
  | '!=='
  | '<'
  | '<='
  | '>'
  | '>='
  | '+'
  | '-'
  | '*'
  | '/'
  | '%'
  | '!'
  | '&&'
  | '||'
  | '+='
  | '-='
  | '*='
  | '/='
  | '%=';

export interface Token {
  readonly kind: TokenKind;
  readonly text: string;
  readonly start: number;
  readonly end: number;
  readonly value: number | string | null;
}

export interface LexResult {
  readonly tokens: Token[];
  readonly diagnostics: Diagnostic[];
}

export function lex(source: string): LexResult {
  const json = loadNative().lexJson(source);
  return JSON.parse(json) as LexResult;
}
