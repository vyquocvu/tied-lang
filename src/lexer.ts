import {
  makeError,
  type Diagnostic,
  type Span,
} from './diagnostics.js';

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

const KEYWORDS: ReadonlyMap<string, TokenKind> = new Map<string, TokenKind>([
  ['function', 'function'],
  ['let', 'let'],
  ['const', 'const'],
  ['return', 'return'],
  ['if', 'if'],
  ['else', 'else'],
  ['while', 'while'],
  ['for', 'for'],
  ['break', 'break'],
  ['continue', 'continue'],
  ['match', 'match'],
  ['type', 'type'],
  ['enum', 'enum'],
  ['true', 'true'],
  ['false', 'false'],
]);

const MULTI_CHAR_TOKENS: readonly (readonly [string, TokenKind])[] = [
  ['===', '==='],
  ['!==', '!=='],
  ['=>', '=>'],
  ['++', '++'],
  ['--', '--'],
  ['==', '=='],
  ['!=', '!='],
  ['<=', '<='],
  ['>=', '>='],
  ['&&', '&&'],
  ['||', '||'],
  ['+=', '+='],
  ['-=', '-='],
  ['*=', '*='],
  ['/=', '/='],
  ['%=', '%='],
];

const SINGLE_CHAR_TOKENS: ReadonlyMap<string, TokenKind> = new Map<string, TokenKind>([
  ['(', '('],
  [')', ')'],
  ['{', '{'],
  ['}', '}'],
  ['[', '['],
  [']', ']'],
  [',', ','],
  [';', ';'],
  [':', ':'],
  ['.', '.'],
  ['?', '?'],
  ['=', '='],
  ['<', '<'],
  ['>', '>'],
  ['+', '+'],
  ['-', '-'],
  ['*', '*'],
  ['/', '/'],
  ['%', '%'],
  ['!', '!'],
]);

const BASE_PATTERNS = {
  x: { label: 'hexadecimal', pattern: /^[0-9a-fA-F](?:_?[0-9a-fA-F])*$/ },
  b: { label: 'binary', pattern: /^[01](?:_?[01])*$/ },
  o: { label: 'octal', pattern: /^[0-7](?:_?[0-7])*$/ },
} as const;

const DECIMAL_INTEGER = /^(?:0|[1-9](?:_?\d)*)$/;
const DECIMAL_DIGITS = /^\d(?:_?\d)*$/;

function isDigit(char: string | undefined): boolean {
  return char !== undefined && char >= '0' && char <= '9';
}

function isIdentifierStart(char: string | undefined): boolean {
  if (char === undefined) {
    return false;
  }
  return (
    (char >= 'a' && char <= 'z') ||
    (char >= 'A' && char <= 'Z') ||
    char === '_'
  );
}

function isIdentifierContinue(char: string | undefined): boolean {
  return isIdentifierStart(char) || isDigit(char);
}

function isHexDigit(char: string | undefined): boolean {
  if (char === undefined) {
    return false;
  }
  return (
    (char >= '0' && char <= '9') ||
    (char >= 'a' && char <= 'f') ||
    (char >= 'A' && char <= 'F')
  );
}

class Lexer {
  private readonly source: string;
  private readonly diagnostics: Diagnostic[] = [];
  private readonly tokens: Token[] = [];
  private pos = 0;

  constructor(source: string) {
    this.source = source;
  }

  run(): LexResult {
    while (this.pos < this.source.length) {
      this.skipTrivia();
      if (this.pos >= this.source.length) {
        break;
      }
      this.scanToken();
    }
    this.tokens.push({
      kind: 'eof',
      text: '',
      start: this.source.length,
      end: this.source.length,
      value: null,
    });
    return { tokens: this.tokens, diagnostics: this.diagnostics };
  }

  private error(code: string, message: string, span: Span, notes?: readonly string[]): void {
    this.diagnostics.push(makeError(code, message, span, notes));
  }

  private charAt(offset = 0): string | undefined {
    return this.source[this.pos + offset];
  }

  private skipTrivia(): void {
    for (;;) {
      const char = this.charAt();
      if (char === ' ' || char === '\t' || char === '\r' || char === '\n') {
        this.pos += 1;
        continue;
      }
      if (char === '/' && this.charAt(1) === '/') {
        this.pos += 2;
        while (this.pos < this.source.length) {
          const current = this.charAt();
          if (current === '\n' || current === '\r') {
            break;
          }
          this.pos += 1;
        }
        continue;
      }
      if (char === '/' && this.charAt(1) === '*') {
        this.skipBlockComment();
        continue;
      }
      break;
    }
  }

  private skipBlockComment(): void {
    const start = this.pos;
    this.pos += 2;
    let depth = 1;
    while (this.pos < this.source.length) {
      const char = this.charAt();
      const next = this.charAt(1);
      if (char === '/' && next === '*') {
        depth += 1;
        this.pos += 2;
        continue;
      }
      if (char === '*' && next === '/') {
        depth -= 1;
        this.pos += 2;
        if (depth === 0) {
          return;
        }
        continue;
      }
      this.pos += 1;
    }
    this.error(
      'E0004',
      'unterminated block comment',
      { start, end: this.source.length },
      ['close the comment with `*/`'],
    );
  }

  private scanToken(): void {
    const start = this.pos;
    const char = this.charAt();

    if (isIdentifierStart(char)) {
      this.scanIdentifier();
      return;
    }
    if (isDigit(char)) {
      this.scanNumber();
      return;
    }
    if (char === '"') {
      this.scanString();
      return;
    }

    for (const [text, kind] of MULTI_CHAR_TOKENS) {
      if (this.source.startsWith(text, this.pos)) {
        this.pos += text.length;
        this.pushToken(kind, start, null);
        return;
      }
    }

    if (char !== undefined) {
      const single = SINGLE_CHAR_TOKENS.get(char);
      if (single !== undefined) {
        this.pos += 1;
        this.pushToken(single, start, null);
        return;
      }
    }

    if (char === '&' || char === '|') {
      this.pos += 1;
      const doubled = char === '&' ? '&&' : '||';
      this.error('E0001', `unexpected character \`${char}\``, { start, end: this.pos }, [
        `use \`${doubled}\` for logical ${char === '&' ? 'and' : 'or'}`,
      ]);
      return;
    }

    const codePoint = this.source.codePointAt(this.pos);
    const unexpected = codePoint === undefined ? char ?? '' : String.fromCodePoint(codePoint);
    this.pos += Math.max(1, unexpected.length);
    this.error(
      'E0001',
      `unexpected character ${JSON.stringify(unexpected)}`,
      { start, end: this.pos },
    );
  }

  private pushToken(kind: TokenKind, start: number, value: number | string | null): void {
    this.tokens.push({
      kind,
      text: this.source.slice(start, this.pos),
      start,
      end: this.pos,
      value,
    });
  }

  private scanIdentifier(): void {
    const start = this.pos;
    this.pos += 1;
    while (isIdentifierContinue(this.charAt())) {
      this.pos += 1;
    }
    const text = this.source.slice(start, this.pos);
    const keyword = KEYWORDS.get(text);
    this.pushToken(keyword ?? 'identifier', start, null);
  }

  private scanNumber(): void {
    const start = this.pos;

    if (this.charAt() === '0') {
      const prefixChar = this.charAt(1);
      if (prefixChar === 'x' || prefixChar === 'X' || prefixChar === 'b' || prefixChar === 'B' || prefixChar === 'o' || prefixChar === 'O') {
        const prefix = prefixChar.toLowerCase() as 'x' | 'b' | 'o';
        this.pos += 2;
        const digitsStart = this.pos;
        while (isIdentifierContinue(this.charAt())) {
          this.pos += 1;
        }
        const digits = this.source.slice(digitsStart, this.pos);
        const info = BASE_PATTERNS[prefix];
        if (!info.pattern.test(digits)) {
          this.error(
            'E0005',
            `invalid ${info.label} literal \`${this.source.slice(start, this.pos)}\``,
            { start, end: this.pos },
          );
          return;
        }
        const value = Number(this.source.slice(start, this.pos).replaceAll('_', ''));
        if (!Number.isFinite(value)) {
          this.error(
            'E0005',
            `number literal \`${this.source.slice(start, this.pos)}\` is out of range`,
            { start, end: this.pos },
          );
          return;
        }
        this.pushToken('number', start, value);
        return;
      }
    }

    const integerStart = this.pos;
    while (isDigit(this.charAt()) || this.charAt() === '_') {
      this.pos += 1;
    }
    const integerPart = this.source.slice(integerStart, this.pos);

    let fractionPart: string | null = null;
    if (this.charAt() === '.' && isDigit(this.charAt(1))) {
      this.pos += 1;
      const fractionStart = this.pos;
      while (isDigit(this.charAt()) || this.charAt() === '_') {
        this.pos += 1;
      }
      fractionPart = this.source.slice(fractionStart, this.pos);
    }

    let exponentPart: string | null = null;
    if (this.charAt() === 'e' || this.charAt() === 'E') {
      this.pos += 1;
      const signStart = this.pos;
      if (this.charAt() === '+' || this.charAt() === '-') {
        this.pos += 1;
      }
      const sign = this.source.slice(signStart, this.pos);
      const digitsStart = this.pos;
      while (isDigit(this.charAt()) || this.charAt() === '_') {
        this.pos += 1;
      }
      exponentPart = sign + this.source.slice(digitsStart, this.pos);
    }

    if (isIdentifierStart(this.charAt())) {
      while (isIdentifierContinue(this.charAt())) {
        this.pos += 1;
      }
      this.error(
        'E0005',
        `invalid number literal \`${this.source.slice(start, this.pos)}\``,
        { start, end: this.pos },
      );
      return;
    }

    const valid =
      DECIMAL_INTEGER.test(integerPart) &&
      (fractionPart === null || DECIMAL_DIGITS.test(fractionPart)) &&
      (exponentPart === null ||
        /^[+-]?\d(?:_?\d)*$/.test(exponentPart));

    if (!valid) {
      this.error(
        'E0005',
        `invalid number literal \`${this.source.slice(start, this.pos)}\``,
        { start, end: this.pos },
        ['decimal literals cannot have leading zeros or adjacent underscores'],
      );
      return;
    }

    const value = Number(this.source.slice(start, this.pos).replaceAll('_', ''));
    if (!Number.isFinite(value)) {
      this.error(
        'E0005',
        `number literal \`${this.source.slice(start, this.pos)}\` is out of range`,
        { start, end: this.pos },
      );
      return;
    }
    this.pushToken('number', start, value);
  }

  private scanString(): void {
    const start = this.pos;
    this.pos += 1;
    let value = '';
    let closed = false;

    while (this.pos < this.source.length) {
      const char = this.charAt();
      if (char === '"') {
        this.pos += 1;
        closed = true;
        break;
      }
      if (char === '\n' || char === '\r') {
        break;
      }
      if (char === '\\') {
        const escapeStart = this.pos;
        this.pos += 1;
        const escaped = this.charAt();
        if (escaped === undefined || escaped === '\n' || escaped === '\r') {
          break;
        }
        this.pos += 1;
        switch (escaped) {
          case 'n':
            value += '\n';
            break;
          case 'r':
            value += '\r';
            break;
          case 't':
            value += '\t';
            break;
          case '0':
            value += '\0';
            break;
          case '\\':
            value += '\\';
            break;
          case '"':
            value += '"';
            break;
          case 'u': {
            const { codePoint, end, valid } = this.scanUnicodeEscape();
            this.pos = end;
            if (!valid) {
              this.error(
                'E0003',
                'invalid unicode escape sequence',
                { start: escapeStart, end: this.pos },
                ['write unicode escapes as `\\u{1F600}` with 1 to 6 hex digits'],
              );
            } else if (codePoint > 0x10ffff) {
              this.error(
                'E0003',
                'unicode escape is out of range',
                { start: escapeStart, end: this.pos },
                ['the largest valid code point is `\\u{10FFFF}`'],
              );
            } else {
              value += String.fromCodePoint(codePoint);
            }
            break;
          }
          default:
            value += escaped;
            this.error(
              'E0003',
              `unknown escape sequence \`\\${escaped}\``,
              { start: escapeStart, end: this.pos },
              ['valid escapes are `\\\\`, `\\"`, `\\n`, `\\r`, `\\t`, `\\0`, and `\\u{...}`'],
            );
            break;
        }
        continue;
      }
      value += char;
      this.pos += 1;
    }

    if (!closed) {
      this.error(
        'E0002',
        'unterminated string literal',
        { start, end: this.pos },
        ['add a closing `"` before the end of the line'],
      );
      return;
    }
    this.pushToken('string', start, value);
  }

  private scanUnicodeEscape(): { codePoint: number; end: number; valid: boolean } {
    if (this.charAt() !== '{') {
      return { codePoint: 0, end: this.pos, valid: false };
    }
    let cursor = this.pos + 1;
    let digits = '';
    while (isHexDigit(this.source[cursor])) {
      digits += this.source[cursor];
      cursor += 1;
    }
    if (digits.length < 1 || digits.length > 6 || this.source[cursor] !== '}') {
      return { codePoint: 0, end: Math.max(cursor, this.pos + 1), valid: false };
    }
    return {
      codePoint: Number.parseInt(digits, 16),
      end: cursor + 1,
      valid: true,
    };
  }
}

export function lex(source: string): LexResult {
  return new Lexer(source).run();
}
