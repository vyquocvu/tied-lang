import type {
  ArrayLiteral,
  ArrayTypeExpr,
  AssignExpr,
  AssignOperator,
  BinaryExpr,
  BinaryOperator,
  Block,
  BlockExpr,
  BooleanLiteral,
  CallExpr,
  Decl,
  EnumDecl,
  EnumVariantExpr,
  Expr,
  FieldAccessExpr,
  FieldDecl,
  ForEachExpr,
  ForRangeExpr,
  FunctionDecl,
  IdentifierExpr,
  IfExpr,
  IndexExpr,
  LetStmt,
  MatchArm,
  MatchExpr,
  NamedTypeExpr,
  NumberLiteral,
  Param,
  Pattern,
  PatternBinding,
  Program,
  ReturnStmt,
  StringLiteral,
  Stmt,
  StructDecl,
  StructLiteral,
  StructLiteralField,
  TypeExpr,
  UnaryExpr,
  UnaryOperator,
  VariantDecl,
  VariantPattern,
  WhileExpr,
} from './ast.js';
import {
  makeError,
  type Diagnostic,
  type Span,
} from './diagnostics.js';
import type { Token, TokenKind } from './lexer.js';

const RESERVED_NAMES: ReadonlySet<string> = new Set([
  'arguments',
  'await',
  'break',
  'case',
  'catch',
  'class',
  'console',
  'const',
  'continue',
  'debugger',
  'default',
  'delete',
  'do',
  'else',
  'enum',
  'eval',
  'export',
  'extends',
  'false',
  'finally',
  'for',
  'function',
  'globalThis',
  'if',
  'implements',
  'import',
  'in',
  'Infinity',
  'instanceof',
  'interface',
  'let',
  'NaN',
  'new',
  'null',
  'package',
  'private',
  'protected',
  'public',
  'return',
  'static',
  'super',
  'switch',
  'this',
  'throw',
  'true',
  'try',
  'typeof',
  'undefined',
  'var',
  'void',
  'while',
  'with',
  'yield',
]);

const ASSIGN_OPERATORS: ReadonlySet<TokenKind> = new Set<TokenKind>([
  '=',
  '+=',
  '-=',
  '*=',
  '/=',
  '%=',
]);

export class ParseError extends Error {
  readonly diagnostic: Diagnostic;

  constructor(diagnostic: Diagnostic) {
    super(diagnostic.message);
    this.name = 'ParseError';
    this.diagnostic = diagnostic;
  }
}

function tokenSpan(token: Token): Span {
  return { start: token.start, end: token.end };
}

function describeToken(token: Token): string {
  switch (token.kind) {
    case 'eof':
      return 'end of file';
    case 'identifier':
      return `identifier \`${token.text}\``;
    case 'number':
      return `number \`${token.text}\``;
    case 'string':
      return 'string literal';
    default:
      return `\`${token.kind}\``;
  }
}

function isBlockLike(expr: Expr): boolean {
  return (
    expr.kind === 'if' ||
    expr.kind === 'while' ||
    expr.kind === 'forRange' ||
    expr.kind === 'forEach' ||
    expr.kind === 'match' ||
    expr.kind === 'block'
  );
}

export class Parser {
  private readonly tokens: readonly Token[];
  private pos = 0;

  constructor(tokens: readonly Token[]) {
    this.tokens = tokens;
  }

  parseProgram(): Program {
    const decls: Decl[] = [];
    while (!this.check('eof')) {
      decls.push(this.parseDecl());
    }
    const eof = this.peek();
    return {
      kind: 'program',
      decls,
      span: { start: 0, end: eof.end },
    };
  }

  private peek(offset = 0): Token {
    const index = Math.min(this.pos + offset, this.tokens.length - 1);
    return this.tokens[index]!;
  }

  private previous(): Token {
    return this.tokens[Math.max(0, this.pos - 1)]!;
  }

  private check(kind: TokenKind): boolean {
    return this.peek().kind === kind;
  }

  private advance(): Token {
    const token = this.peek();
    if (this.pos < this.tokens.length - 1) {
      this.pos += 1;
    }
    return token;
  }

  private match(kind: TokenKind): Token | null {
    if (this.check(kind)) {
      return this.advance();
    }
    return null;
  }

  private expect(kind: TokenKind, description?: string): Token {
    const token = this.peek();
    if (token.kind === kind) {
      return this.advance();
    }
    this.fail(
      token,
      `expected ${description ?? `\`${kind}\``}, found ${describeToken(token)}`,
    );
  }

  private fail(token: Token, message: string, notes?: readonly string[]): never {
    this.failWithCode(token, 'E0100', message, notes);
  }

  private failWithCode(
    token: Token,
    code: string,
    message: string,
    notes?: readonly string[],
  ): never {
    throw new ParseError(makeError(code, message, tokenSpan(token), notes));
  }

  private parseName(what: string): Token {
    const token = this.peek();
    if (token.kind !== 'identifier') {
      this.fail(token, `expected ${what}, found ${describeToken(token)}`);
    }
    if (token.text === '_') {
      this.fail(
        token,
        `\`_\` cannot be used as ${what}`,
        ['use a name starting with `_` (for example `_unused`) to mark an unused value'],
      );
    }
    if (token.text.startsWith('__tied')) {
      this.failWithCode(
        token,
        'E0101',
        `identifier \`${token.text}\` is reserved`,
        ['names starting with `__tied` are reserved for the compiler'],
      );
    }
    if (token.text === '__proto__') {
      this.failWithCode(token, 'E0101', '`__proto__` is reserved and cannot be used as a name');
    }
    if (RESERVED_NAMES.has(token.text)) {
      this.failWithCode(
        token,
        'E0101',
        `\`${token.text}\` is reserved and cannot be used as a name`,
      );
    }
    this.advance();
    return token;
  }

  private parseDecl(): Decl {
    const token = this.peek();
    switch (token.kind) {
      case 'fn':
        return this.parseFunctionDecl();
      case 'struct':
        return this.parseStructDecl();
      case 'enum':
        return this.parseEnumDecl();
      default:
        this.fail(
          token,
          `expected a top-level declaration (\`fn\`, \`struct\`, or \`enum\`), found ${describeToken(token)}`,
        );
    }
  }

  private parseFunctionDecl(): FunctionDecl {
    const fnToken = this.expect('fn');
    const nameToken = this.parseName('function name');
    this.expect('(');
    const params: Param[] = [];
    while (!this.check(')')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `)`, found end of file');
      }
      const paramName = this.parseName('parameter name');
      this.expect(':', '`:`');
      const type = this.parseType();
      params.push({
        kind: 'param',
        name: paramName.text,
        nameSpan: tokenSpan(paramName),
        type,
        span: { start: paramName.start, end: type.span.end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect(')', '`)`');
    let returnType: TypeExpr | null = null;
    if (this.match('->')) {
      returnType = this.parseType();
    }
    const body = this.parseBlock();
    return {
      kind: 'fn',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      params,
      returnType,
      body,
      span: { start: fnToken.start, end: body.span.end },
    };
  }

  private parseStructDecl(): StructDecl {
    const structToken = this.expect('struct');
    const nameToken = this.parseName('struct name');
    this.expect('{', '`{`');
    const fields: FieldDecl[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const fieldName = this.parseName('field name');
      this.expect(':', '`:`');
      const type = this.parseType();
      fields.push({
        kind: 'field',
        name: fieldName.text,
        nameSpan: tokenSpan(fieldName),
        type,
        span: { start: fieldName.start, end: type.span.end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'struct',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      fields,
      span: { start: structToken.start, end: close.end },
    };
  }

  private parseEnumDecl(): EnumDecl {
    const enumToken = this.expect('enum');
    const nameToken = this.parseName('enum name');
    this.expect('{', '`{`');
    const variants: VariantDecl[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const variantName = this.parseName('variant name');
      const payload: TypeExpr[] = [];
      let end = variantName.end;
      if (this.match('(')) {
        if (this.check(')')) {
          this.fail(
            this.peek(),
            'unit variants are written without `()`; payload variants require at least one type',
          );
        }
        while (!this.check(')')) {
          if (this.check('eof')) {
            this.fail(this.peek(), 'expected `)`, found end of file');
          }
          payload.push(this.parseType());
          if (this.match(',')) {
            continue;
          }
          break;
        }
        end = this.expect(')', '`)`').end;
      }
      variants.push({
        kind: 'variant',
        name: variantName.text,
        nameSpan: tokenSpan(variantName),
        payload,
        span: { start: variantName.start, end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'enum',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      variants,
      span: { start: enumToken.start, end: close.end },
    };
  }

  private parseType(): TypeExpr {
    const token = this.peek();
    if (token.kind !== 'identifier') {
      this.fail(token, `expected a type, found ${describeToken(token)}`);
    }
    if (token.text === '_') {
      this.fail(token, '`_` is not a type');
    }
    if (token.text.startsWith('__tied')) {
      this.failWithCode(
        token,
        'E0101',
        `identifier \`${token.text}\` is reserved`,
        ['names starting with `__tied` are reserved for the compiler'],
      );
    }
    this.advance();
    let type: TypeExpr = {
      kind: 'namedType',
      name: token.text,
      span: tokenSpan(token),
    } satisfies NamedTypeExpr;
    while (this.check('[')) {
      this.advance();
      const close = this.expect(']', '`]`');
      type = {
        kind: 'arrayType',
        element: type,
        span: { start: token.start, end: close.end },
      } satisfies ArrayTypeExpr;
    }
    return type;
  }

  private parseBlock(): Block {
    const open = this.expect('{', '`{`');
    const statements: Stmt[] = [];
    let tail: Expr | null = null;

    parseLoop: while (!this.check('}') && !this.check('eof')) {
      if (this.match(';')) {
        continue;
      }
      switch (this.peek().kind) {
        case 'let':
          statements.push(this.parseLetStmt());
          continue;
        case 'return':
          statements.push(this.parseReturnStmt());
          continue;
        case 'break': {
          const token = this.advance();
          const semi = this.expect(';');
          statements.push({
            kind: 'break',
            span: { start: token.start, end: semi.end },
          });
          continue;
        }
        case 'continue': {
          const token = this.advance();
          const semi = this.expect(';');
          statements.push({
            kind: 'continue',
            span: { start: token.start, end: semi.end },
          });
          continue;
        }
        default: {
          const expr = this.parseExpression(true);
          if (this.match(';')) {
            statements.push({
              kind: 'exprStmt',
              expr,
              span: { start: expr.span.start, end: this.previous().end },
            });
            continue;
          }
          if (this.check('}')) {
            tail = expr;
            break parseLoop;
          }
          if (isBlockLike(expr)) {
            statements.push({ kind: 'exprStmt', expr, span: expr.span });
            continue;
          }
          this.fail(
            this.peek(),
            `expected \`;\`, found ${describeToken(this.peek())}`,
          );
        }
      }
    }

    const close = this.expect('}', '`}`');
    return {
      kind: 'block',
      statements,
      tail,
      span: { start: open.start, end: close.end },
    };
  }

  private parseLetStmt(): LetStmt {
    const letToken = this.expect('let');
    const mutable = this.match('mut') !== null;
    const nameToken = this.parseName('variable name');
    let typeAnnotation: TypeExpr | null = null;
    if (this.match(':')) {
      typeAnnotation = this.parseType();
    }
    this.expect('=', '`=`');
    const init = this.parseExpression(true);
    const semi = this.expect(';');
    return {
      kind: 'let',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      mutable,
      typeAnnotation,
      init,
      span: { start: letToken.start, end: semi.end },
    };
  }

  private parseReturnStmt(): ReturnStmt {
    const returnToken = this.expect('return');
    let value: Expr | null = null;
    if (!this.check(';')) {
      value = this.parseExpression(true);
    }
    const semi = this.expect(';');
    return {
      kind: 'return',
      value,
      span: { start: returnToken.start, end: semi.end },
    };
  }

  private parseExpression(allowStructLiteral: boolean): Expr {
    return this.parseAssignment(allowStructLiteral);
  }

  private parseAssignment(allowStructLiteral: boolean): Expr {
    const left = this.parseOr(allowStructLiteral);
    const kind = this.peek().kind;
    if (ASSIGN_OPERATORS.has(kind)) {
      const opToken = this.advance();
      const right = this.parseAssignment(allowStructLiteral);
      return {
        kind: 'assign',
        op: opToken.kind as AssignOperator,
        target: left,
        value: right,
        opSpan: tokenSpan(opToken),
        span: { start: left.span.start, end: right.span.end },
      } satisfies AssignExpr;
    }
    return left;
  }

  private parseBinaryLevel(
    allowStructLiteral: boolean,
    operators: readonly TokenKind[],
    next: (allowStructLiteral: boolean) => Expr,
  ): Expr {
    let left = next(allowStructLiteral);
    while (operators.includes(this.peek().kind)) {
      const opToken = this.advance();
      const right = next(allowStructLiteral);
      left = {
        kind: 'binary',
        op: opToken.kind as BinaryOperator,
        left,
        right,
        opSpan: tokenSpan(opToken),
        span: { start: left.span.start, end: right.span.end },
      } satisfies BinaryExpr;
    }
    return left;
  }

  private parseOr(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['||'], (allow) => this.parseAnd(allow));
  }

  private parseAnd(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['&&'], (allow) => this.parseEquality(allow));
  }

  private parseEquality(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['==', '!='], (allow) =>
      this.parseComparison(allow),
    );
  }

  private parseComparison(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['<', '<=', '>', '>='], (allow) =>
      this.parseTerm(allow),
    );
  }

  private parseTerm(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['+', '-'], (allow) =>
      this.parseFactor(allow),
    );
  }

  private parseFactor(allowStructLiteral: boolean): Expr {
    return this.parseBinaryLevel(allowStructLiteral, ['*', '/', '%'], (allow) =>
      this.parseUnary(allow),
    );
  }

  private parseUnary(allowStructLiteral: boolean): Expr {
    const token = this.peek();
    if (token.kind === '-' || token.kind === '!') {
      this.advance();
      const operand = this.parseUnary(allowStructLiteral);
      return {
        kind: 'unary',
        op: token.kind as UnaryOperator,
        operand,
        opSpan: tokenSpan(token),
        span: { start: token.start, end: operand.span.end },
      } satisfies UnaryExpr;
    }
    return this.parsePostfix(allowStructLiteral);
  }

  private parsePostfix(allowStructLiteral: boolean): Expr {
    let expr = this.parsePrimary(allowStructLiteral);
    for (;;) {
      const token = this.peek();
      if (token.kind === '(') {
        const args = this.parseArguments();
        const close = this.previous();
        expr = {
          kind: 'call',
          callee: expr,
          args,
          span: { start: expr.span.start, end: close.end },
        } satisfies CallExpr;
        continue;
      }
      if (token.kind === '.') {
        this.advance();
        const fieldToken = this.parseName('field name');
        expr = {
          kind: 'field',
          object: expr,
          field: fieldToken.text,
          fieldSpan: tokenSpan(fieldToken),
          span: { start: expr.span.start, end: fieldToken.end },
        } satisfies FieldAccessExpr;
        continue;
      }
      if (token.kind === '[') {
        this.advance();
        const index = this.parseExpression(true);
        const close = this.expect(']', '`]`');
        expr = {
          kind: 'index',
          object: expr,
          index,
          span: { start: expr.span.start, end: close.end },
        } satisfies IndexExpr;
        continue;
      }
      break;
    }
    return expr;
  }

  private parseArguments(): readonly Expr[] {
    this.expect('(', '`(`');
    const args: Expr[] = [];
    while (!this.check(')')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `)`, found end of file');
      }
      args.push(this.parseExpression(true));
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect(')', '`)`');
    return args;
  }

  private parsePrimary(allowStructLiteral: boolean): Expr {
    const token = this.peek();
    switch (token.kind) {
      case 'number': {
        this.advance();
        const value = typeof token.value === 'number' ? token.value : 0;
        return {
          kind: 'number',
          value,
          span: tokenSpan(token),
        } satisfies NumberLiteral;
      }
      case 'string': {
        this.advance();
        const value = typeof token.value === 'string' ? token.value : '';
        return {
          kind: 'string',
          value,
          span: tokenSpan(token),
        } satisfies StringLiteral;
      }
      case 'true':
      case 'false':
        this.advance();
        return {
          kind: 'boolean',
          value: token.kind === 'true',
          span: tokenSpan(token),
        } satisfies BooleanLiteral;
      case 'identifier':
        return this.parseIdentifierPrimary(allowStructLiteral);
      case '(': {
        this.advance();
        const expr = this.parseExpression(true);
        this.expect(')', '`)`');
        return expr;
      }
      case '[': {
        const open = this.advance();
        const elements: Expr[] = [];
        while (!this.check(']')) {
          if (this.check('eof')) {
            this.fail(this.peek(), 'expected `]`, found end of file');
          }
          elements.push(this.parseExpression(true));
          if (this.match(',')) {
            continue;
          }
          break;
        }
        const close = this.expect(']', '`]`');
        return {
          kind: 'array',
          elements,
          span: { start: open.start, end: close.end },
        } satisfies ArrayLiteral;
      }
      case '{': {
        const block = this.parseBlock();
        return {
          kind: 'block',
          block,
          span: block.span,
        } satisfies BlockExpr;
      }
      case 'if':
        return this.parseIfExpression();
      case 'while': {
        const whileToken = this.advance();
        const condition = this.parseExpression(false);
        const body = this.parseBlock();
        return {
          kind: 'while',
          condition,
          body,
          span: { start: whileToken.start, end: body.span.end },
        } satisfies WhileExpr;
      }
      case 'for':
        return this.parseForExpression();
      case 'match':
        return this.parseMatchExpression();
      default:
        this.fail(token, `expected an expression, found ${describeToken(token)}`);
    }
  }

  private parseIdentifierPrimary(allowStructLiteral: boolean): Expr {
    const nameToken = this.advance();

    if (this.match('::')) {
      const variantToken = this.parseName('variant name');
      let args: readonly Expr[] = [];
      let hasParens = false;
      let end = variantToken.end;
      if (this.check('(')) {
        hasParens = true;
        args = this.parseArguments();
        end = this.previous().end;
      }
      return {
        kind: 'enumVariant',
        enumName: nameToken.text,
        enumNameSpan: tokenSpan(nameToken),
        variantName: variantToken.text,
        variantSpan: tokenSpan(variantToken),
        args,
        hasParens,
        span: { start: nameToken.start, end },
      } satisfies EnumVariantExpr;
    }

    if (this.check('(')) {
      const callee: IdentifierExpr = {
        kind: 'identifier',
        name: nameToken.text,
        span: tokenSpan(nameToken),
      };
      const args = this.parseArguments();
      const close = this.previous();
      return {
        kind: 'call',
        callee,
        args,
        span: { start: nameToken.start, end: close.end },
      } satisfies CallExpr;
    }

    if (allowStructLiteral && this.check('{')) {
      return this.parseStructLiteral(nameToken);
    }

    if (nameToken.text === '_') {
      this.fail(
        nameToken,
        '`_` is only valid as a wildcard pattern',
        ['wildcards can be used in `match` arms and payload bindings'],
      );
    }

    return {
      kind: 'identifier',
      name: nameToken.text,
      span: tokenSpan(nameToken),
    } satisfies IdentifierExpr;
  }

  private parseStructLiteral(nameToken: Token): StructLiteral {
    this.expect('{', '`{`');
    const fields: StructLiteralField[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const fieldToken = this.parseName('field name');
      this.expect(':', '`:`');
      const value = this.parseExpression(true);
      fields.push({
        kind: 'field',
        name: fieldToken.text,
        nameSpan: tokenSpan(fieldToken),
        value,
        span: { start: fieldToken.start, end: value.span.end },
      } satisfies StructLiteralField);
      if (this.match(',')) {
        continue;
      }
      break;
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'structLiteral',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      fields,
      span: { start: nameToken.start, end: close.end },
    } satisfies StructLiteral;
  }

  private parseIfExpression(): IfExpr {
    const ifToken = this.expect('if');
    const condition = this.parseExpression(false);
    const thenBranch = this.parseBlock();
    let elseBranch: Block | IfExpr | null = null;
    if (this.match('else')) {
      if (this.check('if')) {
        elseBranch = this.parseIfExpression();
      } else {
        elseBranch = this.parseBlock();
      }
    }
    return {
      kind: 'if',
      condition,
      thenBranch,
      elseBranch,
      span: {
        start: ifToken.start,
        end: elseBranch === null ? thenBranch.span.end : elseBranch.span.end,
      },
    } satisfies IfExpr;
  }

  private parseForExpression(): ForRangeExpr | ForEachExpr {
    const forToken = this.expect('for');
    const bindingToken = this.parseName('loop variable');
    this.expect('in', '`in`');
    const first = this.parseExpression(false);

    if (this.check('..') || this.check('..=')) {
      const inclusive = this.advance().kind === '..=';
      const end = this.parseExpression(false);
      const body = this.parseBlock();
      return {
        kind: 'forRange',
        binding: bindingToken.text,
        bindingSpan: tokenSpan(bindingToken),
        start: first,
        end,
        inclusive,
        body,
        span: { start: forToken.start, end: body.span.end },
      } satisfies ForRangeExpr;
    }

    const body = this.parseBlock();
    return {
      kind: 'forEach',
      binding: bindingToken.text,
      bindingSpan: tokenSpan(bindingToken),
      iterable: first,
      body,
      span: { start: forToken.start, end: body.span.end },
    } satisfies ForEachExpr;
  }

  private parseMatchExpression(): MatchExpr {
    const matchToken = this.expect('match');
    const scrutinee = this.parseExpression(false);
    this.expect('{', '`{`');
    if (this.check('}')) {
      this.fail(this.peek(), 'match expression must have at least one arm');
    }
    const arms: MatchArm[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const pattern = this.parsePattern();
      this.expect('=>', '`=>`');
      const body = this.parseExpression(true);
      arms.push({
        kind: 'matchArm',
        pattern,
        body,
        span: { start: pattern.span.start, end: body.span.end },
      } satisfies MatchArm);
      if (this.match(',')) {
        continue;
      }
      if (this.check('}')) {
        break;
      }
      if (body.kind === 'block') {
        continue;
      }
      this.fail(
        this.peek(),
        `expected \`,\` or \`}\` after match arm, found ${describeToken(this.peek())}`,
      );
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'match',
      scrutinee,
      arms,
      span: { start: matchToken.start, end: close.end },
    } satisfies MatchExpr;
  }

  private parsePattern(): Pattern {
    const token = this.peek();
    if (token.kind === 'identifier' && token.text === '_') {
      this.advance();
      return { kind: 'wildcardPattern', span: tokenSpan(token) };
    }
    if (token.kind !== 'identifier') {
      this.fail(
        token,
        `expected a pattern (\`_\` or \`Enum::Variant\`), found ${describeToken(token)}`,
      );
    }
    const enumToken = this.parseName('enum name');
    this.expect('::', '`::`');
    const variantToken = this.parseName('variant name');
    const bindings: PatternBinding[] = [];
    let end = variantToken.end;
    if (this.match('(')) {
      if (this.check(')')) {
        this.fail(
          this.peek(),
          'unit variants are matched without `()`; payload variants require at least one binding',
        );
      }
      while (!this.check(')')) {
        if (this.check('eof')) {
          this.fail(this.peek(), 'expected `)`, found end of file');
        }
        const bindingToken = this.peek();
        if (bindingToken.kind === 'identifier' && bindingToken.text === '_') {
          this.advance();
        } else {
          this.parseName('pattern binding');
        }
        bindings.push({ name: bindingToken.text, span: tokenSpan(bindingToken) });
        if (this.match(',')) {
          continue;
        }
        break;
      }
      end = this.expect(')', '`)`').end;
    }
    return {
      kind: 'variantPattern',
      enumName: enumToken.text,
      enumNameSpan: tokenSpan(enumToken),
      variantName: variantToken.text,
      variantSpan: tokenSpan(variantToken),
      bindings,
      span: { start: enumToken.start, end },
    } satisfies VariantPattern;
  }
}

export function parse(tokens: readonly Token[]): Program {
  return new Parser(tokens).parseProgram();
}
